//! Editing formulas: the live preview under an inline one, the suggestions for a `\command` being typed,
//! the way out of a display formula, and its label.

use egui::{Area, Frame, Key, Modifiers, Order, Rect, Role, Sense, Ui, Vec2, WidgetInfo, vec2};
use feuillet_core::inline::{self, Token};
use feuillet_core::math::LabelError;
use feuillet_core::{Block, BlockId, BlockKind, Mark, Pos, numbering};
use feuillet_math::complete::{self, Suggestion};

use super::EditorView;
use super::layout::Placed;
use super::math::{self, Editing, State};
use crate::i18n::tr;
use crate::theme::Tokens;

const MAX_SUGGESTIONS: usize = 8;

/// The open list of suggestions: where the `\` was typed, and the highlighted one.
#[derive(Clone, Copy, Debug)]
pub struct Suggesting {
    at: Pos,
    selected: usize,
    /// The highlight was moved: Enter takes it even when it would change nothing.
    moved: bool,
}

/// The open label popover.
#[derive(Clone, Debug)]
pub struct LabelEdit {
    block: BlockId,
    text: String,
    error: Option<LabelError>,
    focused: bool,
}

impl EditorView {
    /// The formula the caret is in.
    fn editing(&self) -> Option<Editing> {
        let head = self.editor.selection().head;
        let b = self.editor.doc().get(head.block)?;
        if let BlockKind::Math { .. } = b.kind {
            return Some(Editing {
                block: b.id,
                start: 0,
                range: 0..b.char_len(),
                tex: b.text.clone(),
                display: true,
                open: false,
            });
        }
        if !b.kind.is_text() {
            return None;
        }
        let tokens = inline::tokens(b);
        let inside = tokens
            .iter()
            .find(|f| f.start <= head.offset && head.offset <= f.end);
        match inside {
            Some(f) => {
                let Token::Math { tex, display } = &f.token else {
                    return None;
                };
                let from = f.start + math::offset_in(&b.text, f.start, f.end);
                Some(Editing {
                    block: b.id,
                    start: f.start,
                    range: from..from + tex.chars().count(),
                    tex: tex.clone(),
                    display: *display,
                    open: false,
                })
            }
            None => typing(b, head.offset, &tokens),
        }
    }

    /// Whether the error of the formula being edited is only that it isn't finished.
    pub(super) fn formula_unfinished(&self) -> bool {
        let head = self.editor.selection().head.offset;
        self.editing().is_some_and(|e| {
            head >= e.range.start && math::unfinished(&e.tex, head - e.range.start)
        })
    }

    /// Opens the suggestions when what was just typed is part of a `\command` in a formula.
    pub(super) fn suggest_commands(&mut self, typed: &str) {
        let command = |c: char| c == '\\' || c.is_ascii_alphabetic();
        if typed.chars().all(command)
            && let Some((at, _)) = self.command_typed()
        {
            self.suggesting = Some(Suggesting {
                at,
                selected: 0,
                moved: false,
            });
        }
        self.preview_closed = None;
    }

    /// The `\command` right before the caret, in a formula.
    fn command_typed(&self) -> Option<(Pos, String)> {
        let sel = self.editor.selection();
        let e = self.editing().filter(|_| sel.is_caret())?;
        let b = self.editor.doc().get(e.block)?;
        let chars: Vec<char> = b.text.chars().collect();
        let (at, query) = complete::typed(&chars, e.range.start, sel.head.offset)?;
        Some((Pos::new(e.block, at), query))
    }

    /// The suggestions to show; none when the list is closed or the caret has left the command.
    fn suggestions(&self) -> Vec<Suggestion> {
        match (self.suggesting, self.command_typed()) {
            (Some(open), Some((at, query))) if open.at == at => {
                complete::suggest(&query, MAX_SUGGESTIONS)
            }
            _ => Vec::new(),
        }
    }

    fn apply_suggestion(&mut self, s: &Suggestion, now: f64) {
        if let Some(open) = self.suggesting.take() {
            let to = self.editor.selection().head.offset;
            self.editor
                .complete_command(open.at.offset, to, &s.insert, s.caret, now);
            self.after_edit();
        }
    }

    /// Keys for the open suggestions, and those that leave a formula. Returns true when the key was used.
    pub(super) fn formula_key(&mut self, key: Key, m: Modifiers, now: f64) -> bool {
        // The label popover's Escape: the page has the focus back by the time the key gets here.
        if key == Key::Escape && self.labelling.is_some() {
            return true;
        }
        if let Some(open) = self.suggesting {
            let list = self.suggestions();
            let n = list.len();
            if n == 0 {
                self.suggesting = None;
            } else {
                let selected = open.selected.min(n - 1);
                let mut select = |selected: usize| {
                    self.suggesting = Some(Suggesting {
                        selected,
                        moved: true,
                        ..open
                    });
                };
                match key {
                    Key::ArrowDown if m.is_none() => select((selected + 1) % n),
                    Key::ArrowUp if m.is_none() => select((selected + n - 1) % n),
                    Key::Escape => self.suggesting = None,
                    Key::Enter | Key::Tab if m.is_none() => {
                        let s = &list[selected];
                        // Enter after a command typed in full is a line break.
                        let typed = self.command_typed().is_some_and(|(_, q)| q == s.name);
                        if typed && !s.insert.contains('{') && !open.moved && key == Key::Enter {
                            self.suggesting = None;
                            return false;
                        }
                        self.apply_suggestion(s, now);
                    }
                    _ => return false,
                }
                return true;
            }
        }
        let Some(e) = self.editing() else {
            return false;
        };
        let block = e.display && e.start == 0 && {
            let b = self.editor.doc().get(e.block);
            b.is_some_and(|b| matches!(b.kind, BlockKind::Math { .. }))
        };
        if !block {
            // Escape closes the preview; the caret stays.
            let at = Pos::new(e.block, e.start);
            if key == Key::Escape && self.preview_closed != Some(at) && !e.open {
                self.preview_closed = Some(at);
                return self.find.is_none();
            }
            return false;
        }
        let head = self.editor.selection().head;
        let leaves = match key {
            Key::Escape => self.find.is_none(),
            Key::Enter => m.command_only(),
            Key::ArrowDown => m.is_none() && self.on_last_line(head),
            _ => false,
        };
        if leaves {
            self.editor.leave_block(now);
            self.after_edit();
        }
        leaves
    }

    /// Whether the position is on the last line of the document.
    fn on_last_line(&self, pos: Pos) -> bool {
        let last = self.editor.doc().last().id == pos.block;
        last && self.part(pos).is_some_and(|(_, _, p)| {
            let row = p.galley.layout_from_cursor(self.cc(p, pos)).row;
            row + 1 >= p.galley.rows.len()
        })
    }

    /// Opens the label popover for the display formula the caret is in.
    pub(super) fn open_label_editor(&mut self) {
        let head = self.editor.selection().head;
        let b = self.editor.doc().get(head.block);
        let Some(b) = b.filter(|b| matches!(b.kind, BlockKind::Math { .. })) else {
            self.notice = Some(tr("Put the caret in a display formula to label it.").to_owned());
            return;
        };
        self.labelling = Some(LabelEdit {
            block: b.id,
            text: numbering::label_of(b).unwrap_or_default(),
            error: None,
            focused: false,
        });
        self.slash = None;
        self.link = None;
        self.suggesting = None;
    }

    /// The preview, the suggestions and the label popover. Returns whether the popover is open: it stands
    /// in for the selection's toolbar.
    pub(super) fn formula_overlays(&mut self, ui: &Ui, id: egui::Id, tokens: &Tokens) -> bool {
        let origin = self.origin.to_vec2();
        if let Some(edit) = self.labelling.take() {
            self.label_popover(ui, id, edit, tokens);
            return true;
        }
        let list = self.suggestions();
        if list.is_empty() {
            self.suggesting = None;
        }
        let editing = self.editing();
        let head = self.editor.selection().head;
        let Some(e) = editing.filter(|_| self.preedit.is_none()) else {
            return false;
        };
        let Some(caret) = self.caret_rect(head).map(|r| r.translate(origin)) else {
            return false;
        };
        let at = Pos::new(e.block, e.start);
        // A display formula has its preview under its source, in the page.
        let block = self.editor.doc().get(e.block);
        let in_text = block.is_some_and(|b| b.kind.is_text());
        let (mut preview, mut error) = (None, None);
        if in_text && self.preview_closed != Some(at) && !e.tex.is_empty() {
            let size = tokens.body_size;
            let found = self
                .formulas
                .look_up(ui.ctx(), &e.tex, e.display, size, 480.0, true);
            preview = self.formulas.preview(at, &found);
            if let State::Failed(f) = &found.state
                && !e.open
                && !self.formula_unfinished()
            {
                error = Some(math::message(f));
            }
        }
        if preview.is_none() && error.is_none() && list.is_empty() {
            return false;
        }
        let mut chosen = None;
        let selected = self.suggesting.map_or(0, |s| s.selected);
        Area::new(id.with("formula"))
            .order(Order::Foreground)
            .fixed_pos(caret.left_bottom() + vec2(0.0, 4.0))
            .constrain(true)
            // Only the list takes clicks: the preview must not hide the text under it from the mouse.
            .interactable(!list.is_empty())
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    for (i, s) in list.iter().enumerate() {
                        let on = i == selected.min(list.len() - 1);
                        if suggestion_row(ui, s, on, tokens).clicked() {
                            chosen = Some(s.clone());
                        }
                    }
                    if !list.is_empty() && (preview.is_some() || error.is_some()) {
                        ui.separator();
                    }
                    if let Some(fit) = &preview {
                        let (rect, r) = ui.allocate_exact_size(fit.size, Sense::hover());
                        r.widget_info(|| {
                            WidgetInfo::labeled(Role::Image, true, tr("Formula preview"))
                        });
                        fit.paint(ui.painter(), rect.min, tokens.text);
                    }
                    if let Some(error) = &error {
                        ui.colored_label(tokens.error, error);
                    }
                });
            });
        if let Some(s) = chosen {
            let now = ui.input(|i| i.time);
            self.apply_suggestion(&s, now);
            self.refocus = true;
        }
        false
    }

    fn label_popover(&mut self, ui: &Ui, id: egui::Id, mut edit: LabelEdit, tokens: &Tokens) {
        let caret = self.caret_rect(Pos::new(edit.block, 0));
        let anchor = caret.map_or(Rect::from_min_size(self.origin, Vec2::ZERO), |r| {
            r.translate(self.origin.to_vec2())
        });
        let mut done: Option<bool> = None;
        Area::new(id.with("label"))
            .order(Order::Foreground)
            .fixed_pos(anchor.left_bottom() + vec2(0.0, 6.0))
            .constrain(true)
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let label = ui.label(tr("Equation label"));
                        let field = ui
                            .add(
                                egui::TextEdit::singleline(&mut edit.text)
                                    .hint_text("eq:model")
                                    .desired_width(180.0),
                            )
                            .labelled_by(label.id);
                        if !edit.focused {
                            field.request_focus();
                            edit.focused = true;
                        }
                        if field.changed() {
                            edit.error = None;
                        }
                        let enter = ui.input(|i| i.key_pressed(Key::Enter));
                        let escape = ui.input(|i| i.key_pressed(Key::Escape));
                        if ui.button(tr("Apply")).clicked() || (field.lost_focus() && enter) {
                            done = Some(true);
                        } else if ui.button(tr("Remove label")).clicked() {
                            edit.text.clear();
                            done = Some(true);
                        } else if escape
                            || (field.lost_focus() && ui.memory(|m| m.focused().is_none()))
                        {
                            done = Some(false);
                        }
                    });
                    let help = match edit.error {
                        Some(LabelError::Invalid) => {
                            Some(tr("Use letters, digits, - and _, without spaces."))
                        }
                        Some(LabelError::Taken) => Some(tr("Another block has this label.")),
                        None => None,
                    };
                    match help {
                        Some(help) => ui.colored_label(tokens.error, help),
                        None => ui.weak(tr(
                            "Numbers the equation; refer to it with @ and its label.",
                        )),
                    };
                });
            });
        match done {
            Some(true) => {
                let now = ui.input(|i| i.time);
                match self.editor.set_equation_label(edit.block, &edit.text, now) {
                    Ok(()) => {
                        self.after_edit();
                        self.refocus = true;
                    }
                    Err(e) => {
                        edit.error = Some(e);
                        edit.focused = false;
                        self.labelling = Some(edit);
                    }
                }
            }
            Some(false) => self.refocus = true,
            None => self.labelling = Some(edit),
        }
    }

    /// Whether every formula on the page is drawn (or refused). For tests.
    pub fn formulas_settled(&self) -> bool {
        self.formulas.settled()
    }

    /// The inline formulas of a block shown as drawings, as nodes of their own: what is read is the LaTeX.
    pub(super) fn expose_formulas(&self, ui: &mut Ui, node: egui::Id, b: &Placed, at: egui::Pos2) {
        for (k, part) in b.parts.iter().enumerate().filter(|(_, p)| !p.math.drawn) {
            let formulas = part.math.shown.iter().zip(&part.math.sources);
            for (i, ((corner, fit, _), tex)) in formulas.enumerate() {
                let id = node.with(("formula", k, i));
                let child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(ui.max_rect())
                        .accessibility_parent(node),
                );
                let rect = Rect::from_min_size(at + part.at + *corner, fit.size);
                let r = child.interact(rect, id, Sense::hover());
                r.widget_info(|| WidgetInfo::labeled(Role::Math, true, tr("Formula")));
                ui.ctx()
                    .accesskit_node_builder(id, |n| n.set_value(tex.clone()));
            }
        }
    }
}

/// A formula being typed whose closing `$` isn't there yet.
fn typing(b: &Block, caret: usize, tokens: &[inline::Found]) -> Option<Editing> {
    let chars: Vec<char> = b.text.chars().take(caret).collect();
    let open = chars.iter().rposition(|c| *c == '$')?;
    let taken = tokens.iter().any(|f| f.start <= open && open < f.end)
        || b.spans
            .iter()
            .any(|s| matches!(s.mark, Mark::Code | Mark::Raw) && s.start <= open && open < s.end);
    let escaped = open > 0 && chars[open - 1] == '\\';
    let body = &chars[open + 1..];
    let first = *body.first()?;
    // `$5` is a price until something says otherwise.
    let price = first.is_ascii_digit() && !body.iter().any(|c| matches!(c, '\\' | '^' | '_' | '='));
    if taken || escaped || first.is_whitespace() || price || body.len() > 400 {
        return None;
    }
    let display = open > 0 && chars[open - 1] == '$';
    Some(Editing {
        block: b.id,
        start: open - usize::from(display),
        range: open + 1..caret,
        tex: body.iter().collect(),
        display,
        open: true,
    })
}

/// A suggestion: the command, and what it makes when the interface's fonts have it.
fn suggestion_row(ui: &mut Ui, s: &Suggestion, on: bool, tokens: &Tokens) -> egui::Response {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let drawable = ui.fonts_mut(|f| f.has_glyphs(&font, &s.shows));
    let mut job = egui::text::LayoutJob::default();
    let mono = egui::TextStyle::Monospace.resolve(ui.style());
    job.append(
        &format!("\\{}", s.name),
        0.0,
        egui::TextFormat::simple(mono, tokens.text),
    );
    if drawable && !s.shows.is_empty() {
        job.append(&s.shows, 14.0, egui::TextFormat::simple(font, tokens.muted));
    }
    ui.selectable_label(on, job)
}
