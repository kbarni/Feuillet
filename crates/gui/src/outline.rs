//! The outline: the document's headings in a side panel (`Ctrl+Shift+O`). The heading of the section the
//! caret is in is marked; a click or Enter on a heading moves the caret there. Arrows move between
//! headings (egui focus), Escape goes back to the text.

use egui::{RichText, Ui};
use feuillet_core::{BlockId, BlockKind, Document};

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
                text: b.text.clone(),
            }),
            _ => None,
        })
        .collect()
}

/// The heading whose section holds `block`: the last heading at or before it.
pub fn section_of(doc: &Document, headings: &[Heading], block: BlockId) -> Option<usize> {
    let at = doc.index_of(block)?;
    headings
        .iter()
        .rposition(|h| doc.index_of(h.block).is_some_and(|i| i <= at))
}

#[derive(Debug, Default)]
pub struct Outline {
    /// Headings as of `rev`.
    cache: Option<(u64, Vec<Heading>)>,
    focus_pending: bool,
}

impl Outline {
    /// Moves keyboard focus to the current heading on the next frame.
    pub fn focus(&mut self) {
        self.focus_pending = true;
    }

    /// Shows the headings; returns the one chosen.
    pub fn show(&mut self, ui: &mut Ui, doc: &Document, caret_block: BlockId) -> Option<BlockId> {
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
        let focus = std::mem::take(&mut self.focus_pending);
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(
            ui,
            row_h,
            heads.len(),
            |ui, range| {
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
                        let r = ui.selectable_label(on, label);
                        // Screen readers hear the current section as the selected item of the list.
                        ui.ctx().accesskit_node_builder(r.id, |n| {
                            n.set_role(egui::accesskit::Role::ListItem);
                            n.set_selected(on);
                        });
                        if on && focus {
                            r.request_focus();
                        }
                        if r.clicked() {
                            chosen = Some(h.block);
                        }
                    });
                }
            },
        );
        chosen
    }
}
