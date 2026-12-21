//! The handle left of the block under the pointer: drag it to move the block (or the selected blocks, when
//! it belongs to the selection); click it for the block menu (turn into, duplicate, delete, move). Every
//! entry is also a command with a shortcut, so the handle is a mouse convenience, not the only way.

use egui::{Area, CursorIcon, Frame, Id, Order, Pos2, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};
use feuillet_core::{BlockId, Pos, Selection};

use super::EditorView;
use crate::commands::Command;
use crate::i18n::tr;
use crate::theme::Tokens;

/// Width of the handle, and its gap to the text column.
const HANDLE_W: f32 = 16.0;
const HANDLE_GAP: f32 = 10.0;

impl EditorView {
    /// The block a document-space y falls in (blocks own the gap above them).
    fn block_at_y(&self, y: f32) -> Option<usize> {
        let blocks = self.layout.blocks();
        let i = blocks.partition_point(|b| b.top + b.height < y);
        (i < blocks.len()).then_some(i)
    }

    /// Where a dragged block would land: the index of the block it goes before (`len`: the end).
    fn drop_gap(&self, y: f32) -> usize {
        self.layout
            .blocks()
            .iter()
            .position(|b| y < b.top + b.height / 2.0)
            .unwrap_or(self.layout.blocks().len())
    }

    fn handle_rect(&self, i: usize, tokens: &Tokens) -> Option<Rect> {
        let b = self.layout.blocks().get(i)?;
        let row = b
            .galley
            .rows
            .first()
            .map_or(tokens.body_size * tokens.line_height, |r| {
                r.max_y() - r.min_y()
            });
        let left = self.origin.x - HANDLE_GAP - HANDLE_W;
        Some(Rect::from_min_size(
            pos2(left, self.origin.y + b.top),
            vec2(HANDLE_W, row.max(tokens.body_size)),
        ))
    }

    /// Shows the handle and the drop line while dragging, and runs the block menu.
    pub(super) fn block_handles(&mut self, ui: &Ui, editor: Id, width: f32, tokens: &Tokens) {
        let now = ui.input(|i| i.time);
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let origin = self.origin.to_vec2();
        // The block under the pointer, when the pointer is over the page or its left margin.
        let hovered = pointer.and_then(|p| {
            let local = p - origin;
            let inside = local.x >= -(HANDLE_GAP + HANDLE_W + 8.0) && local.x <= width;
            if inside && ui.clip_rect().contains(p) {
                self.block_at_y(local.y)
            } else {
                None
            }
        });
        let dragged = self
            .handle_drag
            .and_then(|(id, _)| self.editor.doc().index_of(id));
        let shown = dragged.or(if self.drag.is_none() { hovered } else { None });
        self.handle_rect = shown.and_then(|i| self.handle_rect(i, tokens));
        let (Some(i), Some(rect)) = (shown, self.handle_rect) else {
            return;
        };
        let block = self.layout.blocks()[i].id;
        let r = ui.interact(rect, editor.with("block-handle"), Sense::click_and_drag());
        r.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, tr("Move or change this block"))
        });
        let color = if r.hovered() || r.dragged() {
            tokens.text
        } else {
            tokens.marker
        };
        paint_dots(ui, rect, color);
        if r.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        // The block is fixed on the press: by the time the drag starts, the pointer may be over the next.
        if r.is_pointer_button_down_on() && self.handle_drag.is_none() {
            self.handle_drag = Some((block, None));
        }
        if r.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            if let Some(p) = pointer {
                let gap = self.drop_gap(p.y - origin.y);
                if let Some((_, target)) = &mut self.handle_drag {
                    *target = Some(gap);
                }
                let blocks = self.layout.blocks();
                let y = match blocks.get(gap) {
                    Some(b) => b.top - tokens.block_gap / 2.0,
                    None => blocks
                        .last()
                        .map_or(0.0, |b| b.top + b.height + tokens.block_gap / 2.0),
                };
                ui.painter().hline(
                    self.origin.x..=self.origin.x + width,
                    self.origin.y + y,
                    Stroke::new(2.0, tokens.caret),
                );
            }
        }
        if r.drag_stopped() {
            // The drop target as of the last frame of the drag: on release the pointer may be gone.
            if let Some((id, Some(gap))) = self.handle_drag.take() {
                let before = self.layout.blocks().get(gap).map(|b| b.id);
                let (first, last) = self.blocks_for(id);
                self.editor.move_blocks_to(first, last, before, now);
                self.refocus = true;
            }
        } else if !r.dragged() && !r.is_pointer_button_down_on() {
            self.handle_drag = None;
        }
        if r.clicked() {
            self.block_menu = Some((block, rect.left_bottom(), ui.ctx().cumulative_pass_nr()));
        }
    }

    /// The blocks an action on `block` applies to: the selected blocks when it is one of them, otherwise
    /// just it.
    fn blocks_for(&self, block: BlockId) -> (BlockId, BlockId) {
        let doc = self.editor.doc();
        let (s, e) = self.editor.selection().ordered(doc);
        let (Some(a), Some(b), Some(i)) = (
            doc.index_of(s.block),
            doc.index_of(e.block),
            doc.index_of(block),
        ) else {
            return (block, block);
        };
        if (a..=b).contains(&i) {
            (s.block, e.block)
        } else {
            (block, block)
        }
    }

    /// The block menu, opened by a click on the handle.
    pub(super) fn block_menu(&mut self, ui: &Ui) {
        let Some((block, at, opened)) = self.block_menu else {
            return;
        };
        let now = ui.input(|i| i.time);
        let mut run = None;
        let area = Area::new(Id::unique("feuillet-block-menu"))
            .order(Order::Foreground)
            .fixed_pos(at + Vec2::new(0.0, 4.0))
            .constrain(true)
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(200.0);
                    ui.menu_button(tr("Turn into"), |ui| {
                        for cmd in [
                            Command::Paragraph,
                            Command::Heading(1),
                            Command::Heading(2),
                            Command::Heading(3),
                            Command::BulletList,
                            Command::NumberedList,
                            Command::Checklist,
                            Command::Quote,
                        ] {
                            if menu_entry(ui, cmd).clicked() {
                                run = Some(cmd);
                                ui.close();
                            }
                        }
                    });
                    for cmd in [
                        Command::DuplicateBlocks,
                        Command::DeleteBlocks,
                        Command::MoveUp,
                        Command::MoveDown,
                    ] {
                        if menu_entry(ui, cmd).clicked() {
                            run = Some(cmd);
                        }
                    }
                });
            });
        let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if let Some(cmd) = run {
            // The command acts on this block, or on the selection when the block is in it.
            let (first, last) = self.blocks_for(block);
            if first == last {
                self.editor
                    .set_selection(Selection::caret(Pos::new(block, 0)));
            }
            self.block_menu = None;
            self.run_command(ui.ctx(), cmd, now);
            self.refocus = true;
        } else if escape
            // The click that opened the menu is outside it too.
            || (area.response.clicked_elsewhere() && ui.ctx().cumulative_pass_nr() > opened)
        {
            self.block_menu = None;
            self.refocus = true;
        }
    }
}

/// A menu entry: the command's name, its shortcut on the right, framed only under the pointer.
fn menu_entry(ui: &mut Ui, cmd: Command) -> egui::Response {
    let mut b = egui::Button::new(cmd.name()).frame_when_inactive(false);
    if let Some(sc) = cmd.shortcut_text(ui.ctx()) {
        b = b.shortcut_text(sc);
    }
    ui.add(b)
}

/// Six dots, two columns of three: the usual sign for "drag me".
fn paint_dots(ui: &Ui, rect: Rect, color: egui::Color32) {
    let c = rect.center();
    for dx in [-3.0, 3.0] {
        for dy in [-5.0, 0.0, 5.0] {
            ui.painter()
                .circle_filled(Pos2::new(c.x + dx, c.y + dy), 1.6, color);
        }
    }
}
