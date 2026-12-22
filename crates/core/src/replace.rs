//! Replacing the whole document by another version of it (a reload from disk, a version from the history)
//! as one undo step that edits only what changed: the other blocks keep their ids, so the caret, the folds
//! and the layout of what didn't change stay as they are.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;

use crate::diff;
use crate::editor::Editor;
use crate::history::EditKind;
use crate::id::BlockId;
use crate::model::{Block, Document, NewBlock};
use crate::ops::{Op, OpError};
use crate::selection::{Pos, Selection};
use crate::text::char_len;

/// The most pairs of blocks compared for likeness between two unchanged ones; past it, blocks are paired in
/// order.
const MAX_PAIRS: usize = 4096;
/// The share of words two blocks must have in common (out of 100) to be versions of the same block.
const ALIKE: u32 = 30;

/// A block compared by its content.
struct Content<'a>(&'a Block);

impl PartialEq for Content<'_> {
    fn eq(&self, other: &Self) -> bool {
        let (a, b) = (self.0, other.0);
        a.text == b.text
            && a.kind == b.kind
            && a.spans == b.spans
            && a.indent == b.indent
            && a.depth == b.depth
    }
}

impl Eq for Content<'_> {}

impl Hash for Content<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.text.hash(state);
        self.0.indent.hash(state);
        self.0.depth.hash(state);
    }
}

/// What becomes of the blocks between two unchanged ones, in document order (indices in the old and new
/// documents).
#[derive(Clone, Copy, Debug)]
enum Step {
    Edit(usize, usize),
    Insert(usize),
    Remove(usize),
}

impl Editor {
    /// Makes the document hold exactly `blocks` and `front_matter`, as one undo step. Blocks that didn't
    /// change are not touched; a block that was reworded keeps its id. The caret and the selection stay on
    /// their text; where that text is gone, they go to what took its place.
    pub fn replace_document(
        &mut self,
        blocks: Vec<NewBlock>,
        front_matter: Option<String>,
        now: f64,
    ) {
        let target = Document::from_blocks(blocks);
        let old: Vec<Content<'_>> = self.doc().blocks().iter().map(Content).collect();
        let new: Vec<Content<'_>> = target.blocks().iter().map(Content).collect();
        let steps: Vec<(usize, Vec<Step>)> = diff::diff(&old, &new)
            .into_iter()
            .map(|c| {
                let end = c.old.end;
                (end, pair(self.doc().blocks(), target.blocks(), c))
            })
            .collect();
        let sel = self.selection();
        self.edit(EditKind::Other, now, |ed| {
            let from = ed.doc().front_matter.clone();
            if from != front_matter {
                ed.run(Op::SetFrontMatter {
                    from,
                    to: front_matter,
                })?;
            }
            let mut carets = [sel.anchor, sel.head];
            ed.replace_blocks(&target, &steps, &mut carets)?;
            Ok(Selection {
                anchor: ed.clamp(carets[0]),
                head: ed.clamp(carets[1]),
            })
        });
    }

    fn replace_blocks(
        &mut self,
        target: &Document,
        steps: &[(usize, Vec<Step>)],
        carets: &mut [Pos; 2],
    ) -> Result<(), OpError> {
        let ids: Vec<BlockId> = self.doc().blocks().iter().map(|b| b.id).collect();
        let mut gone = Vec::new();
        // From the end, so the indices before a step still hold. Removals wait until everything new is
        // in place: a document always has a block.
        for (end, steps) in steps.iter().rev() {
            // The block a caret goes to when its own is removed: the next one in place.
            let mut at = *end;
            for step in steps.iter().rev() {
                match *step {
                    Step::Edit(i, j) => {
                        self.change_block(ids[i], &target.blocks()[j], carets)?;
                        at = i;
                    }
                    Step::Insert(j) => {
                        let id = self.new_block_id();
                        self.run(Op::InsertBlock {
                            at,
                            id,
                            block: NewBlock::from(&target.blocks()[j]),
                        })?;
                    }
                    Step::Remove(i) => {
                        gone.push(ids[i]);
                        at = i;
                    }
                }
            }
        }
        for id in &gone {
            let Some(at) = self.doc().index_of(*id) else {
                continue;
            };
            if carets.iter().any(|c| c.block == *id) {
                let blocks = self.doc().blocks();
                let stays = |b: &&Block| !gone.contains(&b.id);
                let next = blocks[at + 1..].iter().find(stays);
                let to = next.or_else(|| blocks[..at].iter().rev().find(stays));
                if let Some(to) = to.map(|b| (b.id, b.char_len())) {
                    for c in carets.iter_mut().filter(|c| c.block == *id) {
                        *c = Pos::new(to.0, c.offset.min(to.1));
                    }
                }
            }
            self.remove_op(at)?;
        }
        Ok(())
    }

    /// Turns a block into another version of it, word by word, moving the carets that are in it.
    fn change_block(
        &mut self,
        id: BlockId,
        to: &Block,
        carets: &mut [Pos; 2],
    ) -> Result<(), OpError> {
        let b = self.block(id)?;
        if b.text != to.text {
            let text = b.text.clone();
            // The marks are set at the end, for the whole block.
            self.set_spans_op(id, Vec::new())?;
            let (a, z) = (diff::words(&text), diff::words(&to.text));
            let starts = |words: &[&str]| -> Vec<usize> {
                let mut at = 0;
                let mut out = vec![0];
                for w in words {
                    at += char_len(w);
                    out.push(at);
                }
                out
            };
            let (old_at, new_at) = (starts(&a), starts(&z));
            let changes = diff::diff_words(&a, &z);
            for c in carets.iter_mut().filter(|c| c.block == id) {
                c.offset = moved(c.offset, &changes, &old_at, &new_at);
            }
            for c in changes.iter().rev() {
                self.delete_text(id, old_at[c.old.start], old_at[c.old.end])?;
                let added = z[c.new.clone()].concat();
                if !added.is_empty() {
                    self.run(Op::InsertText {
                        block: id,
                        at: old_at[c.old.start],
                        text: added,
                        spans: Vec::new(),
                    })?;
                }
            }
        }
        self.set_kind_op(id, to.kind.clone())?;
        self.set_spans_op(id, to.spans.clone())?;
        self.set_indent_op(id, to.indent)?;
        self.set_depth_op(id, to.depth)
    }
}

/// Where a char offset of the old text is in the new one.
fn moved(offset: usize, changes: &[diff::Change], old_at: &[usize], new_at: &[usize]) -> usize {
    // The last change that starts before the offset decides.
    let last = changes
        .iter()
        .take_while(|c| old_at[c.old.start] < offset)
        .last();
    let Some(c) = last else { return offset };
    let (old, new) = (
        old_at[c.old.start]..old_at[c.old.end],
        new_at[c.new.start]..new_at[c.new.end],
    );
    if offset >= old.end {
        new.end + (offset - old.end)
    } else {
        (new.start + (offset - old.start)).min(new.end)
    }
}

/// Decides which old block of a change became which new one: the pairing, in order, with the most words in
/// common.
fn pair(old: &[Block], new: &[Block], change: diff::Change) -> Vec<Step> {
    let (a, b) = (change.old, change.new);
    let (n, m) = (a.len(), b.len());
    if (n, m) == (1, 1) || n * m > MAX_PAIRS {
        return in_order(old, new, a, b);
    }
    let words_a: Vec<_> = a.clone().map(|i| word_counts(&old[i])).collect();
    let words_b: Vec<_> = b.clone().map(|j| word_counts(&new[j])).collect();
    let score: Vec<Vec<u32>> = (0..n)
        .map(|i| {
            (0..m)
                .map(|j| {
                    if !can_become(&old[a.start + i], &new[b.start + j]) {
                        return 0;
                    }
                    let s = likeness(&words_a[i], &words_b[j]);
                    if s >= ALIKE { s } else { 0 }
                })
                .collect()
        })
        .collect();
    // best[i][j]: the best total for the blocks from i and from j on.
    let mut best = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let paired = match score[i][j] {
                0 => 0,
                s => s + best[i + 1][j + 1],
            };
            best[i][j] = paired.max(best[i + 1][j]).max(best[i][j + 1]);
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::with_capacity(n + m);
    while i < n || j < m {
        let (x, y) = (a.start + i, b.start + j);
        if i < n && j < m && score[i][j] > 0 && best[i][j] == score[i][j] + best[i + 1][j + 1] {
            out.push(Step::Edit(x, y));
            i += 1;
            j += 1;
        } else if i < n && (j == m || best[i][j] == best[i + 1][j]) {
            out.push(Step::Remove(x));
            i += 1;
        } else {
            out.push(Step::Insert(y));
            j += 1;
        }
    }
    out
}

/// Pairs blocks by their place alone.
fn in_order(old: &[Block], new: &[Block], a: Range<usize>, b: Range<usize>) -> Vec<Step> {
    let both = a.len().min(b.len());
    let mut out = Vec::with_capacity(a.len().max(b.len()));
    for (i, j) in a.clone().zip(b.clone()) {
        if can_become(&old[i], &new[j]) {
            out.push(Step::Edit(i, j));
        } else {
            out.extend([Step::Remove(i), Step::Insert(j)]);
        }
    }
    out.extend(a.skip(both).map(Step::Remove));
    out.extend(b.skip(both).map(Step::Insert));
    out
}

/// Whether two blocks can be versions of one: running text of any kind, or the same kind of special block
/// (a table doesn't become a paragraph).
fn can_become(a: &Block, b: &Block) -> bool {
    (a.kind.converts() && b.kind.converts() && a.kind.is_container() == b.kind.is_container())
        || std::mem::discriminant(&a.kind) == std::mem::discriminant(&b.kind)
}

fn word_counts(b: &Block) -> (HashMap<&str, u32>, u32) {
    let mut counts = HashMap::new();
    let mut total = 0;
    for w in diff::words(&b.text) {
        if !w.trim().is_empty() {
            *counts.entry(w).or_insert(0) += 1;
            total += 1;
        }
    }
    (counts, total)
}

/// The share of words two blocks have in common, out of 100.
fn likeness(a: &(HashMap<&str, u32>, u32), b: &(HashMap<&str, u32>, u32)) -> u32 {
    let most = a.1.max(b.1);
    if most == 0 {
        return 100;
    }
    let common: u32 =
        a.0.iter()
            .map(|(w, n)| b.0.get(w).map_or(0, |m| *n.min(m)))
            .sum();
    common * 100 / most
}
