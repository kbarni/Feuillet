//! Replacing the whole document by another version of it (a reload from disk, a version from the history)
//! as one undo step that edits only what changed: the other blocks keep their ids, so the caret, the folds
//! and the layout of what didn't change stay as they are.

use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::ops::Range;

use crate::diff::{self, Step, WordCounts};
use crate::editor::Editor;
use crate::history::EditKind;
use crate::id::BlockId;
use crate::model::{Block, Document, NewBlock};
use crate::ops::{Op, OpError};
use crate::selection::{Pos, Selection};
use crate::text::char_len;

/// A block compared by its content.
pub(crate) struct Content<'a>(pub &'a Block);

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
        let mut gone = HashSet::new();
        // From the end, so the indices before a step still hold. Removals wait until everything new is
        // in place: a document always has a block.
        for (end, steps) in steps.iter().rev() {
            // The block a caret goes to when its own is removed: the next one in place.
            let mut at = *end;
            // Blocks to insert at `at`, the last first.
            let mut new = Vec::new();
            for step in steps.iter().rev() {
                if !matches!(step, Step::Insert(_)) {
                    new.reverse();
                    self.insert_ops(at, std::mem::take(&mut new))?;
                }
                match *step {
                    Step::Edit(i, j) => {
                        self.change_block(ids[i], &target.blocks()[j], carets)?;
                        at = i;
                    }
                    Step::Insert(j) => {
                        new.push((self.new_block_id(), NewBlock::from(&target.blocks()[j])));
                    }
                    Step::Remove(i) => {
                        gone.insert(ids[i]);
                        at = i;
                    }
                }
            }
            new.reverse();
            self.insert_ops(at, new)?;
        }
        for c in carets.iter_mut().filter(|c| gone.contains(&c.block)) {
            let blocks = self.doc().blocks();
            let Some(at) = self.doc().index_of(c.block) else {
                continue;
            };
            let stays = |b: &&Block| !gone.contains(&b.id);
            let next = blocks[at + 1..].iter().find(stays);
            let to = next.or_else(|| blocks[..at].iter().rev().find(stays));
            if let Some(to) = to {
                *c = Pos::new(to.id, c.offset.min(to.char_len()));
            }
        }
        // Runs of removed blocks, from the end.
        let mut end = self.doc().len();
        while end > 0 {
            let blocks = self.doc().blocks();
            let run = blocks[..end]
                .iter()
                .rev()
                .take_while(|b| gone.contains(&b.id))
                .count();
            self.remove_ops(end - run..end)?;
            end = (end - run).saturating_sub(1);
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
    if (n, m) == (1, 1) || n * m > diff::MAX_PAIRS {
        return in_order(old, new, a, b);
    }
    let words_a: Vec<_> = old[a.clone()]
        .iter()
        .map(|b| WordCounts::of(&b.text))
        .collect();
    let words_b: Vec<_> = new[b.clone()]
        .iter()
        .map(|b| WordCounts::of(&b.text))
        .collect();
    diff::align(a.clone(), b.clone(), |i, j| {
        if can_become(&old[i], &new[j]) {
            words_a[i - a.start].likeness(&words_b[j - b.start])
        } else {
            0
        }
    })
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
