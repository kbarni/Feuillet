//! The library sidebar: the folder's documents as a tree. Folders fold with a click or Enter; arrows move
//! between rows (egui focus), Enter opens a document, Escape goes back to the editor (see `app.rs`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use egui::{Id, RichText, Ui};
use feuillet_store::Entry;

use crate::i18n::tr;

/// Seconds between rescans of the library folder.
const RESCAN: f64 = 3.0;
/// Rows drawn above and below those in view.
const MARGIN: usize = 8;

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
    /// The row with the keyboard focus last frame.
    focused: Option<Id>,
}

impl Library {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            entries: Vec::new(),
            scanned_at: None,
            folded: HashSet::new(),
            focus_pending: false,
            focused: None,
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
        // The rows not inside a folded folder.
        let mut hidden_below: Option<usize> = None;
        let mut rows: Vec<usize> = Vec::new();
        for (i, e) in self.entries.iter().enumerate() {
            if hidden_below.is_some_and(|d| e.depth > d) {
                continue;
            }
            hidden_below = (e.is_dir && self.folded.contains(&e.path)).then_some(e.depth);
            rows.push(i);
        }
        let is_open = |i: usize| current == Some(self.entries[i].path.as_path());
        // The open document's row, or the first document's.
        let target = rows
            .iter()
            .position(|&i| is_open(i))
            .or_else(|| rows.iter().position(|&i| !self.entries[i].is_dir));
        let mut focus_target: Option<Id> = None;
        let mut toggle = None;
        let mut focused = None;

        // Only the rows in view are drawn, and some around them for the arrow keys to go to.
        let height = ui.spacing().interact_size.y;
        let step = height + ui.spacing().item_spacing.y;
        let mut area = egui::ScrollArea::vertical();
        if self.focus_pending
            && let Some(t) = target
        {
            let view = ui.available_height();
            area = area.vertical_scroll_offset((t as f32 * step - view / 2.0).max(0.0));
        }
        area.show_viewport(ui, |ui, view| {
            ui.set_height((rows.len() as f32 * step - ui.spacing().item_spacing.y).max(0.0));
            let first = ((view.top() / step).floor().max(0.0) as usize).saturating_sub(MARGIN);
            let last = ((view.bottom() / step).ceil().max(0.0) as usize + MARGIN).min(rows.len());
            let first = first.min(last);
            let top = ui.max_rect().top() + first as f32 * step;
            let rect = egui::Rect::from_x_y_ranges(
                ui.max_rect().x_range(),
                top..=top + (last - first) as f32 * step,
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                // A row keeps its id, and so its focus, while the list scrolls.
                ui.skip_ahead_auto_ids(first);
                for (n, &i) in rows.iter().enumerate().take(last).skip(first) {
                    let e = &self.entries[i];
                    let size = egui::vec2(ui.available_width(), height);
                    let layout = egui::Layout::left_to_right(egui::Align::Center);
                    ui.allocate_ui_with_layout(size, layout, |ui| {
                        ui.set_min_height(height);
                        ui.add_space(e.depth as f32 * 14.0);
                        let r = if e.is_dir {
                            let folded = self.folded.contains(&e.path);
                            fold_arrow(ui, folded);
                            let r = ui.selectable_label(false, &e.name);
                            r.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::Role::TreeItem, true, &e.name)
                            });
                            ui.ctx().accesskit_node_builder(r.id, |n| {
                                n.set_expanded(!folded);
                            });
                            if r.clicked() {
                                toggle = Some(e.path.clone());
                            }
                            r
                        } else {
                            // Line up with folder names, which follow an arrow.
                            ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                            let r = ui.selectable_label(is_open(i), &e.name);
                            if r.clicked() {
                                action = Some(Action::Open(e.path.clone()));
                            }
                            r
                        };
                        if target == Some(n) {
                            focus_target = Some(r.id);
                        }
                        if r.has_focus() {
                            // Follows the keys, and lets the wheel scroll away from the row.
                            if self.focused != Some(r.id) {
                                r.scroll_to_me(None);
                            }
                            focused = Some(r.id);
                        }
                    });
                }
            });
        });
        self.focused = focused;
        if let Some(path) = toggle
            && !self.folded.remove(&path)
        {
            self.folded.insert(path);
        }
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
