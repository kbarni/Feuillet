//! Footnotes: a reference opens its note in a small popover, edited in place; the notes themselves are
//! numbered in the margin and have a way back to the text.

use egui::text::{CCursor, CharIndex, LayoutJob};
use egui::{
    Area, CursorIcon, Frame, Id, Key, KeyboardShortcut, Modifiers, Order, Rect, Role, Sense, Shape,
    Stroke, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use feuillet_core::inline::Token;
use feuillet_core::{Block, BlockKind, Document, Pos, Selection, containers, footnotes, spans};

use super::EditorView;
use super::callout::control_background;
use crate::i18n::tr;
use crate::theme::Tokens;

/// The open popover: the note it edits and the reference it hangs from.
#[derive(Clone, Debug)]
pub(super) struct NoteEdit {
    label: String,
    at: Pos,
    focus_pending: bool,
    /// The pass it is first shown in: the click or key that opened it isn't for it.
    opened: Option<u64>,
}

/// The gap before block `i` when it starts the notes at the end of the document: room for a line.
pub fn notes_gap(doc: &Document, notes: usize, i: usize, tokens: &Tokens) -> f32 {
    if i == notes && i > 0 && i < doc.len() {
        tokens.notes_gap
    } else {
        0.0
    }
}

/// The accessible name of a note.
pub fn label(number: Option<usize>, label: &str) -> String {
    match number {
        Some(n) => format!("{} {n}", tr("Footnote")),
        None => format!("{} {label} ({})", tr("Footnote"), tr("not used")),
    }
}

impl EditorView {
    fn is_reference(&self, pos: Pos) -> Option<(usize, usize, String)> {
        footnotes::reference_at(self.editor.doc(), pos)
    }

    /// Inserts a footnote and opens it, to type its text at once.
    pub(super) fn insert_footnote(&mut self, now: f64) {
        match self.editor.insert_footnote(now) {
            Some(at) => {
                self.after_edit();
                self.open_note(at);
            }
            None => {
                self.notice = Some(tr("A footnote can't go here.").to_owned());
            }
        }
    }

    /// Opens the note of the reference at `at`.
    pub(super) fn open_note(&mut self, at: Pos) {
        if let Some((start, _, label)) = self.is_reference(at) {
            self.widgets.note = Some(NoteEdit {
                label,
                at: Pos::new(at.block, start),
                focus_pending: true,
                opened: None,
            });
            self.slash = None;
            // The popover takes the focus, not the editor.
            self.refocus = false;
        }
    }

    pub(super) fn edit_footnote_at_caret(&mut self) {
        let head = self.editor.selection().head;
        if self.is_reference(head).is_some() {
            self.open_note(head);
        } else {
            self.notice = Some(tr("The caret isn't on a footnote reference.").to_owned());
        }
    }

    /// Enter with the caret inside a reference.
    pub(super) fn edit_footnote_inside(&mut self) -> bool {
        let head = self.editor.selection().head;
        let inside = self
            .is_reference(head)
            .is_some_and(|(s, e, _)| s < head.offset && head.offset < e);
        if inside {
            self.open_note(head);
        }
        inside
    }

    /// From a reference to its note, or from a note back to its first reference.
    pub(super) fn follow_footnote(&mut self) {
        let head = self.editor.selection().head;
        if let Some((_, _, label)) = self.is_reference(head) {
            self.go_to_note(&label, head);
        } else if let Some(label) = footnotes::note_of(self.editor.doc(), head.block) {
            let label = label.to_owned();
            self.go_to_reference(&label);
        } else {
            self.notice = Some(tr("The caret isn't on a footnote.").to_owned());
        }
    }

    fn go_to_note(&mut self, label: &str, reference: Pos) {
        let note = footnotes::definition(self.editor.doc(), label);
        match note.map(|b| Pos::new(b.id, b.char_len())) {
            Some(p) => self.go_to(p),
            // Nothing written yet: the popover is where to start.
            None => self.open_note(reference),
        }
    }

    fn go_to_reference(&mut self, label: &str) {
        let Some(at) = footnotes::reference(self.editor.doc(), label) else {
            self.notice = Some(tr("Nothing in the text refers to this note.").to_owned());
            return;
        };
        let end = self.is_reference(at).map_or(at.offset, |(_, e, _)| e);
        self.go_to(Pos::new(at.block, end));
    }

    fn go_to(&mut self, pos: Pos) {
        self.editor.set_selection(Selection::caret(pos));
        self.after_edit();
        self.refocus = true;
    }

    pub(super) fn delete_unused_footnotes(&mut self, now: f64) {
        let n = self.editor.delete_unused_footnotes(now);
        self.after_edit();
        self.notice = Some(match n {
            0 => tr("Every footnote is used.").to_owned(),
            n => format!("{} {n}", tr("Unused footnotes deleted:")),
        });
    }

    /// The references on screen (hover shows the note, a click edits it, `Ctrl`+click goes to it), and the
    /// number and way back of the notes on screen.
    pub(super) fn footnote_widgets(&mut self, ui: &mut Ui, id: Id, tokens: &Tokens) {
        let ctrl = ui.input(|i| i.modifiers.command);
        let mut open = None;
        let mut follow = None;
        let mut back = None;
        let notes = containers::notes_start(self.editor.doc());
        for i in self.on_screen(ui) {
            let doc = self.editor.doc();
            let b = &doc.blocks()[i];
            let p = &self.layout.blocks()[i];
            let at = pos2(p.x, p.top) + self.origin.to_vec2();
            for part in &p.parts {
                for a in part.map.atoms() {
                    let Token::Footnote { label } = &a.token else {
                        continue;
                    };
                    let cursor = |i: usize| {
                        part.galley.pos_from_cursor(CCursor {
                            index: CharIndex(i),
                            prefer_next_row: true,
                        })
                    };
                    let (from, to) = (cursor(a.at), cursor(a.at + a.shown));
                    let rect = Rect::from_min_max(
                        from.min,
                        pos2(to.right().max(from.right()), from.bottom()),
                    )
                    .translate(at.to_vec2() + part.at)
                    .expand2(vec2(2.0, 0.0));
                    let here = Pos::new(b.id, a.start);
                    let r = ui.interact(rect, id.with(("ref", b.id.0, a.start)), Sense::click());
                    let number = self.layout.numbers().footnote(label);
                    r.widget_info(|| {
                        WidgetInfo::labeled(Role::Link, true, self::label(number, label))
                    });
                    self.widgets.controls.push(rect);
                    if r.has_focus() {
                        control_background(ui, &r, tokens);
                    }
                    let note = footnotes::definition(doc, label);
                    let shown = match note.map(|n| n.text.trim()) {
                        None | Some("") => tr("Empty footnote: click to write it"),
                        Some(t) => t,
                    };
                    let r = r.on_hover_cursor(CursorIcon::PointingHand);
                    if self.widgets.note.is_none() {
                        r.clone().on_hover_text(shown);
                    }
                    if r.clicked() {
                        if ctrl {
                            follow = Some((label.clone(), here));
                        } else {
                            open = Some(here);
                        }
                    }
                }
            }
            if i == notes && i > 0 {
                let y = at.y - tokens.notes_gap / 2.0;
                let x = self.origin.x;
                let line = Stroke::new(1.0, tokens.divider);
                ui.painter()
                    .hline(x..=x + self.layout.width() / 4.0, y, line);
            }
            let BlockKind::FootnoteDef { label } = &b.kind else {
                continue;
            };
            let number = self.layout.numbers().footnote(label);
            let row = p.first_row_height(tokens.body_size);
            let shown = number.map_or_else(|| label.clone(), |n| n.to_string());
            ui.painter().text(
                pos2(at.x - 6.0, at.y + row / 2.0),
                egui::Align2::RIGHT_CENTER,
                shown,
                egui::FontId::proportional(tokens.body_size * 0.75),
                if number.is_some() {
                    tokens.link
                } else {
                    tokens.muted
                },
            );
            if number.is_none() {
                continue;
            }
            let c = pos2(at.x + p.width() + 12.0, at.y + row / 2.0);
            let hit = Rect::from_center_size(c, Vec2::splat(20.0));
            let r = ui.interact(hit, id.with(("note-back", b.id.0)), Sense::click());
            r.widget_info(|| WidgetInfo::labeled(Role::Button, true, tr("Back to the text")));
            self.widgets.controls.push(hit);
            control_background(ui, &r, tokens);
            paint_back(ui, c, tokens);
            let r = r.on_hover_cursor(CursorIcon::PointingHand);
            if r.on_hover_text(tr("Back to the text")).clicked() {
                back = Some(label.clone());
            }
        }
        if let Some(at) = open {
            self.open_note(at);
        }
        if let Some((label, at)) = follow {
            self.go_to_note(&label, at);
        }
        if let Some(label) = back {
            self.go_to_reference(&label);
        }
    }

    /// The popover: the text of the note itself (its definition's first paragraph), so each change is an
    /// edit of the document, undone like any other.
    pub(super) fn footnote_popover(&mut self, ui: &Ui, id: Id, tokens: &Tokens) {
        let Some(mut edit) = self.widgets.note.take() else {
            return;
        };
        // Closed when the reference it hangs from is gone (undo).
        let on = self.is_reference(edit.at);
        if on.is_none_or(|(_, _, l)| l != edit.label) {
            self.refocus = true;
            return;
        }
        let Some(anchor) = self.caret_rect(edit.at) else {
            return;
        };
        let note = footnotes::definition(self.editor.doc(), &edit.label);
        let old = note.map_or(String::new(), |b| b.text.clone());
        let more = note.is_some_and(|b| {
            let doc = self.editor.doc();
            doc.index_of(b.id).is_some_and(|i| doc.group(i).len() > 1)
        });
        let number = self.layout.numbers().footnote(&edit.label);
        let mut text = old.clone();
        let mut close = false;
        let mut go = false;
        let mut layouter = |ui: &Ui, buf: &dyn egui::TextBuffer, width: f32| {
            let marked = note.filter(|b| b.text == buf.as_str());
            let mut job = note_job(buf.as_str(), marked, tokens);
            job.wrap.max_width = width;
            ui.fonts_mut(|f| f.layout_job(job))
        };
        let pass = ui.ctx().cumulative_pass_nr();
        let opened = pass <= *edit.opened.get_or_insert(pass) + 1;
        let area = Area::new(id.with("footnote"))
            .order(Order::Foreground)
            .fixed_pos(anchor.left_bottom() + self.origin.to_vec2() + vec2(0.0, 6.0))
            .constrain(true)
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(340.0);
                    let title =
                        ui.label(egui::RichText::new(self::label(number, &edit.label)).weak());
                    let field = ui
                        .add(
                            egui::TextEdit::multiline(&mut text)
                                .hint_text(tr("Write the note"))
                                .desired_rows(2)
                                .desired_width(f32::INFINITY)
                                // Enter is done; Shift+Enter breaks the line, as in the text.
                                .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
                                .layouter(&mut layouter),
                        )
                        .labelled_by(title.id);
                    if std::mem::take(&mut edit.focus_pending) {
                        field.request_focus();
                    }
                    let enter = ui.input(|i| i.key_pressed(Key::Enter) && i.modifiers.is_none());
                    close |= enter && !opened && (field.has_focus() || field.lost_focus());
                    ui.horizontal(|ui| {
                        if more {
                            ui.label(egui::RichText::new(tr("The note goes on.")).weak());
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            close |= ui.button(tr("Done")).clicked();
                            go = ui.button(tr("Go to the note")).clicked();
                        });
                    });
                });
            });
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        close |= !opened && (escape || area.response.clicked_elsewhere());
        if text != old {
            let now = ui.input(|i| i.time);
            self.editor.set_footnote_text(&edit.label, &text, now);
            ui.ctx().request_repaint();
        }
        if go {
            self.go_to_note(&edit.label, edit.at);
        } else if close {
            self.refocus = true;
        } else {
            self.widgets.note = Some(edit);
        }
    }
}

/// The note's text as it looks in the document, with its source shown (it is being edited).
fn note_job(text: &str, marked: Option<&Block>, tokens: &Tokens) -> LayoutJob {
    let kind = BlockKind::Paragraph;
    let mut job = LayoutJob::default();
    let Some(b) = marked else {
        job.append(text, 0.0, tokens.format(&kind, &[]));
        return job;
    };
    let chars: Vec<char> = text.chars().collect();
    let mut cuts: Vec<usize> = vec![0, chars.len()];
    cuts.extend(b.spans.iter().flat_map(|s| [s.start, s.end]));
    cuts.retain(|c| *c <= chars.len());
    cuts.sort_unstable();
    cuts.dedup();
    for w in cuts.windows(2) {
        let part: String = chars[w[0]..w[1]].iter().collect();
        let marks = spans::marks_at(&b.spans, w[0]);
        job.append(&part, 0.0, tokens.format(&kind, &marks));
    }
    if job.sections.is_empty() {
        job.append("", 0.0, tokens.format(&kind, &[]));
    }
    job
}

/// An arrow that turns back up to the left.
fn paint_back(ui: &Ui, c: egui::Pos2, tokens: &Tokens) {
    let stroke = Stroke::new(1.5, tokens.muted);
    let line = |pts: &[(f32, f32)]| {
        let pts = pts.iter().map(|(x, y)| c + vec2(*x, *y)).collect();
        ui.painter().add(Shape::line(pts, stroke));
    };
    line(&[(-5.0, 1.5), (3.5, 1.5), (5.0, 0.0), (5.0, -4.5)]);
    line(&[(-2.0, -1.5), (-5.0, 1.5), (-2.0, 4.5)]);
}
