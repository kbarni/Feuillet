//! Positions and selections, addressed by block id and char offset so they survive edits elsewhere.

use crate::id::BlockId;
use crate::model::Document;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pos {
    pub block: BlockId,
    /// Char offset in the block's text, from 0 to its char length.
    pub offset: usize,
}

impl Pos {
    pub fn new(block: BlockId, offset: usize) -> Self {
        Self { block, offset }
    }

    /// Whether the position points into an existing block, within its text.
    pub fn is_valid(&self, doc: &Document) -> bool {
        doc.get(self.block)
            .is_some_and(|b| self.offset <= b.char_len())
    }

    /// Orders positions in document order; `None` if either is invalid.
    pub fn cmp_in(&self, other: &Pos, doc: &Document) -> Option<std::cmp::Ordering> {
        let a = doc.index_of(self.block)?;
        let b = doc.index_of(other.block)?;
        Some((a, self.offset).cmp(&(b, other.offset)))
    }
}

/// A selection: `anchor` stays put while `head` (where the caret is drawn) moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Pos,
    pub head: Pos,
}

impl Selection {
    pub fn caret(pos: Pos) -> Self {
        Self {
            anchor: pos,
            head: pos,
        }
    }

    pub fn is_caret(&self) -> bool {
        self.anchor == self.head
    }

    pub fn is_valid(&self, doc: &Document) -> bool {
        self.anchor.is_valid(doc) && self.head.is_valid(doc)
    }

    /// `(start, end)` in document order. Invalid positions are treated as equal.
    pub fn ordered(&self, doc: &Document) -> (Pos, Pos) {
        match self.anchor.cmp_in(&self.head, doc) {
            Some(std::cmp::Ordering::Greater) => (self.head, self.anchor),
            _ => (self.anchor, self.head),
        }
    }

    /// The selected char range inside block `idx`, if the selection covers any of it. A block fully inside
    /// a multi-block selection reports `(0, len)` and `true` for "the newline after it is selected too".
    pub fn range_in_block(&self, doc: &Document, idx: usize) -> Option<(usize, usize, bool)> {
        if self.is_caret() {
            return None;
        }
        let (s, e) = self.ordered(doc);
        let si = doc.index_of(s.block)?;
        let ei = doc.index_of(e.block)?;
        if idx < si || idx > ei {
            return None;
        }
        let len = doc.blocks()[idx].char_len();
        let from = if idx == si { s.offset } else { 0 };
        let to = if idx == ei { e.offset } else { len };
        Some((from, to, idx < ei))
    }
}
