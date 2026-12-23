//! Code blocks: a line on top with the language and a copy button, then the highlighted code.

use egui::text::LayoutJob;
use egui::{Button, Color32, Context, Id, Rect, RichText, Stroke, Ui, UiBuilder, pos2, vec2};
use feuillet_core::{BlockId, BlockKind, code, text};

use super::EditorView;
use super::highlight::{self, Class};
use super::layout::BlockText;
use super::parts::{Map, Part};
use super::picker::{Entry, Picked, Picker};
use super::widgets::Choice;
use crate::commands::{Command, EguiCommand as _};
use crate::i18n::tr;
use crate::theme::Tokens;

/// Languages listed first in the picker.
const COMMON: [&str; 12] = [
    "python",
    "r",
    "bash",
    "rust",
    "javascript",
    "typescript",
    "json",
    "yaml",
    "html",
    "css",
    "sql",
    "latex",
];

/// Lays out a code block: the room for its top line, then the code. Lines too long for the column wrap.
pub fn code_parts(text: &BlockText<'_>, width: f32) -> (Vec<Part>, f32) {
    let b = text.block;
    let info = match &b.kind {
        BlockKind::Code { info } => info.as_str(),
        _ => "",
    };
    let runs = text
        .highlight
        .borrow_mut()
        .runs(b.id, &b.text, code::language(info));
    let format = text.tokens.format(&b.kind, &[]);
    let colored = |class: Class| {
        let mut f = format.clone();
        f.color = text.tokens.syntax(class);
        f
    };
    // Text being composed goes at the caret, underlined.
    let preedit = text.preedit.map(|(offset, s)| {
        let mut f = format.clone();
        f.underline = Stroke::new(1.0, text.tokens.preedit_underline);
        (text::byte_of(&b.text, offset), s, f)
    });
    let mut job = LayoutJob::default();
    let mut from = 0;
    let mut composed = false;
    for (run, class) in &runs {
        let to = from + run.len();
        match &preedit {
            Some((at, s, f)) if !composed && (from..=to).contains(at) => {
                job.append(&run[..at - from], 0.0, colored(*class));
                job.append(s, 0.0, f.clone());
                job.append(&run[at - from..], 0.0, colored(*class));
                composed = true;
            }
            _ => job.append(run, 0.0, colored(*class)),
        }
        from = to;
    }
    if job.sections.is_empty() {
        job.append("", 0.0, format);
    }
    job.wrap.max_width = width.max(20.0);
    let galley = text.ctx.fonts_mut(|f| f.layout_job(job));
    let top = text.tokens.code_header;
    let height = galley.size().y + top;
    let part = Part::new(0, b.char_len(), vec2(0.0, top), galley, Map::default());
    (vec![part], height)
}

impl EditorView {
    fn code_block_at_caret(&mut self) -> Option<BlockId> {
        let id = self.editor.selection().head.block;
        let code = self
            .editor
            .doc()
            .get(id)
            .is_some_and(|b| matches!(b.kind, BlockKind::Code { .. }));
        if !code {
            self.notice = Some(tr("The caret isn't in a code block.").to_owned());
        }
        code.then_some(id)
    }

    pub(super) fn copy_code(&mut self, ctx: &Context) {
        if let Some(id) = self.code_block_at_caret() {
            self.copy_code_block(ctx, id);
        }
    }

    fn copy_code_block(&self, ctx: &Context, id: BlockId) {
        if let Some(b) = self.editor.doc().get(id) {
            ctx.copy_text(b.text.clone());
        }
    }

    pub(super) fn open_language_picker(&mut self, ctx: &Context) {
        if let Some(id) = self.code_block_at_caret() {
            self.pick_language(ctx, id);
        }
    }

    fn pick_language(&mut self, ctx: &Context, id: BlockId) {
        let entries = languages()
            .into_iter()
            .map(|(name, token)| Entry {
                label: name,
                keywords: vec![token],
            })
            .collect();
        let picker = Picker::new(ctx, tr("Language of the code"), entries, 0);
        self.widgets.picker = Some((Choice::Language(id), picker));
        self.refocus = false;
    }

    pub(super) fn show_language_picker(
        &mut self,
        ui: &Ui,
        id: Id,
        block: BlockId,
        mut picker: Picker,
    ) -> Option<(Choice, Picker)> {
        let i = self.editor.doc().index_of(block)?;
        let b = self.layout.blocks().get(i)?;
        let at = pos2(b.x + b.width() - 200.0, b.top + 24.0) + self.origin.to_vec2();
        let picked = picker.show(ui.ctx(), id.with("language"), at, |_, _| ());
        let language = match picked {
            None => return Some((Choice::Language(block), picker)),
            Some(Picked::Closed) => None,
            Some(Picked::Entry(i)) => languages().get(i).map(|(_, token)| token.clone()),
            // A language without highlighting is kept in the file all the same.
            Some(Picked::Typed(t)) => {
                let bad = |c: char| c.is_whitespace() || "`{}".contains(c);
                (!t.is_empty() && !t.contains(bad)).then_some(t)
            }
        };
        if let Some(l) = language {
            let now = ui.input(|i| i.time);
            self.editor.set_code_language(block, &l, now);
        }
        self.refocus = true;
        None
    }

    /// The language of each code block on screen; as a button, with a copy button, for the one the caret or
    /// the pointer is in.
    pub(super) fn code_widgets(&mut self, ui: &mut Ui, id: Id, tokens: &Tokens) {
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let caret = self.editor.selection().head.block;
        let picking = match &self.widgets.picker {
            Some((Choice::Language(b), _)) => Some(*b),
            _ => None,
        };
        let mut pick = None;
        let mut copy = None;
        for i in self.on_screen(ui) {
            let b = &self.editor.doc().blocks()[i];
            let BlockKind::Code { info } = &b.kind else {
                continue;
            };
            let p = &self.layout.blocks()[i];
            let at = pos2(p.x, p.top) + self.origin.to_vec2();
            let area = Rect::from_min_size(at, vec2(p.width(), p.height)).expand2(vec2(8.0, 4.0));
            let row = Rect::from_min_size(at, vec2(p.width(), tokens.code_header));
            let language = code::language(info);
            let name = if language.is_empty() {
                tr("Plain text").to_owned()
            } else {
                highlight::display_name(language)
            };
            let size = tokens.body_size * 0.75;
            let active = b.id == caret
                || picking == Some(b.id)
                || pointer.is_some_and(|p| area.contains(p) && ui.clip_rect().contains(p));
            if !active {
                if !language.is_empty() {
                    ui.painter().text(
                        row.right_center() - vec2(4.0, 0.0),
                        egui::Align2::RIGHT_CENTER,
                        name,
                        egui::FontId::proportional(size),
                        tokens.muted,
                    );
                }
                continue;
            }
            let mut bar = ui.new_child(
                UiBuilder::new()
                    .id_salt(id.with(("code", b.id.0)))
                    .max_rect(row)
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
            );
            bar.spacing_mut().button_padding = vec2(4.0, 1.0);
            bar.spacing_mut().interact_size.y = tokens.code_header - 2.0;
            let label = |s: &str| RichText::new(s).size(size).color(tokens.text);
            let button = |bar: &mut Ui, text: &str, cmd: Command| {
                let r = bar.add(Button::new(label(text)).fill(Color32::TRANSPARENT));
                let tip = match cmd.shortcut_text(bar.ctx()) {
                    Some(s) => format!("{} ({s})", cmd.name()),
                    None => cmd.name().to_owned(),
                };
                r.on_hover_text(tip)
            };
            let r = button(&mut bar, tr("Copy"), Command::CopyCode);
            self.widgets.controls.push(r.rect);
            if r.clicked() {
                copy = Some(b.id);
            }
            let r = button(&mut bar, &name, Command::CodeLanguage);
            self.widgets.controls.push(r.rect);
            if r.clicked() {
                pick = Some(b.id);
            }
        }
        if let Some(b) = copy {
            self.copy_code_block(ui.ctx(), b);
            self.refocus = true;
        }
        if let Some(b) = pick {
            self.pick_language(ui.ctx(), b);
        }
    }
}

/// The languages in the picker's order: the common ones, then all the others by name.
fn languages() -> Vec<(String, String)> {
    let mut all = highlight::languages();
    let rank = |t: &str| COMMON.iter().position(|c| *c == t).unwrap_or(COMMON.len());
    all.sort_by_key(|(_, t)| rank(t));
    all.insert(0, (tr("Plain text").to_owned(), String::new()));
    all
}

/// The accessible name of a code block.
pub fn label(info: &str) -> String {
    match code::language(info) {
        "" => tr("Code").to_owned(),
        l => format!("{} ({})", tr("Code"), highlight::display_name(l)),
    }
}
