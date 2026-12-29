//! The outline: the document's headings in the sidebar (`Ctrl+Shift+O`). The heading of the section the
//! caret is in is marked; a click or Enter on a heading moves the caret there. Arrows move between
//! headings (egui focus), Escape goes back to the text. Dragging a heading, or `Alt+↑/↓` on it, moves its
//! whole section.

use egui::{Key, Modifiers, RichText, Sense, Stroke, Ui};
use feuillet_core::{BlockId, BlockKind, Document, comments, containers};

use crate::i18n::tr;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    pub block: BlockId,
    pub level: u8,
    pub text: String,
}

/// The headings of a document, in order.
pub fn headings(doc: &Document) -> Vec<Heading> {
    doc.blocks()
        .iter()
        .filter_map(|b| match b.kind {
            BlockKind::Heading(level) => Some(Heading {
                block: b.id,
                level,
                text: comments::without(b).into_owned(),
            }),
            _ => None,
        })
        .collect()
}

/// The heading whose section holds `block`. A heading in a callout only counts inside that callout.
pub fn section_of(doc: &Document, headings: &[Heading], block: BlockId) -> Option<usize> {
    let heading = containers::section_of(doc, block)?;
    headings.iter().position(|h| h.block == heading)
}

/// What the user did in the outline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Go to this heading.
    Go(BlockId),
    /// Move this heading's section past its previous or next sibling.
    Move { heading: BlockId, up: bool },
    /// Move this heading's section right before a block (`None`: to the end).
    MoveTo {
        heading: BlockId,
        before: Option<BlockId>,
    },
}

#[derive(Debug, Default)]
pub struct Outline {
    /// Headings as of `rev`.
    cache: Option<(u64, Vec<Heading>)>,
    /// Give keyboard focus to this heading on the next frame; `Some(None)`: to the current one.
    focus_pending: Option<Option<BlockId>>,
}

impl Outline {
    /// Moves keyboard focus to the current heading on the next frame.
    pub fn focus(&mut self) {
        self.focus_pending = Some(None);
    }

    /// Shows the headings; returns what the user did.
    pub fn show(&mut self, ui: &mut Ui, doc: &Document, caret_block: BlockId) -> Option<Action> {
        // Taken even with no heading to give it to: one typed later must not take the keyboard.
        let focus = self.focus_pending.take();
        let rev = doc.revision();
        if self.cache.as_ref().is_none_or(|(r, _)| *r != rev) {
            self.cache = Some((rev, headings(doc)));
        }
        let heads = self
            .cache
            .as_ref()
            .map(|(_, h)| h.as_slice())
            .unwrap_or_default();
        ui.strong(tr("Outline"));
        ui.separator();
        if heads.is_empty() {
            ui.label(RichText::new(tr("No headings yet. Type # and a space to start one.")).weak());
            return None;
        }
        let current = section_of(doc, heads, caret_block);
        let row_h =
            ui.text_style_height(&egui::TextStyle::Button) + ui.spacing().item_spacing.y + 4.0;
        let mut chosen = None;
        let mut area = egui::ScrollArea::vertical().auto_shrink(false);
        // The heading to give the focus to: only the rows in view are drawn, so bring it there.
        let target = focus.map(|wanted| {
            let moved = wanted.and_then(|b| heads.iter().position(|h| h.block == b));
            moved.or(current).unwrap_or(0)
        });
        if let Some(t) = target {
            let step = row_h + ui.spacing().item_spacing.y;
            let middle = t as f32 * step - ui.available_height() / 2.0;
            area = area.vertical_scroll_offset(middle.max(0.0));
        }
        let line = Stroke::new(2.0, ui.visuals().selection.stroke.color);
        area.show_rows(ui, row_h, heads.len(), |ui, range| {
            for i in range {
                let h = &heads[i];
                ui.horizontal(|ui| {
                    ui.add_space(f32::from(h.level.saturating_sub(1)) * 12.0);
                    let label = if h.text.trim().is_empty() {
                        RichText::new(tr("(untitled heading)")).italics().weak()
                    } else if h.level == 1 {
                        RichText::new(&h.text).strong()
                    } else {
                        RichText::new(&h.text)
                    };
                    let on = current == Some(i);
                    let r = ui.selectable_label(on, label).interact(Sense::drag());
                    // Screen readers hear the current section as the selected item of the list.
                    ui.ctx().accesskit_node_builder(r.id, |n| {
                        n.set_role(egui::accesskit::Role::ListItem);
                        n.set_selected(on);
                    });
                    if target == Some(i) {
                        r.request_focus();
                    }
                    if r.clicked() {
                        chosen = Some(Action::Go(h.block));
                    }
                    if r.has_focus() {
                        let alt = |key| {
                            ui.input_mut(|i| {
                                i.consume_key(Modifiers::ALT, key)
                                    || i.consume_key(Modifiers::ALT | Modifiers::SHIFT, key)
                            })
                        };
                        for (key, up) in [(Key::ArrowUp, true), (Key::ArrowDown, false)] {
                            if alt(key) {
                                chosen = Some(Action::Move {
                                    heading: h.block,
                                    up,
                                });
                                // Keep the focus on the moved heading.
                                self.focus_pending = Some(Some(h.block));
                            }
                        }
                    }
                    r.dnd_set_drag_payload(h.block);
                    // Dropping on the upper half of a row puts the section before that heading, on
                    // the lower half before the next one.
                    if let Some(pointer) = ui.input(|i| i.pointer.interact_pos()) {
                        let upper = pointer.y < r.rect.center().y;
                        let before = if upper {
                            Some(h.block)
                        } else {
                            heads.get(i + 1).map(|n| n.block)
                        };
                        if r.dnd_hover_payload::<BlockId>().is_some() {
                            let y = if upper { r.rect.top() } else { r.rect.bottom() };
                            ui.painter().hline(r.rect.x_range(), y, line);
                        }
                        if let Some(dragged) = r.dnd_release_payload::<BlockId>() {
                            chosen = Some(Action::MoveTo {
                                heading: *dragged,
                                before,
                            });
                        }
                    }
                });
            }
        });
        chosen
    }
}
