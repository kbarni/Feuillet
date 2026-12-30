//! The document as the Markdown of its file (`Ctrl+/`), in place of the page: to read, select and copy. The
//! syntax is greyed out. It can't be typed in: edits go through the page (CLAUDE.md, rule 12).

use std::sync::Arc;

use egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use egui::{FontId, Frame, Galley, Key, Margin, Rect, ScrollArea, TextEdit, Ui};
use feuillet_md::source;

use crate::app::App;
use crate::commands::{Command, EguiCommand as _};
use crate::i18n::tr;
use crate::theme::Tokens;

#[derive(Debug, Default)]
pub(crate) struct Source {
    text: String,
    /// The document revision and the saved one it was written at.
    at: Option<(u64, Option<u64>)>,
    /// The text laid out: for this width, scale and zoom, and colour of text.
    galley: Option<(f32, [f32; 2], egui::Color32, Arc<Galley>)>,
    /// The caret was put where it is on the page.
    placed: bool,
}

impl App {
    /// Shows the source, or the page again.
    pub(crate) fn toggle_source(&mut self) {
        let open = self.source.is_some();
        self.show_the_page();
        if !open && self.has_doc() {
            self.source = Some(Source::default());
        }
        self.view.focus();
    }

    /// The text of the file: as it is there, or as it will be once the last edits are saved.
    fn source_text(&self) -> String {
        let doc = self.view.editor.doc();
        let saved = self.session.as_ref().and_then(|s| s.saved_text(&self.view));
        saved.map_or_else(|| feuillet_md::write(doc), |t| t.replace("\r\n", "\n"))
    }

    pub(crate) fn show_source(&mut self, ui: &mut Ui, tokens: &Tokens) {
        let now = (
            self.view.editor.doc().revision(),
            self.session.as_ref().map(|s| s.saved_rev()),
        );
        let changed = self.source.as_ref().is_some_and(|s| s.at != Some(now));
        let text = changed.then(|| self.source_text());
        let Some(s) = &mut self.source else { return };
        if let Some(text) = text {
            s.at = Some(now);
            if s.text != text {
                s.text = text;
                s.galley = None;
            }
        }
        let mut close = !self.palette_is_open() && ui.input(|i| i.key_pressed(Key::Escape));
        let Some(s) = &mut self.source else { return };
        Frame::NONE
            .inner_margin(Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.weak(tr(
                        "The Markdown of this document's file, to read and copy.",
                    ));
                    let keys = Command::SourceView.shortcut_text(ui.ctx());
                    let back = format!("{} ({})", tr("Back to the page"), keys.unwrap_or_default());
                    close |= ui.button(back).clicked();
                });
            });
        ScrollArea::vertical()
            .id_salt("source")
            .auto_shrink(false)
            .show(ui, |ui| {
                let full = ui.available_width();
                let width = (full - 2.0 * tokens.page_margin).clamp(120.0, tokens.page_width);
                let min = ui.max_rect().min + egui::vec2((full - width) / 2.0, 0.0);
                let column = Rect::from_min_size(min, egui::vec2(width, ui.available_height()));
                ui.scope_builder(egui::UiBuilder::new().max_rect(column), |ui| {
                    let id = ui.make_persistent_id("feuillet-source");
                    let caret = (!s.placed).then(|| {
                        let doc = self.view.editor.doc();
                        let block = doc.index_of(self.view.editor.selection().head.block);
                        let at = source::block_start(doc, block.unwrap_or(0), &s.text);
                        CCursor::new(s.text[..at].chars().count())
                    });
                    if let Some(c) = caret {
                        let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                        state.cursor.set_char_range(Some(CCursorRange::one(c)));
                        state.store(ui.ctx(), id);
                    }
                    let galley = &mut s.galley;
                    let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, wrap: f32| {
                        let scale = [ui.ctx().pixels_per_point(), tokens.zoom];
                        let key = (wrap, scale, tokens.text);
                        if let Some((w, p, c, g)) = galley
                            && (*w, *p, *c) == key
                        {
                            return Arc::clone(g);
                        }
                        let g = ui.fonts_mut(|f| f.layout_job(job(text.as_str(), wrap, tokens)));
                        *galley = Some((key.0, key.1, key.2, Arc::clone(&g)));
                        g
                    };
                    let out = TextEdit::multiline(&mut s.text.as_str())
                        .id(id)
                        .frame(Frame::NONE)
                        .desired_width(width)
                        .layouter(&mut layouter)
                        .show(ui);
                    out.response.widget_info(|| {
                        let mut i = egui::WidgetInfo::labeled(
                            egui::Role::MultilineTextInput,
                            true,
                            tr("Markdown source"),
                        );
                        i.current_text_value = Some(s.text.clone());
                        i
                    });
                    if let Some(c) = caret {
                        out.response.request_focus();
                        let row = out.galley.pos_from_cursor(c);
                        ui.scroll_to_rect_animation(
                            row.translate(out.galley_pos.to_vec2()),
                            Some(egui::Align::Center),
                            egui::style::ScrollAnimation::none(),
                        );
                        s.placed = true;
                    }
                });
            });
        if close {
            self.show_the_page();
            self.view.focus();
        }
    }
}

/// The text with its syntax in grey.
fn job(text: &str, wrap: f32, tokens: &Tokens) -> LayoutJob {
    let size = tokens.body_size * tokens.mono_scale;
    let format = |color| TextFormat {
        line_height: Some(size * tokens.line_height),
        ..TextFormat::simple(FontId::monospace(size), color)
    };
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    let mut from = 0;
    for r in source::markers(text) {
        if r.start > from {
            job.append(&text[from..r.start], 0.0, format(tokens.text));
        }
        job.append(&text[r.clone()], 0.0, format(tokens.muted));
        from = r.end;
    }
    job.append(&text[from..], 0.0, format(tokens.text));
    job
}
