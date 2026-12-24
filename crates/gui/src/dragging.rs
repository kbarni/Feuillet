//! Dragging a document or a folder to another folder of the sidebar. The same move is in the row's menu and
//! the palette, for the keyboard.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{
    Align2, CursorIcon, DragAndDrop, Frame, Id, Order, Pos2, Rect, Response, Sense, Ui, Vec2,
};

use crate::i18n::tr;

/// Seconds over a folded folder before it unfolds.
const UNFOLD: f64 = 0.7;
/// How near the top or the bottom of the list the pointer scrolls it, and how fast (per second).
const EDGE: f32 = 24.0;
const SPEED: f32 = 320.0;

/// What is being dragged.
struct Dragged(PathBuf);

/// The folded folder under the pointer, and since when.
#[derive(Debug, Default)]
pub(crate) struct Waiting(Option<(PathBuf, f64)>);

/// Makes a row something to drag. With a touch screen, a finger moving over the rows scrolls the list.
pub(crate) fn source(ui: &Ui, row: Response, path: &Path) -> Response {
    if ui.input(|i| i.has_touch_screen()) {
        return row;
    }
    let row = row.interact(Sense::drag());
    if row.drag_started_by(egui::PointerButton::Primary) {
        row.dnd_set_drag_payload(Dragged(path.to_path_buf()));
    }
    row
}

/// The document or folder being dragged, and where the pointer is.
pub(crate) fn dragged(ui: &Ui) -> Option<(PathBuf, Pos2)> {
    let what: Arc<Dragged> = DragAndDrop::payload(ui.ctx())?;
    let at = ui.input(|i| i.pointer.latest_pos())?;
    Some((what.0.clone(), at))
}

/// Whether the drag ends here, on this frame.
pub(crate) fn dropped(ui: &Ui) -> bool {
    ui.input(|i| i.pointer.primary_released())
        && DragAndDrop::take_payload::<Dragged>(ui.ctx()).is_some()
}

/// Whether `path` can go to the folder `dir`: not where it is already, nor into itself.
pub(crate) fn can_go(path: &Path, dir: &Path) -> bool {
    path.parent() != Some(dir) && !dir.starts_with(path)
}

/// Scrolls the list while the pointer is near its top or its bottom. To call inside the scroll area.
pub(crate) fn scroll_at_edges(ui: &Ui, at: Pos2) {
    let view = ui.clip_rect();
    if !view.contains(at) {
        return;
    }
    let up = at.y < view.top() + EDGE;
    let down = at.y > view.bottom() - EDGE;
    if up != down {
        let by = SPEED * ui.input(|i| i.stable_dt).min(0.1);
        ui.scroll_with_delta(Vec2::new(0.0, if up { by } else { -by }));
        ui.ctx().request_repaint();
    }
}

impl Waiting {
    /// Takes the folded folder under the pointer, if any. True once it has been there long enough.
    pub fn over(&mut self, ui: &Ui, folder: Option<&Path>) -> bool {
        let now = ui.input(|i| i.time);
        let Some(folder) = folder else {
            self.0 = None;
            return false;
        };
        let since = match &self.0 {
            Some((f, since)) if f == folder => *since,
            _ => {
                self.0 = Some((folder.to_path_buf(), now));
                now
            }
        };
        let left = UNFOLD - (now - since);
        if left <= 0.0 {
            self.0 = None;
            return true;
        }
        let left = std::time::Duration::from_secs_f64(left);
        ui.ctx().request_repaint_after(left);
        false
    }
}

/// Draws what is dragged next to the pointer, with the folder it would go to, and a line around that folder.
pub(crate) fn draw(ui: &Ui, at: Pos2, name: &str, target: Option<(&str, Rect)>) {
    let text = match target {
        Some((folder, _)) => format!("{} “{name}” {} “{folder}”", tr("Move"), tr("to")),
        None => name.to_owned(),
    };
    if let Some((_, rect)) = target {
        let stroke = egui::Stroke::new(1.5, ui.visuals().hyperlink_color);
        let painter = ui.ctx().layer_painter(ui.layer_id());
        painter.rect_stroke(rect, 4.0, stroke, egui::StrokeKind::Inside);
    }
    ui.ctx().set_cursor_icon(if target.is_some() {
        CursorIcon::Grabbing
    } else {
        CursorIcon::NoDrop
    });
    egui::Area::new(Id::unique("feuillet-dragged"))
        .order(Order::Tooltip)
        .interactable(false)
        .pivot(Align2::LEFT_TOP)
        .fixed_pos(at + Vec2::new(14.0, 10.0))
        .show(ui.ctx(), |ui| {
            Frame::popup(ui.style()).show(ui, |ui| {
                ui.add(egui::Label::new(text).extend());
            });
        });
}
