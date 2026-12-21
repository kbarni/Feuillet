//! Primitive operations on the document. Every edit is a sequence of these, and each one has an exact
//! inverse, which is what undo applies. Operations check their preconditions and refuse (without changing
//! anything) when they don't hold.

use crate::id::BlockId;
use crate::model::{Block, BlockKind, Document};
use crate::spans::{self, Span};
use crate::text::{byte_of, char_len};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    /// Inserts `text` at char `at`; the inserted text gets exactly `spans` (relative to `at`, normalized).
    InsertText {
        block: BlockId,
        at: usize,
        text: String,
        spans: Vec<Span>,
    },
    /// Deletes `text` at char `at`; `spans` are the marks it had (relative), for the inverse.
    DeleteText {
        block: BlockId,
        at: usize,
        text: String,
        spans: Vec<Span>,
    },
    /// Moves the text (and marks) after `at` into a new block `new_block` inserted right after `block`.
    Split {
        block: BlockId,
        at: usize,
        new_block: BlockId,
        new_kind: BlockKind,
        new_indent: u8,
    },
    /// Appends `next` (the block right after `block`) to `block` and removes it. `at` is the char length of
    /// `block` before the merge; `next_kind` and `next_indent` describe `next`, for the inverse.
    Merge {
        block: BlockId,
        at: usize,
        next: BlockId,
        next_kind: BlockKind,
        next_indent: u8,
    },
    SetKind {
        block: BlockId,
        from: BlockKind,
        to: BlockKind,
    },
    SetIndent {
        block: BlockId,
        from: u8,
        to: u8,
    },
    /// Replaces a block's marks.
    SetSpans {
        block: BlockId,
        from: Vec<Span>,
        to: Vec<Span>,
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
            Op::InsertText {
                block,
                at,
                text,
                spans,
            } => Op::DeleteText {
                block,
                at,
                text,
                spans,
            },
            Op::DeleteText {
                block,
                at,
                text,
                spans,
            } => Op::InsertText {
                block,
                at,
                text,
                spans,
            },
            Op::Split {
                block,
                at,
                new_block,
                new_kind,
                new_indent,
            } => Op::Merge {
                block,
                at,
                next: new_block,
                next_kind: new_kind,
                next_indent: new_indent,
            },
            Op::Merge {
                block,
                at,
                next,
                next_kind,
                next_indent,
            } => Op::Split {
                block,
                at,
                new_block: next,
                new_kind: next_kind,
                new_indent: next_indent,
            },
            Op::SetKind { block, from, to } => Op::SetKind {
                block,
                from: to,
                to: from,
            },
            Op::SetIndent { block, from, to } => Op::SetIndent {
                block,
                from: to,
                to: from,
            },
            Op::SetSpans { block, from, to } => Op::SetSpans {
                block,
                from: to,
                to: from,
            },
        }
    }

    pub fn apply(&self, doc: &mut Document) -> Result<(), OpError> {
        let idx_of = |doc: &Document, id: BlockId| doc.index_of(id).ok_or(OpError::NoSuchBlock(id));
        match self {
            Op::InsertText {
                block,
                at,
                text,
                spans,
            } => {
                let idx = idx_of(doc, *block)?;
                let len = char_len(text);
                if *at > doc.blocks()[idx].char_len() || spans.iter().any(|s| s.end > len) {
                    return Err(OpError::OutOfRange);
                }
                let b = doc.block_mut(idx);
                let byte = byte_of(&b.text, *at);
                b.text.insert_str(byte, text);
                b.spans = spans::after_insert(&b.spans, *at, len, spans);
            }
            Op::DeleteText {
                block,
                at,
                text,
                spans,
            } => {
                let idx = idx_of(doc, *block)?;
                let b = &doc.blocks()[idx];
                if *at > b.char_len() {
                    return Err(OpError::OutOfRange);
                }
                let from = byte_of(&b.text, *at);
                let len = char_len(text);
                if !b.text[from..].starts_with(text.as_str())
                    || spans::extract(&b.spans, *at, at + len) != *spans
                {
                    return Err(OpError::Mismatch);
                }
                let b = doc.block_mut(idx);
                b.text.replace_range(from..from + text.len(), "");
                b.spans = spans::after_delete(&b.spans, *at, at + len);
            }
            Op::Split {
                block,
                at,
                new_block,
                new_kind,
                new_indent,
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
                let (head_spans, tail_spans) = spans::split(&b.spans, *at);
                b.spans = head_spans;
                doc.insert_block(
                    idx + 1,
                    Block {
                        id: *new_block,
                        kind: new_kind.clone(),
                        text: tail,
                        spans: tail_spans,
                        indent: *new_indent,
                        rev: 0,
                    },
                );
            }
            Op::Merge {
                block,
                at,
                next,
                next_kind,
                next_indent,
            } => {
                let idx = idx_of(doc, *block)?;
                let n = doc.blocks().get(idx + 1).ok_or(OpError::Mismatch)?;
                if n.id != *next
                    || n.kind != *next_kind
                    || n.indent != *next_indent
                    || doc.blocks()[idx].char_len() != *at
                {
                    return Err(OpError::Mismatch);
                }
                let removed = doc.remove_block(idx + 1);
                let b = doc.block_mut(idx);
                b.text.push_str(&removed.text);
                b.spans = spans::concat(&b.spans, *at, &removed.spans);
            }
            Op::SetKind { block, from, to } => {
                let idx = idx_of(doc, *block)?;
                if doc.blocks()[idx].kind != *from {
                    return Err(OpError::Mismatch);
                }
                doc.block_mut(idx).kind = to.clone();
            }
            Op::SetIndent { block, from, to } => {
                let idx = idx_of(doc, *block)?;
                if doc.blocks()[idx].indent != *from {
                    return Err(OpError::Mismatch);
                }
                doc.block_mut(idx).indent = *to;
            }
            Op::SetSpans { block, from, to } => {
                let idx = idx_of(doc, *block)?;
                let b = &doc.blocks()[idx];
                if b.spans != *from || to.iter().any(|s| s.end > b.char_len()) {
                    return Err(OpError::Mismatch);
                }
                doc.block_mut(idx).spans = to.clone();
            }
        }
        Ok(())
    }
}
