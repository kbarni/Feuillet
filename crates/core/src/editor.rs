//! Editor commands: what a keystroke, a click or a paste does to the document and the selection. The GUI
//! (and later the TUI and tests) drive the editor only through these.

use crate::history::{EditKind, History, Transaction};
use crate::id::BlockId;
use crate::model::{BlockKind, Document};
use crate::ops::{Op, OpError};
use crate::selection::{Pos, Selection};
use crate::text;

/// Caret motions that don't need layout. Up/down and visual line start/end depend on wrapping, so the
/// GUI computes those and calls [`Editor::set_selection`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    WordLeft,
    WordRight,
    BlockStart,
    BlockEnd,
    DocStart,
    DocEnd,
}

#[derive(Debug)]
pub struct Editor {
    doc: Document,
    sel: Selection,
    history: History,
    /// Ops of the edit in progress, recorded as one transaction.
    pending: Vec<Op>,
}

impl Editor {
    pub fn new(doc: Document) -> Self {
        let sel = Selection::caret(Pos::new(doc.first().id, 0));
        Self {
            doc,
            sel,
            history: History::default(),
            pending: Vec::new(),
        }
    }

    pub fn doc(&self) -> &Document {
        &self.doc
    }

    pub fn selection(&self) -> Selection {
        self.sel
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Sets the selection, clamping it into the document. Ends the current typing burst.
    pub fn set_selection(&mut self, sel: Selection) {
        self.sel = Selection {
            anchor: self.clamp(sel.anchor),
            head: self.clamp(sel.head),
        };
        self.history.break_burst();
    }

    fn clamp(&self, pos: Pos) -> Pos {
        match self.doc.get(pos.block) {
            Some(b) => Pos::new(
                pos.block,
                text::snap_grapheme(&b.text, pos.offset.min(b.char_len())),
            ),
            None => Pos::new(self.doc.first().id, 0),
        }
    }

    fn block_text(&self, id: BlockId) -> &str {
        self.doc.get(id).map_or("", |b| b.text.as_str())
    }

    /// Where `motion` takes the caret from `pos`.
    pub fn motion_target(&self, pos: Pos, motion: Motion) -> Pos {
        let Some(idx) = self.doc.index_of(pos.block) else {
            return pos;
        };
        let blocks = self.doc.blocks();
        let t = blocks[idx].text.as_str();
        let len = text::char_len(t);
        let prev_end = || {
            idx.checked_sub(1)
                .map(|i| Pos::new(blocks[i].id, blocks[i].char_len()))
        };
        let next_start = || blocks.get(idx + 1).map(|b| Pos::new(b.id, 0));
        match motion {
            Motion::Left if pos.offset == 0 => prev_end().unwrap_or(pos),
            Motion::Left => Pos::new(pos.block, text::prev_grapheme(t, pos.offset)),
            Motion::Right if pos.offset >= len => next_start().unwrap_or(pos),
            Motion::Right => Pos::new(pos.block, text::next_grapheme(t, pos.offset)),
            Motion::WordLeft if pos.offset == 0 => prev_end().unwrap_or(pos),
            Motion::WordLeft => Pos::new(pos.block, text::prev_word(t, pos.offset)),
            Motion::WordRight if pos.offset >= len => next_start().unwrap_or(pos),
            Motion::WordRight => Pos::new(pos.block, text::next_word(t, pos.offset)),
            Motion::BlockStart => Pos::new(pos.block, 0),
            Motion::BlockEnd => Pos::new(pos.block, len),
            Motion::DocStart => Pos::new(self.doc.first().id, 0),
            Motion::DocEnd => Pos::new(self.doc.last().id, self.doc.last().char_len()),
        }
    }

    /// Moves the caret, or extends the selection when `extend` is set. Without `extend`, Left and Right
    /// first collapse a selection to its start or end.
    pub fn move_caret(&mut self, motion: Motion, extend: bool) {
        let sel = self.sel;
        let new = if extend {
            Selection {
                anchor: sel.anchor,
                head: self.motion_target(sel.head, motion),
            }
        } else if !sel.is_caret() && matches!(motion, Motion::Left | Motion::Right) {
            let (s, e) = sel.ordered(&self.doc);
            Selection::caret(if motion == Motion::Left { s } else { e })
        } else {
            Selection::caret(self.motion_target(sel.head, motion))
        };
        self.set_selection(new);
    }

    pub fn select_all(&mut self) {
        let start = Pos::new(self.doc.first().id, 0);
        let end = Pos::new(self.doc.last().id, self.doc.last().char_len());
        self.set_selection(Selection {
            anchor: start,
            head: end,
        });
    }

    /// The selected text, blocks separated by newlines.
    pub fn selected_text(&self) -> String {
        let mut out = String::new();
        for (i, b) in self.doc.blocks().iter().enumerate() {
            if let Some((from, to, nl)) = self.sel.range_in_block(&self.doc, i) {
                let (fb, tb) = (text::byte_of(&b.text, from), text::byte_of(&b.text, to));
                out.push_str(&b.text[fb..tb]);
                if nl {
                    out.push('\n');
                }
            }
        }
        out
    }

    // ---- edits ----------------------------------------------------------------------------------------

    fn run(&mut self, op: Op) -> Result<(), OpError> {
        op.apply(&mut self.doc)?;
        self.pending.push(op);
        Ok(())
    }

    /// Runs `f` as one transaction. If any op fails, everything `f` applied is rolled back.
    fn edit(
        &mut self,
        kind: EditKind,
        now: f64,
        f: impl FnOnce(&mut Self) -> Result<Pos, OpError>,
    ) {
        let before = self.sel;
        self.pending.clear();
        match f(self) {
            Ok(caret) => {
                let ops = std::mem::take(&mut self.pending);
                self.sel = Selection::caret(caret);
                self.history.record(
                    Transaction {
                        ops,
                        before,
                        after: self.sel,
                    },
                    kind,
                    now,
                );
            }
            Err(_) => {
                for op in std::mem::take(&mut self.pending).iter().rev() {
                    // Inverses of ops that just applied cannot fail.
                    let _ = op.inverse().apply(&mut self.doc);
                }
                self.sel = before;
            }
        }
    }

    /// Deletes `start..end` (document order) and returns where the caret goes.
    fn delete_range(&mut self, start: Pos, end: Pos) -> Result<Pos, OpError> {
        let si = self
            .doc
            .index_of(start.block)
            .ok_or(OpError::NoSuchBlock(start.block))?;
        let ei = self
            .doc
            .index_of(end.block)
            .ok_or(OpError::NoSuchBlock(end.block))?;
        if si == ei {
            let t = self.block_text(start.block);
            let (a, b) = (text::byte_of(t, start.offset), text::byte_of(t, end.offset));
            if a < b {
                let text = t[a..b].to_owned();
                self.run(Op::DeleteText {
                    block: start.block,
                    at: start.offset,
                    text,
                })?;
            }
            return Ok(start);
        }
        let t = self.block_text(start.block);
        let tail = t[text::byte_of(t, start.offset)..].to_owned();
        if !tail.is_empty() {
            self.run(Op::DeleteText {
                block: start.block,
                at: start.offset,
                text: tail,
            })?;
        }
        let ids: Vec<BlockId> = self.doc.blocks()[si + 1..=ei]
            .iter()
            .map(|b| b.id)
            .collect();
        for id in ids {
            let t = self.block_text(id);
            let cut = if id == end.block {
                text::byte_of(t, end.offset)
            } else {
                t.len()
            };
            let head = t[..cut].to_owned();
            if !head.is_empty() {
                self.run(Op::DeleteText {
                    block: id,
                    at: 0,
                    text: head,
                })?;
            }
            let next_kind = self
                .doc
                .get(id)
                .map(|b| b.kind.clone())
                .ok_or(OpError::NoSuchBlock(id))?;
            let at = self.doc.get(start.block).map_or(0, |b| b.char_len());
            self.run(Op::Merge {
                block: start.block,
                at,
                next: id,
                next_kind,
            })?;
        }
        Ok(start)
    }

    /// Deletes the selection if there is one, and returns the caret.
    fn delete_selection_inner(&mut self) -> Result<Pos, OpError> {
        let (s, e) = self.sel.ordered(&self.doc);
        if s == e {
            Ok(s)
        } else {
            self.delete_range(s, e)
        }
    }

    fn split_at(&mut self, pos: Pos) -> Result<Pos, OpError> {
        let kind = self
            .doc
            .get(pos.block)
            .map(|b| b.kind.continuation())
            .ok_or(OpError::NoSuchBlock(pos.block))?;
        let new_block = self.doc.new_id();
        self.run(Op::Split {
            block: pos.block,
            at: pos.offset,
            new_block,
            new_kind: kind,
        })?;
        Ok(Pos::new(new_block, 0))
    }

    /// Types or pastes `text` over the selection. Newlines split blocks.
    pub fn insert_text(&mut self, text: &str, now: f64) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        if text.is_empty() {
            return;
        }
        let kind = if text.contains('\n') || !self.sel.is_caret() {
            EditKind::Other
        } else {
            EditKind::Typing
        };
        self.edit(kind, now, |ed| {
            let mut caret = ed.delete_selection_inner()?;
            for (i, line) in text.split('\n').enumerate() {
                if i > 0 {
                    caret = ed.split_at(caret)?;
                }
                if !line.is_empty() {
                    ed.run(Op::InsertText {
                        block: caret.block,
                        at: caret.offset,
                        text: line.to_owned(),
                    })?;
                    caret.offset += text::char_len(line);
                }
            }
            Ok(caret)
        });
    }

    /// Enter: splits the block at the caret. In an empty list item or quote, turns it into a paragraph
    /// instead, which is how you leave a list.
    pub fn newline(&mut self, now: f64) {
        self.edit(EditKind::Other, now, |ed| {
            let caret = ed.delete_selection_inner()?;
            if let Some(b) = ed.doc.get(caret.block)
                && b.text.is_empty()
                && matches!(b.kind, BlockKind::ListItem { .. } | BlockKind::Quote)
            {
                let from = b.kind.clone();
                ed.run(Op::SetKind {
                    block: caret.block,
                    from,
                    to: BlockKind::Paragraph,
                })?;
                return Ok(caret);
            }
            ed.split_at(caret)
        });
    }

    /// Backspace (by grapheme, or by word with `word`). At the start of a block that isn't a paragraph, it
    /// turns the block into a paragraph; at the start of a paragraph, it joins it to the previous block.
    pub fn delete_backward(&mut self, word: bool, now: f64) {
        self.edit(EditKind::Deleting, now, |ed| {
            if !ed.sel.is_caret() {
                return ed.delete_selection_inner();
            }
            let pos = ed.sel.head;
            if pos.offset == 0 {
                let idx = ed
                    .doc
                    .index_of(pos.block)
                    .ok_or(OpError::NoSuchBlock(pos.block))?;
                let kind = ed.doc.blocks()[idx].kind.clone();
                if kind != BlockKind::Paragraph {
                    ed.run(Op::SetKind {
                        block: pos.block,
                        from: kind,
                        to: BlockKind::Paragraph,
                    })?;
                    return Ok(pos);
                }
                let Some(prev) = idx.checked_sub(1).map(|i| &ed.doc.blocks()[i]) else {
                    return Ok(pos);
                };
                let target = Pos::new(prev.id, prev.char_len());
                return ed.delete_range(target, pos);
            }
            let target = ed.motion_target(pos, if word { Motion::WordLeft } else { Motion::Left });
            ed.delete_range(target, pos)
        });
    }

    /// Delete key (by grapheme, or by word with `word`). At the end of a block, joins the next one to it.
    pub fn delete_forward(&mut self, word: bool, now: f64) {
        self.edit(EditKind::Deleting, now, |ed| {
            if !ed.sel.is_caret() {
                return ed.delete_selection_inner();
            }
            let pos = ed.sel.head;
            let target = ed.motion_target(
                pos,
                if word {
                    Motion::WordRight
                } else {
                    Motion::Right
                },
            );
            ed.delete_range(pos, target)
        });
    }

    /// Deletes the selection (Cut, after the text was copied).
    pub fn delete_selection(&mut self, now: f64) {
        if !self.sel.is_caret() {
            self.edit(EditKind::Other, now, Self::delete_selection_inner);
        }
    }

    pub fn set_kind(&mut self, kind: BlockKind, now: f64) {
        let block = self.sel.head.block;
        let before = self.sel;
        self.edit(EditKind::Other, now, |ed| {
            let from = ed
                .doc
                .get(block)
                .map(|b| b.kind.clone())
                .ok_or(OpError::NoSuchBlock(block))?;
            if from != kind {
                ed.run(Op::SetKind {
                    block,
                    from,
                    to: kind,
                })?;
            }
            Ok(ed.sel.head)
        });
        // Changing a block's kind doesn't move text, so a range selection stays as it was.
        self.sel = before;
    }

    pub fn undo(&mut self) {
        if let Ok(Some(sel)) = self.history.undo(&mut self.doc) {
            self.sel = sel;
        }
    }

    pub fn redo(&mut self) {
        if let Ok(Some(sel)) = self.history.redo(&mut self.doc) {
            self.sel = sel;
        }
    }
}
