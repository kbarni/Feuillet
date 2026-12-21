//! Primitive operations on the document. Every edit is a sequence of these, and each one has an exact
//! inverse, which is what undo applies. Operations check their preconditions and refuse (without changing
//! anything) when they don't hold.

use crate::id::BlockId;
use crate::model::{BlockKind, Document};
use crate::text::{byte_of, char_len};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    InsertText {
        block: BlockId,
        at: usize,
        text: String,
    },
    DeleteText {
        block: BlockId,
        at: usize,
        text: String,
    },
    /// Moves the text after `at` into a new block `new_block` inserted right after `block`.
    Split {
        block: BlockId,
        at: usize,
        new_block: BlockId,
        new_kind: BlockKind,
    },
    /// Appends the text of `next` (the block right after `block`) to `block` and removes `next`. `at` is the
    /// char length of `block` before the merge.
    Merge {
        block: BlockId,
        at: usize,
        next: BlockId,
        next_kind: BlockKind,
    },
    SetKind {
        block: BlockId,
        from: BlockKind,
        to: BlockKind,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpError {
    NoSuchBlock(BlockId),
    OutOfRange,
    Mismatch,
}

impl std::fmt::Display for OpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpError::NoSuchBlock(id) => write!(f, "no block {}", id.0),
            OpError::OutOfRange => f.write_str("offset out of range"),
            OpError::Mismatch => f.write_str("document does not match the operation"),
        }
    }
}

impl std::error::Error for OpError {}

impl Op {
    pub fn inverse(&self) -> Op {
        match self.clone() {
            Op::InsertText { block, at, text } => Op::DeleteText { block, at, text },
            Op::DeleteText { block, at, text } => Op::InsertText { block, at, text },
            Op::Split {
                block,
                at,
                new_block,
                new_kind,
            } => Op::Merge {
                block,
                at,
                next: new_block,
                next_kind: new_kind,
            },
            Op::Merge {
                block,
                at,
                next,
                next_kind,
            } => Op::Split {
                block,
                at,
                new_block: next,
                new_kind: next_kind,
            },
            Op::SetKind { block, from, to } => Op::SetKind {
                block,
                from: to,
                to: from,
            },
        }
    }

    pub fn apply(&self, doc: &mut Document) -> Result<(), OpError> {
        let idx_of = |doc: &Document, id: BlockId| doc.index_of(id).ok_or(OpError::NoSuchBlock(id));
        match self {
            Op::InsertText { block, at, text } => {
                let idx = idx_of(doc, *block)?;
                if *at > doc.blocks()[idx].char_len() {
                    return Err(OpError::OutOfRange);
                }
                let b = doc.block_mut(idx);
                let byte = byte_of(&b.text, *at);
                b.text.insert_str(byte, text);
            }
            Op::DeleteText { block, at, text } => {
                let idx = idx_of(doc, *block)?;
                let cur = &doc.blocks()[idx].text;
                let from = byte_of(cur, *at);
                if *at > char_len(cur) {
                    return Err(OpError::OutOfRange);
                }
                if !cur[from..].starts_with(text.as_str()) {
                    return Err(OpError::Mismatch);
                }
                doc.block_mut(idx)
                    .text
                    .replace_range(from..from + text.len(), "");
            }
            Op::Split {
                block,
                at,
                new_block,
                new_kind,
            } => {
                let idx = idx_of(doc, *block)?;
                if *at > doc.blocks()[idx].char_len() {
                    return Err(OpError::OutOfRange);
                }
                if doc.index_of(*new_block).is_some() {
                    return Err(OpError::Mismatch);
                }
                let b = doc.block_mut(idx);
                let byte = byte_of(&b.text, *at);
                let tail = b.text.split_off(byte);
                doc.insert_block(idx + 1, *new_block, new_kind.clone(), tail);
            }
            Op::Merge {
                block,
                at,
                next,
                next_kind,
            } => {
                let idx = idx_of(doc, *block)?;
                let n = doc.blocks().get(idx + 1).ok_or(OpError::Mismatch)?;
                if n.id != *next || n.kind != *next_kind || doc.blocks()[idx].char_len() != *at {
                    return Err(OpError::Mismatch);
                }
                let removed = doc.remove_block(idx + 1);
                doc.block_mut(idx).text.push_str(&removed.text);
            }
            Op::SetKind { block, from, to } => {
                let idx = idx_of(doc, *block)?;
                if doc.blocks()[idx].kind != *from {
                    return Err(OpError::Mismatch);
                }
                doc.block_mut(idx).kind = to.clone();
            }
        }
        Ok(())
    }
}
