//! The document model. For M0 a document is a flat list of blocks of plain text; inline marks, nesting and
//! the other block kinds of the design document (§5.3) come with M1.

use std::collections::HashMap;

use crate::id::BlockId;
use crate::text::char_len;

/// What a block is. Its text is stored separately in [`Block::text`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Paragraph,
    /// Level 1 to 3 (4 to 6 are kept on import, not offered).
    Heading(u8),
    ListItem {
        ordered: bool,
        /// `Some` for a checklist item.
        checked: Option<bool>,
    },
    Quote,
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
            BlockKind::Paragraph | BlockKind::Heading(_) => BlockKind::Paragraph,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Block {
    pub id: BlockId,
    pub kind: BlockKind,
    pub text: String,
    /// Bumped on every change, so views can cache layout per block. Not part of the content.
    pub rev: u64,
}

impl Block {
    pub fn char_len(&self) -> usize {
        char_len(&self.text)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Document {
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

    pub fn from_blocks(blocks: impl IntoIterator<Item = (BlockKind, String)>) -> Self {
        let mut doc = Document::default();
        for (kind, text) in blocks {
            let id = doc.new_id();
            let rev = doc.bump();
            doc.blocks.push(Block {
                id,
                kind,
                text,
                rev,
            });
        }
        if doc.blocks.is_empty() {
            let id = doc.new_id();
            doc.blocks.push(Block {
                id,
                kind: BlockKind::Paragraph,
                text: String::new(),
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

    /// Changes whenever any block changes; views use it to cache document-wide results (word counts).
    pub fn revision(&self) -> u64 {
        self.next_rev
    }

    /// A fresh id, never used in this document before.
    pub fn new_id(&mut self) -> BlockId {
        self.next_id += 1;
        BlockId(self.next_id)
    }

    /// Same blocks, kinds and text, ignoring revisions.
    pub fn same_content(&self, other: &Document) -> bool {
        self.blocks.len() == other.blocks.len()
            && self
                .blocks
                .iter()
                .zip(&other.blocks)
                .all(|(a, b)| a.id == b.id && a.kind == b.kind && a.text == b.text)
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

    pub(crate) fn insert_block(&mut self, idx: usize, id: BlockId, kind: BlockKind, text: String) {
        let rev = self.bump();
        self.next_id = self.next_id.max(id.0);
        self.blocks.insert(
            idx,
            Block {
                id,
                kind,
                text,
                rev,
            },
        );
        self.reindex(idx);
    }

    pub(crate) fn remove_block(&mut self, idx: usize) -> Block {
        let removed = self.blocks.remove(idx);
        self.index.remove(&removed.id);
        self.reindex(idx);
        removed
    }

    /// Updates the index for blocks from `from` on, after an insert or remove shifted them.
    fn reindex(&mut self, from: usize) {
        for (i, b) in self.blocks.iter().enumerate().skip(from) {
            self.index.insert(b.id, i);
        }
    }
}
