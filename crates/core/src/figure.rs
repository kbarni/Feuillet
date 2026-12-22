//! Commands on a picture: its width, alignment, label, file and caption. Each is one undo step and leaves
//! the selection where it is.

use crate::attrs::{Attrs, is_name};
use crate::editor::Editor;
use crate::history::EditKind;
use crate::id::BlockId;
use crate::model::BlockKind;
use crate::numbering::label_of;
use crate::ops::OpError;
use crate::selection::{Pos, Selection};
use crate::text::char_len;

/// What a figure's label starts with, so `@fig:x` can refer to it.
pub const LABEL_PREFIX: &str = "fig:";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelError {
    /// Blanks or signs that a label can't hold.
    BadName,
    /// Another block has this label.
    Taken,
}

impl Editor {
    /// Sets (`Some`) or removes an attribute of a picture: `width`, `align`…
    pub fn set_image_attr(&mut self, block: BlockId, key: &str, value: Option<&str>, now: f64) {
        self.change_image(block, now, |_, attrs| attrs.set(key, value));
    }

    /// Sets or removes a picture's width. A height goes: the picture keeps its proportions.
    pub fn set_image_width(&mut self, block: BlockId, width: Option<&str>, now: f64) {
        self.change_image(block, now, |_, attrs| {
            attrs.set("width", width);
            attrs.set("height", None);
        });
    }

    /// Points a picture to another file (or address).
    pub fn set_image_url(&mut self, block: BlockId, to: &str, now: f64) {
        self.change_image(block, now, |url, _| *url = to.to_owned());
    }

    /// Sets a picture's label; an empty one removes it. `gs` is taken as `fig:gs`.
    pub fn set_image_label(
        &mut self,
        block: BlockId,
        label: &str,
        now: f64,
    ) -> Result<(), LabelError> {
        let label = label.trim().trim_start_matches(['#', '@']);
        let name = label.strip_prefix(LABEL_PREFIX).unwrap_or(label);
        if name.is_empty() {
            self.change_image(block, now, |_, attrs| attrs.id = None);
            return Ok(());
        }
        if !is_name(name) {
            return Err(LabelError::BadName);
        }
        let id = format!("{LABEL_PREFIX}{name}");
        let taken = |b: &crate::model::Block| b.id != block && label_of(b).as_ref() == Some(&id);
        if self.doc().blocks().iter().any(taken) {
            return Err(LabelError::Taken);
        }
        self.change_image(block, now, |_, attrs| attrs.id = Some(id));
        Ok(())
    }

    /// Replaces a picture's caption with plain text. Nothing happens when it already reads so: its
    /// formatting stays.
    pub fn set_image_caption(&mut self, block: BlockId, caption: &str, now: f64) {
        let caption = caption.replace(['\n', '\r', '\t'], " ");
        self.edit(EditKind::Other, now, |ed| {
            let b = ed.block(block)?;
            if !matches!(b.kind, BlockKind::Image { .. }) || b.text == caption {
                return Ok(ed.selection());
            }
            let len = b.char_len();
            ed.delete_text(block, 0, len)?;
            ed.insert_plain(block, 0, &caption, &[])?;
            // A selection in the old caption goes to the end of the new one.
            let end = Pos::new(block, char_len(&caption));
            let keep = |p: Pos| if p.block == block { end } else { p };
            let sel = ed.selection();
            Ok(Selection {
                anchor: keep(sel.anchor),
                head: keep(sel.head),
            })
        });
    }

    fn change_image(
        &mut self,
        block: BlockId,
        now: f64,
        change: impl FnOnce(&mut String, &mut Attrs),
    ) {
        self.edit(EditKind::Other, now, |ed| {
            let BlockKind::Image { mut url, mut attrs } = ed.block(block)?.kind.clone() else {
                return Err(OpError::Mismatch);
            };
            change(&mut url, &mut attrs);
            ed.set_kind_op(block, BlockKind::Image { url, attrs })?;
            Ok(ed.selection())
        });
    }
}
