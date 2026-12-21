//! The library sidebar: the folder's documents as a tree. Folders fold with a click or Enter; arrows move
//! between rows (egui focus), Enter opens a document, Escape goes back to the editor (see `app.rs`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use egui::{Id, RichText, Ui};
use feuillet_store::Entry;

use crate::i18n::tr;

/// Seconds between rescans of the library folder.
const RESCAN: f64 = 3.0;

#[derive(Debug)]
pub enum Action {
    Open(PathBuf),
    New,
}

#[derive(Debug)]
pub struct Library {
    pub root: PathBuf,
    entries: Vec<Entry>,
    scanned_at: Option<f64>,
    folded: HashSet<PathBuf>,
    /// Move keyboard focus to the current document's row on the next frame.
    focus_pending: bool,
}

impl Library {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            entries: Vec::new(),
            scanned_at: None,
            folded: HashSet::new(),
            focus_pending: false,
        }
    }

    /// The documents in the library, in tree order.
    pub fn documents(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| !e.is_dir)
    }

    /// Rescans on the next frame (after creating a document).
    pub fn refresh(&mut self) {
        self.scanned_at = None;
    }

    pub fn focus(&mut self) {
        self.focus_pending = true;
    }

    pub fn show(&mut self, ui: &mut Ui, current: Option<&Path>) -> Option<Action> {
        let now = ui.input(|i| i.time);
        if self.scanned_at.is_none_or(|t| now - t >= RESCAN) {
            self.entries = feuillet_store::scan(&self.root);
            self.scanned_at = Some(now);
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(RESCAN));
        let mut action = None;
        let title = self.root.file_name().map_or_else(
            || self.root.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        ui.horizontal(|ui| {
            ui.strong(title);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let cmd = crate::commands::Command::NewDocument;
                let tip = format!(
                    "{} ({})",
                    cmd.name(),
                    cmd.shortcut_text(ui.ctx()).unwrap_or_default()
                );
                let r = ui.button("+").on_hover_text(&tip);
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, cmd.name()));
                if r.clicked() {
                    action = Some(Action::New);
                }
            });
        });
        ui.separator();
        if self.entries.is_empty() {
            ui.label(RichText::new(tr("No documents yet.")).weak());
        }
        let mut hidden_below: Option<usize> = None;
        let mut focus_target: Option<Id> = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for e in &self.entries {
                if let Some(d) = hidden_below {
                    if e.depth > d {
                        continue;
                    }
                    hidden_below = None;
                }
                ui.horizontal(|ui| {
                    ui.add_space(e.depth as f32 * 14.0);
                    if e.is_dir {
                        let folded = self.folded.contains(&e.path);
                        fold_arrow(ui, folded);
                        let r = ui.selectable_label(false, &e.name);
                        r.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::TreeItem, true, &e.name)
                        });
                        ui.ctx().accesskit_node_builder(r.id, |n| {
                            n.set_expanded(!folded);
                        });
                        if r.clicked() && !self.folded.remove(&e.path) {
                            self.folded.insert(e.path.clone());
                        }
                        if folded {
                            hidden_below = Some(e.depth);
                        }
                    } else {
                        // Line up with folder names, which follow an arrow.
                        ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                        let open = current == Some(e.path.as_path());
                        let r = ui.selectable_label(open, &e.name);
                        if open || focus_target.is_none() {
                            focus_target = Some(r.id);
                        }
                        if r.clicked() {
                            action = Some(Action::Open(e.path.clone()));
                        }
                    }
                });
            }
        });
        if std::mem::take(&mut self.focus_pending)
            && let Some(id) = focus_target
        {
            ui.memory_mut(|m| m.request_focus(id));
        }
        action
    }
}

/// A small triangle: pointing right for a folded folder, down for an open one.
fn fold_arrow(ui: &mut Ui, folded: bool) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
    let c = rect.center();
    let r = 3.5;
    let points = if folded {
        vec![
            c + egui::vec2(-r * 0.6, -r),
            c + egui::vec2(r, 0.0),
            c + egui::vec2(-r * 0.6, r),
        ]
    } else {
        vec![
            c + egui::vec2(-r, -r * 0.6),
            c + egui::vec2(r, -r * 0.6),
            c + egui::vec2(0.0, r),
        ]
    };
    let color = ui.visuals().weak_text_color();
    ui.painter().add(egui::Shape::convex_polygon(
        points,
        color,
        egui::Stroke::NONE,
    ));
}
