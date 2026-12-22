//! The document model: a flat list of blocks, each with plain text, inline marks over it, a kind and an
//! indent level. Nesting (a list inside a list) is the indent level, which is how the editor shows it;
//! the Markdown writer rebuilds the nested structure. Anything the model can't represent is a `Raw` block
//! that holds its Markdown source unchanged.

use std::collections::HashMap;

use crate::id::BlockId;
use crate::spans::{Span, normalize};
use crate::text::char_len;

/// What a block is. Its text is stored separately in [`Block::text`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Paragraph,
    /// Level 1 to 6 (only 1 to 3 are offered in menus).
    Heading(u8),
    ListItem {
        ordered: bool,
        /// `Some` for a checklist item.
        checked: Option<bool>,
    },
    Quote,
    Divider,
    /// Markdown source the editor can't represent (a table, code block, HTML…), kept and written back as
    /// is. Its text is the source and may contain newlines.
    Raw,
}

impl BlockKind {
    /// The kind a new block gets when this one is split by Enter.
    pub fn continuation(&self) -> BlockKind {
        match self {
            BlockKind::ListItem { ordered, checked } => BlockKind::ListItem {
                ordered: *ordered,
                checked: checked.map(|_| false),
            },
            BlockKind::Quote => BlockKind::Quote,
            _ => BlockKind::Paragraph,
        }
    }

    /// Whether the block's text is styled text (as opposed to a divider or raw source).
    pub fn is_text(&self) -> bool {
        !matches!(self, BlockKind::Divider | BlockKind::Raw)
    }

    /// Whether the block can be indented (nested). Only list items nest for now.
    pub fn nests(&self) -> bool {
        matches!(self, BlockKind::ListItem { .. })
    }
}

#[derive(Clone, Debug)]
pub struct Block {
    pub id: BlockId,
    pub kind: BlockKind,
    pub text: String,
    /// Inline marks, normalized (see [`crate::spans`]).
    pub spans: Vec<Span>,
    /// Nesting level, 0 for top level.
    pub indent: u8,
    /// Bumped on every change, so views can cache layout per block. Not part of the content.
    pub rev: u64,
}

impl Block {
    pub fn char_len(&self) -> usize {
        char_len(&self.text)
    }

    /// The block's content, without its id.
    pub(crate) fn to_new(&self) -> NewBlock {
        NewBlock {
            kind: self.kind.clone(),
            text: self.text.clone(),
            spans: self.spans.clone(),
            indent: self.indent,
        }
    }
}

/// A block to build a document from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewBlock {
    pub kind: BlockKind,
    pub text: String,
    pub spans: Vec<Span>,
    pub indent: u8,
}

impl NewBlock {
    pub fn new(kind: BlockKind, text: impl Into<String>) -> Self {
        Self {
            kind,
            text: text.into(),
            spans: Vec::new(),
            indent: 0,
        }
    }

    pub fn spans(mut self, spans: Vec<Span>) -> Self {
        self.spans = spans;
        self
    }

    pub fn indent(mut self, indent: u8) -> Self {
        self.indent = indent;
        self
    }
}

impl From<(BlockKind, String)> for NewBlock {
    fn from((kind, text): (BlockKind, String)) -> Self {
        NewBlock::new(kind, text)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Document {
    /// YAML front matter, without the `---` delimiters, kept as is.
    pub front_matter: Option<String>,
    blocks: Vec<Block>,
    /// Block id → index in `blocks`, kept in step with every insert and remove.
    index: HashMap<BlockId, usize>,
    next_id: u64,
    next_rev: u64,
}

impl Document {
    /// A document with one empty paragraph: a document always has at least one block.
    pub fn new() -> Self {
        Self::from_blocks([(BlockKind::Paragraph, String::new())])
    }

    pub fn from_blocks<B: Into<NewBlock>>(blocks: impl IntoIterator<Item = B>) -> Self {
        let mut doc = Document::default();
        for b in blocks {
            let NewBlock {
                kind,
                text,
                mut spans,
                indent,
            } = b.into();
            let len = char_len(&text);
            spans.iter_mut().for_each(|s| s.end = s.end.min(len));
            normalize(&mut spans);
            let id = doc.new_id();
            let rev = doc.bump();
            doc.blocks.push(Block {
                id,
                kind,
                text,
                spans,
                indent,
                rev,
            });
        }
        if doc.blocks.is_empty() {
            let id = doc.new_id();
            doc.blocks.push(Block {
                id,
                kind: BlockKind::Paragraph,
                text: String::new(),
                spans: Vec::new(),
                indent: 0,
                rev: 0,
            });
        }
        doc.reindex(0);
        doc
    }

    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    pub fn len(&self) -> usize {
        self.blocks.len()
    }

    /// Always false: a document has at least one block.
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    pub fn index_of(&self, id: BlockId) -> Option<usize> {
        self.index.get(&id).copied()
    }

    pub fn get(&self, id: BlockId) -> Option<&Block> {
        self.index_of(id).and_then(|i| self.blocks.get(i))
    }

    pub fn first(&self) -> &Block {
        &self.blocks[0]
    }

    pub fn last(&self) -> &Block {
        &self.blocks[self.blocks.len() - 1]
    }

    /// Changes whenever any block changes; views use it to cache document-wide results.
    pub fn revision(&self) -> u64 {
        self.next_rev
    }

    /// A fresh id, never used in this document before.
    pub fn new_id(&mut self) -> BlockId {
        self.next_id += 1;
        BlockId(self.next_id)
    }

    /// Same blocks (ids, kinds, text, marks, indents), ignoring revisions.
    pub fn same_content(&self, other: &Document) -> bool {
        self.front_matter == other.front_matter
            && self.blocks.len() == other.blocks.len()
            && self.blocks.iter().zip(&other.blocks).all(|(a, b)| {
                a.id == b.id
                    && a.kind == b.kind
                    && a.text == b.text
                    && a.spans == b.spans
                    && a.indent == b.indent
            })
    }

    /// The whole text, blocks separated by newlines.
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        for (i, b) in self.blocks.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            out.push_str(&b.text);
        }
        out
    }

    fn bump(&mut self) -> u64 {
        self.next_rev += 1;
        self.next_rev
    }

    pub(crate) fn block_mut(&mut self, idx: usize) -> &mut Block {
        let rev = self.bump();
        let b = &mut self.blocks[idx];
        b.rev = rev;
        b
    }

    pub(crate) fn insert_block(&mut self, idx: usize, block: Block) {
        let rev = self.bump();
        self.next_id = self.next_id.max(block.id.0);
        self.blocks.insert(idx, Block { rev, ..block });
        self.reindex(idx);
    }

    pub(crate) fn remove_block(&mut self, idx: usize) -> Block {
        self.bump();
        let removed = self.blocks.remove(idx);
        self.index.remove(&removed.id);
        self.reindex(idx);
        removed
    }

    /// Moves `count` blocks from index `from` so the first lands at index `to` (an index in the result).
    pub(crate) fn move_blocks(&mut self, from: usize, count: usize, to: usize) {
        self.bump();
        let moved: Vec<Block> = self.blocks.drain(from..from + count).collect();
        self.blocks.splice(to..to, moved);
        self.reindex(from.min(to));
    }

    pub(crate) fn set_front_matter(&mut self, front_matter: Option<String>) {
        self.bump();
        self.front_matter = front_matter;
    }

    /// Updates the index for blocks from `from` on, after an insert or remove shifted them.
    fn reindex(&mut self, from: usize) {
        for (i, b) in self.blocks.iter().enumerate().skip(from) {
            self.index.insert(b.id, i);
        }
    }
}
