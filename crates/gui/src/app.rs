//! The app window: the editor in the middle, a status bar at the bottom.

use egui::{CentralPanel, Frame, Panel, Ui};
use feuillet_core::{Document, Editor};

use crate::editor::EditorView;
use crate::i18n::tr;
use crate::theme::Tokens;

#[derive(Debug)]
pub struct App {
    pub view: EditorView,
    words: (u64, usize),
    frame_ms: f32,
}

impl App {
    pub fn new(doc: Document) -> Self {
        Self {
            view: EditorView::new(Editor::new(doc)),
            words: (u64::MAX, 0),
            frame_ms: 0.0,
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        let tokens = Tokens::from_visuals(ui.visuals());
        let doc = self.view.editor.doc();
        if self.words.0 != doc.revision() {
            let n = doc
                .blocks()
                .iter()
                .map(|b| b.text.split_whitespace().count())
                .sum();
            self.words = (doc.revision(), n);
        }
        let dt = ui.input(|i| i.unstable_dt) * 1000.0;
        self.frame_ms = self.frame_ms * 0.9 + dt * 0.1;

        Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                let s = self.view.stats;
                ui.label(format!("{} {}", self.words.1, tr("words")));
                ui.separator();
                ui.label(format!("{} {}", self.view.editor.doc().len(), tr("blocks")));
                ui.separator();
                ui.label(format!(
                    "{}: {} · {}: {}",
                    tr("painted"),
                    s.painted,
                    tr("laid out"),
                    s.laid_out
                ));
                ui.separator();
                ui.label(format!("{}: {:.1} ms", tr("frame"), self.frame_ms));
            });
        });
        CentralPanel::default()
            .frame(Frame::NONE.fill(tokens.page_bg))
            .show(ui, |ui| {
                self.view.show(ui, &tokens);
            });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        App::ui(self, ui);
    }
}
