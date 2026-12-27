//! The list of a popup: the palette, the folders to move to, completion, the pickers.

use egui::{ScrollArea, Ui};

/// The room left under a list in a low window.
const MARGIN: f32 = 16.0;
/// A list that scrolls is never lower than this.
const LEAST: f32 = 64.0;

/// A list in a popup, at most `most` high; `top` is the popup's distance from the top of the window when it
/// can't move up. A popup keeps its last size and gives its content only that room, so the list asks for all
/// its height when it scrolls: otherwise it stays as short as its shortest results.
pub(crate) fn list(ui: &Ui, top: f32, most: f32) -> ScrollArea {
    let above = top + ui.cursor().top() - ui.min_rect().top();
    let room = ui.ctx().content_rect().height() - above - MARGIN;
    let height = room.min(most).max(LEAST);
    ScrollArea::vertical()
        .max_height(height)
        .min_scrolled_height(height)
}
