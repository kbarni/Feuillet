//! The app window: the editor in the middle, a status bar at the bottom.

use egui::{CentralPanel, Frame, Panel, Ui};
use feuillet_core::{Document, Editor};

use crate::editor::EditorView;
use crate::fonts::Faces;
use crate::i18n::tr;
use crate::theme::Tokens;

#[derive(Debug)]
pub struct App {
    pub view: EditorView,
    /// Word count shown in the status bar.
    words: usize,
    frame_ms: f32,
    /// System font faces, when [`crate::fonts::install`] ran.
    faces: Option<Faces>,
}

impl App {
    pub fn new(doc: Document) -> Self {
        Self {
            view: EditorView::new(Editor::new(doc)),
            words: 0,
            frame_ms: 0.0,
            faces: None,
        }
    }

    /// Uses the system fonts loaded by [`crate::fonts::install`].
    pub fn set_faces(&mut self, faces: Faces) {
        self.faces = Some(faces);
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        let tokens = Tokens::new(ui.visuals(), self.faces);
        let dt = ui.input(|i| i.unstable_dt) * 1000.0;
        self.frame_ms = self.frame_ms * 0.9 + dt * 0.1;

        Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                let s = self.view.stats;
                ui.label(format!("{} {}", self.words, tr("words")));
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
        // The status bar is drawn before the editor, so show a changed count on the next frame.
        let words = self.view.word_count();
        if words != self.words {
            self.words = words;
            ui.ctx().request_repaint();
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        App::ui(self, ui);
    }
}
