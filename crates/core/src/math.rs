//! Commands for formulas: inline math on the selection, display formulas, their labels, and leaving a
//! block whose Enter key types a line break.

use std::fmt;

use crate::attrs::{self, Attrs};
use crate::editor::Editor;
use crate::history::EditKind;
use crate::id::BlockId;
use crate::inline::{self, Token};
use crate::model::{BlockKind, NewBlock};
use crate::numbering;
use crate::ops::{Op, OpError};
use crate::selection::{Pos, Selection};
use crate::spans::{self, Mark};
use crate::table;
use crate::text;

/// Why a label was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelError {
    /// Something else than letters, digits, `-`, `_`, `.` and `:`, or a last char that isn't a letter or
    /// digit (a reference would end before it).
    Invalid,
    /// Another block has this label.
    Taken,
}

impl fmt::Display for LabelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            LabelError::Invalid => "use letters, digits, - and _ only",
            LabelError::Taken => "another block has this label",
        })
    }
}

impl std::error::Error for LabelError {}

/// An empty display formula.
pub fn formula() -> NewBlock {
    let attrs = Attrs::default();
    NewBlock::new(BlockKind::Math { attrs }, "")
}

impl Editor {
    /// `$$` alone in a paragraph, with the caret after it, becomes a display formula. Returns whether it
    /// did.
    pub(crate) fn math_fence(&mut self, now: f64) -> bool {
        let pos = self.sel.head;
        let is_fence = self.sel.is_caret()
            && self.doc.get(pos.block).is_some_and(|b| {
                b.kind == BlockKind::Paragraph
                    && b.text.trim_end() == "$$"
                    && pos.offset == b.char_len()
            });
        is_fence
            && self.edit(EditKind::Other, now, |ed| {
                ed.delete_text(pos.block, 0, pos.offset)?;
                ed.set_kind_op(pos.block, formula().kind)?;
                Ok(Selection::caret(Pos::new(pos.block, 0)))
            })
    }

    /// `Ctrl+Shift+M`: the selected text becomes an inline formula; one the selection is in becomes text
    /// again. At a caret, inserts a formula with its content selected, to type over.
    pub fn toggle_inline_math(&mut self, now: f64) {
        let (s, e) = self.sel.ordered(&self.doc);
        let Some(b) = self.doc.get(s.block) else {
            return;
        };
        if s.block != e.block || !b.kind.is_text() {
            return;
        }
        let inside = inline::tokens(b).into_iter().find_map(|f| match f.token {
            Token::Math { display, .. } if f.start <= s.offset && e.offset <= f.end => {
                Some((f.start, f.end, if display { 2 } else { 1 }))
            }
            _ => None,
        });
        let chars: Vec<char> = b.text.chars().collect();
        if let Some((start, end, delim)) = inside {
            self.edit(EditKind::Other, now, |ed| {
                let spans =
                    spans::with_mark(&ed.block(s.block)?.spans, start, end, &Mark::Raw, false);
                ed.set_spans_op(s.block, spans)?;
                ed.delete_text(s.block, end - delim, end)?;
                ed.delete_text(s.block, start, start + delim)?;
                Ok(Selection {
                    anchor: Pos::new(s.block, start),
                    head: Pos::new(s.block, end - 2 * delim),
                })
            });
            return;
        }
        let (mut from, mut to) = (s.offset, e.offset);
        while from < to && chars[from].is_whitespace() {
            from += 1;
        }
        while to > from && chars[to - 1].is_whitespace() {
            to -= 1;
        }
        let source: String = chars[from..to].iter().collect();
        let taken = b.spans.iter().any(|m| {
            matches!(m.mark, Mark::Raw | Mark::Code) && m.start < to.max(from + 1) && m.end > from
        });
        if taken || source.contains(['$', '\n']) || source.contains(table::is_sep) {
            return;
        }
        let placeholder = source.is_empty();
        let tex = if placeholder { "x" } else { &source };
        let len = text::char_len(tex);
        self.edit(EditKind::Other, now, |ed| {
            ed.delete_text(s.block, from, to)?;
            ed.insert_plain(s.block, from, &format!("${tex}$"), &[Mark::Raw])?;
            Ok(if placeholder {
                Selection {
                    anchor: Pos::new(s.block, from + 1),
                    head: Pos::new(s.block, from + 1 + len),
                }
            } else {
                Selection::caret(Pos::new(s.block, from + len + 2))
            })
        });
    }

    /// Goes to the start of the block after the caret's, adding an empty paragraph when there is none: the
    /// way out of a block where Enter types a line break.
    pub fn leave_block(&mut self, now: f64) {
        let Some(i) = self.doc.index_of(self.sel.head.block) else {
            return;
        };
        if let Some(next) = self.doc.blocks().get(i + 1) {
            let to = Pos::new(next.id, 0);
            self.set_selection(Selection::caret(to));
            return;
        }
        let depth = self.doc.blocks()[i].depth;
        self.edit(EditKind::Other, now, |ed| {
            let id = ed.doc.new_id();
            ed.run(Op::InsertBlock {
                at: i + 1,
                id,
                block: NewBlock::new(BlockKind::Paragraph, "").depth(depth),
            })?;
            Ok(Selection::caret(Pos::new(id, 0)))
        });
    }

    /// Sets the label of a display formula, which also numbers it; an empty one removes it. `eq:` is added
    /// when missing.
    pub fn set_equation_label(
        &mut self,
        block: BlockId,
        label: &str,
        now: f64,
    ) -> Result<(), LabelError> {
        let name = label.trim().trim_start_matches(['#', '@']);
        let name = name.strip_prefix("eq:").unwrap_or(name);
        let id = if name.is_empty() {
            None
        } else if attrs::is_name(name) && name.ends_with(char::is_alphanumeric) {
            Some(format!("eq:{name}"))
        } else {
            return Err(LabelError::Invalid);
        };
        let taken = self
            .doc
            .blocks()
            .iter()
            .any(|b| b.id != block && id.is_some() && numbering::label_of(b) == id);
        if taken {
            return Err(LabelError::Taken);
        }
        self.edit(EditKind::Other, now, |ed| {
            let BlockKind::Math { attrs } = &ed.block(block)?.kind else {
                return Err(OpError::Mismatch);
            };
            let attrs = Attrs {
                id,
                ..attrs.clone()
            };
            ed.set_kind_op(block, BlockKind::Math { attrs })?;
            Ok(ed.sel)
        });
        Ok(())
    }

    /// Replaces the chars `from..to` of the caret's block (a command being typed) with `with`, and puts the
    /// caret `caret` chars into it. A line break becomes a space where a block can't hold one.
    pub fn complete_command(&mut self, from: usize, to: usize, with: &str, caret: usize, now: f64) {
        let block = self.sel.head.block;
        self.edit(EditKind::Other, now, |ed| {
            let b = ed.block(block)?;
            if from > to || to > b.char_len() {
                return Err(OpError::Mismatch);
            }
            let with = if b.kind.is_source() {
                with.to_owned()
            } else {
                with.replace('\n', " ")
            };
            ed.delete_text(block, from, to)?;
            let marks = spans::marks_for_typing(&ed.block(block)?.spans, from);
            let len = ed.insert_plain(block, from, &with, &marks)?;
            Ok(Selection::caret(Pos::new(block, from + caret.min(len))))
        });
    }
}
