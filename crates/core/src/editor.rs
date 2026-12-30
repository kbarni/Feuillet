//! Editor commands: what a keystroke, a click or a paste does to the document and the selection. The GUI
//! (and later the TUI and tests) drive the editor only through these.

use crate::containers::typed_callout;
use crate::history::{EditKind, History, Transaction};
use crate::id::BlockId;
use crate::inline;
use crate::model::{BlockKind, Document, NewBlock, max_depth_after};
use crate::ops::{Op, OpError};
use crate::selection::{Pos, Selection};
use crate::spans::{self, Mark, Span};
use crate::table::{self, CELL_BREAK};
use crate::table_edit::part_as_text;
use crate::text;
use crate::typography::Typography;

/// What a `/` menu entry does to the block it was typed in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockAction {
    Kind(BlockKind),
    Divider,
    /// Puts a new block there: in place of the typed block when it is an empty paragraph, after it
    /// otherwise. The caret goes to its start.
    Insert(NewBlock),
    /// Puts the block in a new callout of this kind, see [`Editor::wrap_in_callout`].
    Wrap(BlockKind),
    /// Inserts a footnote there, see [`Editor::insert_footnote`].
    Footnote,
    /// Inserts a note to self there, see [`Editor::insert_comment`].
    Comment,
}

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
    pub(crate) doc: Document,
    pub(crate) sel: Selection,
    history: History,
    /// Ops of the edit in progress, recorded as one transaction.
    pending: Vec<Op>,
    /// Marks the next typed text gets, set by Ctrl+B and friends at a caret (cleared when the caret moves).
    typing_marks: Option<Vec<Mark>>,
    pub(crate) typography: Typography,
}

impl Editor {
    pub fn new(doc: Document) -> Self {
        let sel = Selection::caret(Pos::new(doc.first().id, 0));
        Self {
            doc,
            sel,
            history: History::default(),
            pending: Vec::new(),
            typing_marks: None,
            typography: Typography::default(),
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
        self.typing_marks = None;
    }

    pub(crate) fn clamp(&self, pos: Pos) -> Pos {
        match self.doc.get(pos.block) {
            Some(b) => Pos::new(
                pos.block,
                text::snap_grapheme(&b.text, pos.offset.min(b.char_len())),
            ),
            None => Pos::new(self.doc.first().id, 0),
        }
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

    /// The marks shown as active in the toolbar: at a caret, those typing would use; over a selection, those
    /// covering all of the selected text.
    pub fn active_marks(&self) -> Vec<Mark> {
        if self.sel.is_caret() {
            if let Some(m) = &self.typing_marks {
                return m.clone();
            }
            let pos = self.sel.head;
            return self
                .doc
                .get(pos.block)
                .map(|b| spans::marks_for_typing(&b.spans, pos.offset))
                .unwrap_or_default();
        }
        let ranges = self.text_ranges();
        let Some((first, _, _)) = ranges.first() else {
            return Vec::new();
        };
        let candidates: Vec<Mark> = self.doc.blocks()[*first]
            .spans
            .iter()
            .map(|s| s.mark.clone())
            .collect();
        let mut out: Vec<Mark> = candidates
            .into_iter()
            .filter(|m| {
                ranges
                    .iter()
                    .all(|(i, a, b)| spans::covers(&self.doc.blocks()[*i].spans, *a, *b, m))
            })
            .collect();
        out.dedup();
        out
    }

    /// The link around a position: its char range and target.
    pub fn link_at(&self, pos: Pos) -> Option<(usize, usize, String)> {
        let b = self.doc.get(pos.block)?;
        b.spans.iter().find_map(|s| match &s.mark {
            Mark::Link(url) if s.start <= pos.offset && pos.offset <= s.end => {
                Some((s.start, s.end, url.clone()))
            }
            _ => None,
        })
    }

    /// Non-empty selected char ranges in text blocks, as `(block index, from, to)`; in a table, one range
    /// per cell.
    fn text_ranges(&self) -> Vec<(usize, usize, usize)> {
        let mut out: Vec<(usize, usize, usize)> = Vec::new();
        for i in self.selected_block_indices() {
            let b = &self.doc.blocks()[i];
            let Some((from, to, _)) = self.sel.range_in_block(&self.doc, i) else {
                continue;
            };
            if matches!(b.kind, BlockKind::Table(_)) {
                out.extend(
                    cells_between(&b.text, from, to)
                        .into_iter()
                        .map(|(a, z)| (i, a, z)),
                );
            } else if b.kind.is_text() && from < to {
                out.push((i, from, to));
            }
        }
        out
    }

    /// Indices of the blocks the selection touches (the caret's block for a caret).
    pub(crate) fn selected_block_indices(&self) -> Vec<usize> {
        let (s, e) = self.sel.ordered(&self.doc);
        match (self.doc.index_of(s.block), self.doc.index_of(e.block)) {
            (Some(a), Some(b)) => (a..=b).collect(),
            _ => Vec::new(),
        }
    }

    /// The blocks a whole-block command acts on: the selected ones, and the content of the last one when
    /// it is a callout or a footnote definition.
    fn selected_groups(&self) -> Option<std::ops::Range<usize>> {
        let blocks = self.selected_block_indices();
        let (a, b) = (*blocks.first()?, *blocks.last()?);
        let end = (a..=b).map(|i| self.doc.group(i).end).max()?;
        Some(a..end)
    }

    // ---- edits ----------------------------------------------------------------------------------------

    /// A fresh id for a block about to be inserted.
    pub(crate) fn new_block_id(&mut self) -> BlockId {
        self.doc.new_id()
    }

    pub(crate) fn break_burst(&mut self) {
        self.history.break_burst();
    }

    pub(crate) fn run(&mut self, op: Op) -> Result<(), OpError> {
        op.apply(&mut self.doc)?;
        self.pending.push(op);
        Ok(())
    }

    /// Runs `f` as one transaction; `f` returns the selection after the edit. If any op fails, everything
    /// `f` applied is rolled back.
    pub(crate) fn edit(
        &mut self,
        kind: EditKind,
        now: f64,
        f: impl FnOnce(&mut Self) -> Result<Selection, OpError>,
    ) -> bool {
        let before = self.sel;
        self.pending.clear();
        let done = f(self).and_then(|sel| {
            self.clamp_depths()
                .and_then(|()| self.clamp_indents())
                .map(|()| sel)
        });
        match done {
            Ok(sel) => {
                let ops = std::mem::take(&mut self.pending);
                let changed = !ops.is_empty();
                self.sel = sel;
                self.history.record(
                    Transaction {
                        ops,
                        before,
                        after: self.sel,
                    },
                    kind,
                    now,
                );
                changed
            }
            Err(_) => {
                for op in std::mem::take(&mut self.pending).iter().rev() {
                    // Inverses of ops that just applied cannot fail.
                    let _ = op.inverse().apply(&mut self.doc);
                }
                self.sel = before;
                false
            }
        }
    }

    /// Lowers the depth of blocks that are no longer inside a callout or footnote definition (its first
    /// block was removed, moved or turned into something else).
    fn clamp_depths(&mut self) -> Result<(), OpError> {
        let mut max = 0;
        for i in 0..self.doc.len() {
            let b = &self.doc.blocks()[i];
            if b.depth > max {
                let id = b.id;
                self.set_depth_op(id, max)?;
            }
            max = max_depth_after(&self.doc.blocks()[i]);
        }
        Ok(())
    }

    /// Lowers the nesting of list items deeper than the item above allows (it was moved out, or is no longer
    /// an item): the file can't hold it, so it would be lost at the next opening.
    fn clamp_indents(&mut self) -> Result<(), OpError> {
        for i in 0..self.doc.len() {
            if self.doc.blocks()[i].indent > 0 {
                self.clamp_indent(i)?;
            }
        }
        Ok(())
    }

    pub(crate) fn set_depth_op(&mut self, block: BlockId, to: u8) -> Result<(), OpError> {
        let from = self.block(block)?.depth;
        if from != to {
            self.run(Op::SetDepth { block, from, to })?;
        }
        Ok(())
    }

    pub(crate) fn block(&self, id: BlockId) -> Result<&crate::model::Block, OpError> {
        self.doc.get(id).ok_or(OpError::NoSuchBlock(id))
    }

    pub(crate) fn delete_text(
        &mut self,
        block: BlockId,
        from: usize,
        to: usize,
    ) -> Result<(), OpError> {
        if from >= to {
            return Ok(());
        }
        let b = self.block(block)?;
        let text = b.text[text::byte_of(&b.text, from)..text::byte_of(&b.text, to)].to_owned();
        let spans = spans::extract(&b.spans, from, to);
        self.run(Op::DeleteText {
            block,
            at: from,
            text,
            spans,
        })
    }

    pub(crate) fn insert_plain(
        &mut self,
        block: BlockId,
        at: usize,
        text: &str,
        marks: &[Mark],
    ) -> Result<usize, OpError> {
        let len = text::char_len(text);
        if len == 0 {
            return Ok(0);
        }
        let spans = marks
            .iter()
            .map(|m| Span::new(0, len, m.clone()))
            .collect::<Vec<_>>();
        let mut spans = spans;
        spans::normalize(&mut spans);
        self.run(Op::InsertText {
            block,
            at,
            text: text.to_owned(),
            spans,
        })?;
        Ok(len)
    }

    pub(crate) fn set_kind_op(&mut self, block: BlockId, to: BlockKind) -> Result<(), OpError> {
        let from = self.block(block)?.kind.clone();
        if to.is_source() {
            self.set_spans_op(block, Vec::new())?;
        }
        if from != to {
            self.run(Op::SetKind { block, from, to })?;
        }
        Ok(())
    }

    pub(crate) fn set_indent_op(&mut self, block: BlockId, to: u8) -> Result<(), OpError> {
        let from = self.block(block)?.indent;
        if from != to {
            self.run(Op::SetIndent { block, from, to })?;
        }
        Ok(())
    }

    pub(crate) fn set_spans_op(&mut self, block: BlockId, to: Vec<Span>) -> Result<(), OpError> {
        let from = self.block(block)?.spans.clone();
        if from != to {
            self.run(Op::SetSpans { block, from, to })?;
        }
        Ok(())
    }

    /// Merges the block after `block` into it. A divider takes the kind and indent of what is merged into
    /// it, so deleting across a divider removes the divider rather than giving it text.
    fn merge_next(&mut self, block: BlockId) -> Result<(), OpError> {
        let idx = self
            .doc
            .index_of(block)
            .ok_or(OpError::NoSuchBlock(block))?;
        let first = &self.doc.blocks()[idx];
        let (at, was_divider) = (first.char_len(), first.kind == BlockKind::Divider);
        let next = self.doc.blocks().get(idx + 1).ok_or(OpError::Mismatch)?;
        let (next_id, next_kind, next_indent) = (next.id, next.kind.clone(), next.indent);
        let next_depth = next.depth;
        self.run(Op::Merge {
            block,
            at,
            next: next_id,
            next_kind: next_kind.clone(),
            next_indent,
            next_depth,
        })?;
        if was_divider {
            self.set_kind_op(block, next_kind)?;
            self.set_indent_op(block, next_indent)?;
        }
        Ok(())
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
            self.clear_text(start.block, start.offset, end.offset)?;
            return Ok(start);
        }
        let isolated = |i: usize| self.doc.blocks()[i].kind.is_isolated();
        if isolated(si) || isolated(ei) {
            return self.delete_across_isolated(start, end, si, ei);
        }
        self.remove_ops(si + 1..ei)?;
        let len = self.block(start.block)?.char_len();
        self.delete_text(start.block, start.offset, len)?;
        self.delete_text(end.block, 0, end.offset)?;
        self.merge_next(start.block)?;
        Ok(start)
    }

    /// Deletes text, keeping a table's cell separators.
    fn clear_text(&mut self, block: BlockId, from: usize, to: usize) -> Result<(), OpError> {
        let b = self.block(block)?;
        if !matches!(b.kind, BlockKind::Table(_)) {
            return self.delete_text(block, from, to);
        }
        for (a, z) in cells_between(&b.text, from, to).into_iter().rev() {
            self.delete_text(block, a, z)?;
        }
        Ok(())
    }

    /// [`Editor::delete_range`] when the first or last block keeps its text to itself (a table, code…): the
    /// two are not joined. One selected from its start (the first) or up to its end (the last) goes away
    /// whole.
    fn delete_across_isolated(
        &mut self,
        start: Pos,
        end: Pos,
        si: usize,
        ei: usize,
    ) -> Result<Pos, OpError> {
        self.remove_ops(si + 1..ei)?;
        let e = &self.doc.blocks()[si + 1];
        let end_gone = e.kind.is_isolated() && end.offset > 0 && end.offset == e.char_len();
        if end_gone {
            self.remove_op(si + 1)?;
        } else {
            self.clear_text(end.block, 0, end.offset)?;
        }
        let s = self.block(start.block)?;
        let len = s.char_len();
        if !s.kind.is_isolated() || start.offset > 0 {
            self.clear_text(start.block, start.offset, len)?;
            return Ok(start);
        }
        if end_gone {
            self.delete_text(start.block, 0, len)?;
            self.set_kind_op(start.block, BlockKind::Paragraph)?;
            return Ok(start);
        }
        self.remove_op(si)?;
        Ok(Pos::new(end.block, 0))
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
        let b = self.block(pos.block)?;
        let new_kind = b.kind.continuation();
        let new_indent = if new_kind.nests() { b.indent } else { 0 };
        // Enter in a callout's title starts its content.
        let new_depth = max_depth_after(b);
        let new_block = self.doc.new_id();
        self.run(Op::Split {
            block: pos.block,
            at: pos.offset,
            new_block,
            new_kind,
            new_indent,
            new_depth,
        })?;
        Ok(Pos::new(new_block, 0))
    }

    /// Inserts `text` over the selection: newlines split blocks (or are kept, in raw blocks), and the text
    /// gets the marks typing would give it. Returns the caret.
    fn insert_inner(&mut self, text: &str) -> Result<Pos, OpError> {
        let mut caret = self.delete_selection_inner()?;
        if self.block(caret.block)?.kind == BlockKind::Divider {
            caret = self.split_at(Pos::new(caret.block, 0))?;
        }
        if let Some(end) = self.paste_tabs(caret, text)? {
            return Ok(end);
        }
        let kind = &self.block(caret.block)?.kind;
        if kind.is_source() {
            caret.offset += self.insert_plain(caret.block, caret.offset, text, &[])?;
            return Ok(caret);
        }
        // A cell or a caption is one line of text.
        let one_line = kind.is_isolated().then(|| text.replace(['\n', '\t'], " "));
        let text = one_line.as_deref().unwrap_or(text);
        let marks = match self.typing_marks.clone() {
            Some(m) => m,
            None => spans::marks_for_typing(&self.block(caret.block)?.spans, caret.offset),
        };
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                caret = self.split_at(caret)?;
            }
            caret.offset += self.insert_plain(caret.block, caret.offset, line, &marks)?;
        }
        Ok(caret)
    }

    /// Pastes or inserts `text` over the selection. Newlines split blocks.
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
        let marks = self.typing_marks.clone();
        self.edit(kind, now, |ed| ed.insert_inner(&text).map(Selection::caret));
        // Marks chosen at a caret keep applying while typing continues.
        self.typing_marks = marks;
    }

    /// Types `text` from the keyboard: like [`Editor::insert_text`], then applies the Markdown shortcuts
    /// (`# `, `- `, `**bold**`…) and the typography rules as their own undo step, so Ctrl+Z gives back the
    /// literal text.
    pub fn type_text(&mut self, text: &str, now: f64) {
        self.insert_text(text, now);
        if self.sel.is_caret() && text::char_len(text) == 1 {
            self.apply_input_rules(now);
            self.typeset_typed(now);
        }
    }

    /// Shift+Enter: a line break inside the block.
    pub fn line_break(&mut self, now: f64) {
        if self.leave_comment() {
            return;
        }
        self.edit(EditKind::Other, now, |ed| {
            let mut caret = ed.delete_selection_inner()?;
            let kind = &ed.block(caret.block)?.kind;
            if matches!(
                kind,
                BlockKind::Divider
                    | BlockKind::Heading(_)
                    | BlockKind::Callout { .. }
                    | BlockKind::Image { .. }
            ) {
                return Ok(Selection::caret(caret));
            }
            if kind.is_source() {
                caret.offset += ed.insert_plain(caret.block, caret.offset, "\n", &[])?;
                return Ok(Selection::caret(caret));
            }
            let br = if matches!(kind, BlockKind::Table(_)) {
                CELL_BREAK.to_string()
            } else {
                "\n".to_owned()
            };
            let marks = spans::marks_for_typing(&ed.block(caret.block)?.spans, caret.offset);
            caret.offset += ed.insert_plain(caret.block, caret.offset, &br, &marks)?;
            Ok(Selection::caret(caret))
        });
    }

    /// Enter. Splits the block at the caret; in a raw block, inserts a newline. In an empty list item or
    /// quote it leaves the list (outdenting a nested item first). At the start of a heading, it pushes the
    /// heading down and leaves an empty paragraph above.
    pub fn newline(&mut self, now: f64) {
        if self.leave_comment() || self.fence_enter(now) || self.math_fence(now) {
            return;
        }
        self.typeset_line_end(now);
        if !self.sel.is_caret()
            || self
                .doc
                .get(self.sel.head.block)
                .is_some_and(|b| !b.kind.is_source())
        {
            self.edit(EditKind::Other, now, |ed| {
                let caret = ed.delete_selection_inner()?;
                let b = ed.block(caret.block)?;
                let (kind, indent, empty) = (b.kind.clone(), b.indent, b.text.is_empty());
                if kind.is_source() {
                    let nl = ed.source_newline(caret);
                    let n = ed.insert_plain(caret.block, caret.offset, &nl, &[])?;
                    return Ok(Selection::caret(Pos::new(caret.block, caret.offset + n)));
                }
                if caret.offset == 0 && !empty && matches!(kind, BlockKind::Callout { .. }) {
                    // An empty line above the callout, as for a heading.
                    let depth = b.depth;
                    let at = ed
                        .doc
                        .index_of(caret.block)
                        .ok_or(OpError::NoSuchBlock(caret.block))?;
                    let id = ed.doc.new_id();
                    ed.run(Op::InsertBlock {
                        at,
                        id,
                        block: NewBlock::new(BlockKind::Paragraph, "").depth(depth),
                    })?;
                    return Ok(Selection::caret(caret));
                }
                if let BlockKind::Table(_) = kind {
                    return ed.table_newline(caret);
                }
                if let BlockKind::Image { .. } = kind {
                    // A caption stays whole: Enter goes on below the picture.
                    let end = b.char_len();
                    return ed
                        .split_at(Pos::new(caret.block, end))
                        .map(Selection::caret);
                }
                // An empty paragraph at the end of a callout or footnote leaves it.
                if empty && kind == BlockKind::Paragraph && b.depth > 0 {
                    let depth = b.depth;
                    let last = ed
                        .doc
                        .index_of(caret.block)
                        .and_then(|i| ed.doc.blocks().get(i + 1))
                        .is_none_or(|n| n.depth < depth);
                    if last {
                        ed.set_depth_op(caret.block, depth - 1)?;
                        return Ok(Selection::caret(caret));
                    }
                }
                if empty && matches!(kind, BlockKind::ListItem { .. } | BlockKind::Quote) {
                    if indent > 0 {
                        ed.set_indent_op(caret.block, indent - 1)?;
                    } else {
                        ed.set_kind_op(caret.block, BlockKind::Paragraph)?;
                    }
                    return Ok(Selection::caret(caret));
                }
                if caret.offset == 0 && !empty && matches!(kind, BlockKind::Heading(_)) {
                    let new_depth = b.depth;
                    let new_block = ed.doc.new_id();
                    ed.run(Op::Split {
                        block: caret.block,
                        at: 0,
                        new_block,
                        new_kind: kind,
                        new_indent: 0,
                        new_depth,
                    })?;
                    ed.set_kind_op(caret.block, BlockKind::Paragraph)?;
                    return Ok(Selection::caret(Pos::new(new_block, 0)));
                }
                ed.split_at(caret).map(Selection::caret)
            });
        } else {
            self.insert_text_raw_newline(now);
        }
    }

    fn insert_text_raw_newline(&mut self, now: f64) {
        self.edit(EditKind::Typing, now, |ed| {
            let mut caret = ed.sel.head;
            let nl = ed.source_newline(caret);
            caret.offset += ed.insert_plain(caret.block, caret.offset, &nl, &[])?;
            Ok(Selection::caret(caret))
        });
    }

    /// Backspace (by grapheme, or by word with `word`). At the start of a block that isn't a paragraph, it
    /// turns the block into a paragraph; at the start of a paragraph, it joins it to the previous block,
    /// removes a divider before it, or steps into a raw block before it.
    pub fn delete_backward(&mut self, word: bool, now: f64) {
        self.edit(EditKind::Deleting, now, |ed| {
            if !ed.sel.is_caret() {
                return ed.delete_selection_inner().map(Selection::caret);
            }
            let pos = ed.sel.head;
            if pos.offset > 0 {
                let mut target =
                    ed.motion_target(pos, if word { Motion::WordLeft } else { Motion::Left });
                // In a table, not past the start of the cell.
                target.offset = target.offset.max(ed.cell_bounds(pos).0);
                return ed.delete_range(target, pos).map(Selection::caret);
            }
            let idx = ed
                .doc
                .index_of(pos.block)
                .ok_or(OpError::NoSuchBlock(pos.block))?;
            let kind = ed.doc.blocks()[idx].kind.clone();
            let empty_source =
                kind.is_source() && kind != BlockKind::Raw && ed.doc.blocks()[idx].text.is_empty();
            if (kind.converts() && kind != BlockKind::Paragraph) || empty_source {
                ed.set_kind_op(pos.block, BlockKind::Paragraph)?;
                ed.set_indent_op(pos.block, 0)?;
                return Ok(Selection::caret(pos));
            }
            if matches!(kind, BlockKind::FootnoteDef { .. }) && idx > 0 {
                // A note doesn't join the text before it; an empty one goes away.
                let gone = ed.doc.blocks()[idx].text.is_empty() && ed.doc.group(idx).len() == 1;
                if gone {
                    ed.remove_op(idx)?;
                }
                let prev = &ed.doc.blocks()[idx - 1];
                return Ok(Selection::caret(Pos::new(prev.id, prev.char_len())));
            }
            let Some(prev) = idx.checked_sub(1).map(|i| &ed.doc.blocks()[i]) else {
                return Ok(Selection::caret(pos));
            };
            let prev_end = Pos::new(prev.id, prev.char_len());
            match prev.kind {
                ref k if k.is_isolated() || kind.is_isolated() => Ok(Selection::caret(prev_end)),
                BlockKind::Divider => {
                    let prev_id = prev.id;
                    ed.merge_next(prev_id)?;
                    Ok(Selection::caret(Pos::new(prev_id, 0)))
                }
                _ => ed.delete_range(prev_end, pos).map(Selection::caret),
            }
        });
    }

    /// Delete key (by grapheme, or by word with `word`). At the end of a block, joins the next one to it;
    /// a raw block after it is left alone.
    pub fn delete_forward(&mut self, word: bool, now: f64) {
        self.edit(EditKind::Deleting, now, |ed| {
            if !ed.sel.is_caret() {
                return ed.delete_selection_inner().map(Selection::caret);
            }
            let pos = ed.sel.head;
            let mut target = ed.motion_target(
                pos,
                if word {
                    Motion::WordRight
                } else {
                    Motion::Right
                },
            );
            if target.block == pos.block {
                target.offset = target.offset.min(ed.cell_bounds(pos).1);
            } else if ed.block(target.block)?.kind.is_isolated()
                || matches!(ed.block(target.block)?.kind, BlockKind::FootnoteDef { .. })
                || ed.block(pos.block)?.kind.is_isolated()
            {
                return Ok(Selection::caret(pos));
            }
            ed.delete_range(pos, target).map(Selection::caret)
        });
    }

    /// The text `pos` can edit without crossing a separator: its cell in a table, else its whole block.
    pub fn cell_bounds(&self, pos: Pos) -> (usize, usize) {
        let Some(b) = self.doc.get(pos.block) else {
            return (0, 0);
        };
        if !matches!(b.kind, BlockKind::Table(_)) {
            return (0, b.char_len());
        }
        let (row, col) = table::cell_at(&b.text, pos.offset);
        table::grid(&b.text)
            .get(row)
            .and_then(|r| r.get(col))
            .map_or((0, 0), |c| (c.start, c.end))
    }

    /// Deletes the selection (Cut, after the text was copied).
    pub fn delete_selection(&mut self, now: f64) {
        if !self.sel.is_caret() {
            self.edit(EditKind::Other, now, |ed| {
                ed.delete_selection_inner().map(Selection::caret)
            });
        }
    }

    /// Turns the selected blocks into `kind`. Blocks that can't nest lose their indent; dividers and raw
    /// blocks are left alone.
    pub fn set_kind(&mut self, kind: BlockKind, now: f64) {
        let blocks = self.selected_block_indices();
        self.edit(EditKind::Other, now, |ed| {
            for i in blocks {
                let b = &ed.doc.blocks()[i];
                if !b.kind.converts() {
                    continue;
                }
                let id = b.id;
                ed.set_kind_op(id, kind.clone())?;
                if !kind.nests() {
                    ed.set_indent_op(id, 0)?;
                }
            }
            Ok(ed.sel)
        });
    }

    /// Ctrl+Enter: leaves a source block ([`Editor::leave_source`]); elsewhere checks or unchecks the selected checklist items; other text blocks become unchecked
    /// checklist items.
    pub fn toggle_checked(&mut self, now: f64) {
        if self.sel.is_caret() && self.leave_source(now) {
            return;
        }
        let blocks = self.selected_block_indices();
        self.edit(EditKind::Other, now, |ed| {
            for i in blocks {
                let b = &ed.doc.blocks()[i];
                let to = match &b.kind {
                    BlockKind::ListItem {
                        ordered,
                        checked: Some(c),
                    } => BlockKind::ListItem {
                        ordered: *ordered,
                        checked: Some(!c),
                    },
                    k if k.converts() => BlockKind::ListItem {
                        ordered: false,
                        checked: Some(false),
                    },
                    _ => continue,
                };
                let id = b.id;
                ed.set_kind_op(id, to)?;
            }
            Ok(ed.sel)
        });
    }

    /// Tab (`delta` 1) and Shift+Tab (`delta` -1) on the selected list items. An item can be at most one
    /// level deeper than the list item before it. In code, they indent the lines.
    pub fn indent(&mut self, delta: i8, now: f64) {
        if self.indent_code(delta, now) {
            return;
        }
        let blocks = self.selected_block_indices();
        self.edit(EditKind::Other, now, |ed| {
            for i in blocks {
                let b = &ed.doc.blocks()[i];
                if !b.kind.nests() {
                    continue;
                }
                let max = match i.checked_sub(1).map(|p| &ed.doc.blocks()[p]) {
                    Some(prev) if prev.kind.nests() && prev.depth == b.depth => {
                        prev.indent.saturating_add(1)
                    }
                    _ => 0,
                };
                let to = (i16::from(b.indent) + i16::from(delta)).clamp(0, i16::from(max));
                let id = b.id;
                ed.set_indent_op(id, u8::try_from(to).unwrap_or(0))?;
            }
            Ok(ed.sel)
        });
    }

    /// Ctrl+B and friends. Over a selection, adds the mark if any selected text lacks it, otherwise removes
    /// it. At a caret, switches the mark for the text typed next.
    pub fn toggle_mark(&mut self, mark: Mark, now: f64) {
        if self.sel.is_caret() {
            let mut marks = self.active_marks();
            match marks.iter().position(|m| *m == mark) {
                Some(i) => {
                    marks.remove(i);
                }
                None => marks.push(mark),
            }
            self.typing_marks = Some(marks);
            return;
        }
        let ranges = self.text_ranges();
        let on = !ranges
            .iter()
            .all(|(i, a, b)| spans::covers(&self.doc.blocks()[*i].spans, *a, *b, &mark));
        self.apply_mark(&ranges, &mark, on, now);
    }

    /// Sets (`Some`) or removes (`None`) a link on the selection. At a caret inside a link, `None` removes
    /// that link and `Some` changes its target.
    pub fn set_link(&mut self, url: Option<String>, now: f64) {
        let mut ranges = self.text_ranges();
        if ranges.is_empty() {
            let pos = self.sel.head;
            if let (Some((a, b, _)), Some(i)) = (self.link_at(pos), self.doc.index_of(pos.block)) {
                ranges.push((i, a, b));
            }
        }
        let mark = Mark::Link(url.clone().unwrap_or_default());
        self.apply_mark(&ranges, &mark, url.is_some(), now);
    }

    fn apply_mark(&mut self, ranges: &[(usize, usize, usize)], mark: &Mark, on: bool, now: f64) {
        let ranges = ranges.to_vec();
        self.edit(EditKind::Other, now, |ed| {
            for (i, a, b) in ranges {
                let blk = &ed.doc.blocks()[i];
                let (id, to) = (blk.id, spans::with_mark(&blk.spans, a, b, mark, on));
                ed.set_spans_op(id, to)?;
            }
            Ok(ed.sel)
        });
    }

    /// Inserts a divider after the caret's block (or turns an empty paragraph into one), with an empty
    /// paragraph after it for the caret.
    pub fn insert_divider(&mut self, now: f64) {
        self.edit(EditKind::Other, now, |ed| {
            let caret = ed.delete_selection_inner()?;
            ed.divider_at(caret).map(Selection::caret)
        });
    }

    fn divider_at(&mut self, caret: Pos) -> Result<Pos, OpError> {
        let b = self.block(caret.block)?;
        let (empty_paragraph, len) = (
            b.kind == BlockKind::Paragraph && b.text.is_empty(),
            b.char_len(),
        );
        let new_depth = max_depth_after(b);
        let divider = if empty_paragraph {
            self.set_kind_op(caret.block, BlockKind::Divider)?;
            self.set_indent_op(caret.block, 0)?;
            caret.block
        } else {
            let new_block = self.doc.new_id();
            self.run(Op::Split {
                block: caret.block,
                at: len,
                new_block,
                new_kind: BlockKind::Divider,
                new_indent: 0,
                new_depth,
            })?;
            new_block
        };
        let para = self.doc.new_id();
        self.run(Op::Split {
            block: divider,
            at: 0,
            new_block: para,
            new_kind: BlockKind::Paragraph,
            new_indent: 0,
            new_depth,
        })?;
        Ok(Pos::new(para, 0))
    }

    /// Inserts a block at the caret: in place of an empty paragraph, otherwise after the caret's block (a
    /// picture dropped or a table inserted from a menu). See [`BlockAction::Insert`].
    pub fn insert_block(&mut self, block: NewBlock, now: f64) {
        self.edit(EditKind::Other, now, |ed| {
            let caret = ed.delete_selection_inner()?;
            ed.block_at(caret, block).map(Selection::caret)
        });
    }

    fn block_at(&mut self, caret: Pos, block: NewBlock) -> Result<Pos, OpError> {
        let idx = self
            .doc
            .index_of(caret.block)
            .ok_or(OpError::NoSuchBlock(caret.block))?;
        let b = &self.doc.blocks()[idx];
        let replace = b.kind == BlockKind::Paragraph && b.text.is_empty();
        let depth = if replace { b.depth } else { max_depth_after(b) };
        let id = self.doc.new_id();
        let mut block = block.depth(depth);
        spans::normalize(&mut block.spans);
        // Somewhere to go on typing after a block that Enter doesn't leave.
        let needs_after = block.kind.is_isolated() && idx + 1 == self.doc.len();
        self.run(Op::InsertBlock {
            at: idx + 1,
            id,
            block,
        })?;
        if needs_after {
            let after = self.doc.new_id();
            self.run(Op::InsertBlock {
                at: idx + 2,
                id: after,
                block: NewBlock::new(BlockKind::Paragraph, "").depth(depth),
            })?;
        }
        if replace {
            self.remove_op(idx)?;
        }
        Ok(Pos::new(id, 0))
    }

    /// Checks or unchecks one checklist item (a click on its box). The selection doesn't move.
    pub fn toggle_checked_block(&mut self, block: BlockId, now: f64) {
        self.edit(EditKind::Other, now, |ed| {
            if let BlockKind::ListItem {
                ordered,
                checked: Some(c),
            } = ed.block(block)?.kind
            {
                ed.set_kind_op(
                    block,
                    BlockKind::ListItem {
                        ordered,
                        checked: Some(!c),
                    },
                )?;
            }
            Ok(ed.sel)
        });
    }

    /// Removes the typed text `from..to` (a `/` command) and applies `action` to its block, as one undo
    /// step.
    pub fn convert_typed(&mut self, from: Pos, to: Pos, action: BlockAction, now: f64) {
        self.edit(EditKind::Other, now, |ed| {
            if from.block != to.block {
                return Err(OpError::Mismatch);
            }
            ed.delete_text(from.block, from.offset, to.offset)?;
            match action {
                BlockAction::Kind(kind) => {
                    if !ed.block(from.block)?.kind.converts() {
                        return Err(OpError::Mismatch);
                    }
                    if !kind.nests() {
                        ed.set_indent_op(from.block, 0)?;
                    }
                    ed.set_kind_op(from.block, kind)?;
                    Ok(Selection::caret(from))
                }
                BlockAction::Divider => ed.divider_at(from).map(Selection::caret),
                BlockAction::Insert(block) => ed.block_at(from, block).map(Selection::caret),
                BlockAction::Wrap(kind) => ed.wrap_block(from, kind).map(Selection::caret),
                BlockAction::Comment => ed.comment_at(from).map(Selection::caret),
                BlockAction::Footnote => {
                    let at = ed.footnote_at(from)?;
                    let end = inline::tokens(ed.block(at.block)?)
                        .iter()
                        .find(|f| f.start == at.offset)
                        .map_or(at.offset, |f| f.end);
                    Ok(Selection::caret(Pos::new(at.block, end)))
                }
            }
        });
    }

    /// The selection as blocks: the selected part of each block, with its kind, marks and indent.
    pub fn selected_fragment(&self) -> Vec<NewBlock> {
        let mut out: Vec<NewBlock> = Vec::new();
        let blocks = self.selected_block_indices();
        let base = blocks
            .iter()
            .map(|&i| self.doc.blocks()[i].depth)
            .min()
            .unwrap_or(0);
        let single = blocks.len() == 1;
        for i in blocks {
            let b = &self.doc.blocks()[i];
            let Some((from, to, _)) = self.sel.range_in_block(&self.doc, i) else {
                continue;
            };
            // A selection that only reaches the start of a table or some code doesn't take it.
            if !single && b.kind.is_isolated() && from == to && b.char_len() > 0 {
                continue;
            }
            if !single && matches!(b.kind, BlockKind::Table(_)) {
                out.push(with_only(b, from, to).depth(b.depth - base));
                continue;
            }
            // Part of a table or of some code is text; the whole of it is the block.
            let part = single && b.kind.is_isolated() && (from, to) != (0, b.char_len());
            let text = b.text[text::byte_of(&b.text, from)..text::byte_of(&b.text, to)].to_owned();
            if let BlockKind::Table(t) = &b.kind
                && part
                && !t.merged.is_empty()
                && text.contains(table::is_sep)
            {
                let place = |at| {
                    let a = t.place_of(&b.text, at);
                    (a.row, a.col)
                };
                let only = with_only(b, from, to);
                out.push(part_as_text(&only, place(from), place(to)));
                continue;
            }
            out.push(NewBlock {
                kind: if part {
                    BlockKind::Paragraph
                } else {
                    b.kind.clone()
                },
                text,
                spans: spans::extract(&b.spans, from, to),
                indent: b.indent,
                depth: b.depth - base,
            });
        }
        out
    }

    /// Pastes blocks over the selection. The first block's text joins the caret's block and the last
    /// block's text joins the rest of it; blocks in between are inserted whole.
    pub fn insert_fragment(&mut self, blocks: &[NewBlock], now: f64) {
        if blocks.is_empty() {
            return;
        }
        self.edit(EditKind::Other, now, |ed| {
            let mut caret = ed.delete_selection_inner()?;
            if ed.block(caret.block)?.kind == BlockKind::Divider {
                caret = ed.split_at(Pos::new(caret.block, 0))?;
            }
            let insert = |ed: &mut Self, at: Pos, b: &NewBlock| -> Result<usize, OpError> {
                let len = text::char_len(&b.text);
                if len > 0 {
                    let mut spans = b.spans.clone();
                    spans.iter_mut().for_each(|s| s.end = s.end.min(len));
                    spans::normalize(&mut spans);
                    ed.run(Op::InsertText {
                        block: at.block,
                        at: at.offset,
                        text: b.text.clone(),
                        spans,
                    })?;
                }
                Ok(len)
            };
            if let Some(end) = ed.paste_cells(caret, blocks)? {
                return Ok(Selection::caret(end));
            }
            let n = blocks.len();
            let target = ed.block(caret.block)?;
            if target.kind.is_isolated() {
                // Code, a cell or a caption takes the text only.
                let text: Vec<&str> = blocks.iter().map(|b| b.text.as_str()).collect();
                return ed.insert_inner(&text.join("\n")).map(Selection::caret);
            }
            let (base, empty) = (
                target.depth,
                target.char_len() == 0 && target.kind == BlockKind::Paragraph,
            );
            // The first block's text joins the caret's block, unless it is a table, code… of its own.
            let joins = empty || !blocks[0].kind.is_isolated();
            if empty && blocks[0].kind != BlockKind::Paragraph {
                // Pasting into an empty paragraph gives it the first pasted block's kind.
                let first = &blocks[0];
                ed.set_kind_op(caret.block, first.kind.clone())?;
                if first.kind.nests() {
                    ed.set_indent_op(caret.block, first.indent)?;
                }
            }
            if joins {
                caret.offset += insert(ed, caret, &blocks[0])?;
                if n == 1 {
                    return Ok(Selection::caret(caret));
                }
            }
            // Split off the rest of the block; the other blocks go in between, and the last one's text
            // joins the rest, unless it is a block of its own too.
            let last = &blocks[n - 1];
            let last_joins = !last.kind.is_isolated();
            let whole = usize::from(joins)..if last_joins { n - 1 } else { n };
            let tail = ed.split_at(caret)?;
            ed.set_depth_op(tail.block, base)?;
            let mut at = ed
                .doc
                .index_of(tail.block)
                .ok_or(OpError::NoSuchBlock(tail.block))?;
            let mut end = caret;
            let mut new = Vec::with_capacity(whole.len());
            for b in &blocks[whole] {
                let id = ed.doc.new_id();
                let mut block = b.clone().depth(base.saturating_add(b.depth));
                let len = text::char_len(&block.text);
                block.spans.iter_mut().for_each(|s| s.end = s.end.min(len));
                spans::normalize(&mut block.spans);
                if !b.kind.nests() {
                    block.indent = 0;
                }
                new.push((id, block));
                end = Pos::new(id, len);
            }
            let from = at;
            at += new.len();
            ed.insert_ops(from, new)?;
            if !last_joins {
                if ed.block(tail.block)?.char_len() == 0 {
                    ed.remove_op(at)?;
                }
                return Ok(Selection::caret(end));
            }
            let len = insert(ed, tail, last)?;
            if ed.block(tail.block)?.char_len() == len {
                // The pasted block ends the paste whole: keep its kind and place.
                ed.set_kind_op(tail.block, last.kind.clone())?;
                ed.set_depth_op(tail.block, base.saturating_add(last.depth))?;
            }
            Ok(Selection::caret(Pos::new(tail.block, len)))
        });
    }

    /// Replaces found text with `with`, as one undo step. The replacement keeps the marks that covered the
    /// whole match; in text blocks a line break in `with` becomes a space. The caret ends after the first
    /// replacement. Matches that no longer fit the document are skipped.
    pub fn replace(&mut self, matches: &[crate::find::Match], with: &str, now: f64) {
        if matches.is_empty() {
            return;
        }
        let mut sorted = matches.to_vec();
        sorted.sort_by_key(|m| (self.doc.index_of(m.block), m.start));
        sorted.dedup();
        self.edit(EditKind::Other, now, |ed| {
            let mut first = None;
            for m in sorted.iter().rev() {
                let Ok(b) = ed.block(m.block) else { continue };
                if m.start >= m.end || m.end > b.char_len() {
                    continue;
                }
                let text = if b.kind.is_source() {
                    with.to_owned()
                } else {
                    with.replace(['\n', '\r', '\t'], " ")
                };
                let marks: Vec<Mark> = spans::marks_at(&b.spans, m.start)
                    .into_iter()
                    .filter(|mk| spans::covers(&b.spans, m.start, m.end, mk))
                    .collect();
                ed.delete_text(m.block, m.start, m.end)?;
                let len = ed.insert_plain(m.block, m.start, &text, &marks)?;
                first = Some(Pos::new(m.block, m.start + len));
            }
            Ok(first.map_or(ed.sel, Selection::caret))
        });
    }

    // ---- deleting and duplicating blocks (moving is in `containers`) -----------------------------------

    /// Lowers block `i`'s nesting to what the block above allows, with the items next to it and under it.
    pub(crate) fn clamp_indent(&mut self, i: usize) -> Result<(), OpError> {
        let mut i = i;
        while let Some(b) = self.doc.blocks().get(i) {
            let max = match i.checked_sub(1).map(|p| &self.doc.blocks()[p]) {
                Some(prev) if prev.kind.nests() && b.kind.nests() && prev.depth == b.depth => {
                    prev.indent.saturating_add(1)
                }
                _ => 0,
            };
            if b.indent <= max {
                return Ok(());
            }
            let (from, depth) = (b.indent, b.depth);
            while let Some(b) = self.doc.blocks().get(i) {
                if !b.kind.nests() || b.depth != depth || b.indent < from {
                    break;
                }
                let (id, to) = (b.id, b.indent - (from - max));
                self.set_indent_op(id, to)?;
                i += 1;
            }
            // Whatever it was, it is no longer too deep.
            if self.doc.blocks().get(i).is_some_and(|b| !b.kind.nests()) {
                return Ok(());
            }
        }
        Ok(())
    }

    pub(crate) fn insert_ops(
        &mut self,
        at: usize,
        blocks: Vec<(BlockId, NewBlock)>,
    ) -> Result<(), OpError> {
        if blocks.is_empty() {
            return Ok(());
        }
        self.run(Op::InsertBlocks { at, blocks })
    }

    /// Removes the blocks of a range, if any.
    pub(crate) fn remove_ops(&mut self, range: std::ops::Range<usize>) -> Result<(), OpError> {
        if range.is_empty() {
            return Ok(());
        }
        let blocks = self.doc.blocks()[range.clone()].iter();
        let blocks = blocks.map(|b| (b.id, NewBlock::from(b))).collect();
        self.run(Op::RemoveBlocks {
            at: range.start,
            blocks,
        })
    }

    pub(crate) fn remove_op(&mut self, at: usize) -> Result<(), OpError> {
        let b = &self.doc.blocks()[at];
        let op = Op::RemoveBlock {
            at,
            id: b.id,
            block: NewBlock::from(b),
        };
        self.run(op)
    }

    /// Deletes the selected blocks whole (the block menu). The caret goes to the block that took their
    /// place; deleting every block leaves one empty paragraph.
    pub fn delete_blocks(&mut self, now: f64) {
        let Some(range) = self.selected_groups() else {
            return;
        };
        let (a, b) = (range.start, range.end - 1);
        self.edit(EditKind::Other, now, |ed| {
            if b - a + 1 == ed.doc.len() {
                let id = ed.doc.new_id();
                ed.run(Op::InsertBlock {
                    at: ed.doc.len(),
                    id,
                    block: NewBlock::new(BlockKind::Paragraph, ""),
                })?;
            }
            ed.remove_ops(a..b + 1)?;
            let at = a.min(ed.doc.len() - 1);
            ed.clamp_indent(at)?;
            Ok(Selection::caret(Pos::new(ed.doc.blocks()[at].id, 0)))
        });
    }

    /// Inserts a copy of the selected blocks after them, and selects the copy. Names that links and
    /// references use (`{#fig:x}`, `^id`) stay with the original; a footnote gets a number of its own.
    pub fn duplicate_blocks(&mut self, now: f64) {
        let Some(range) = self.selected_groups() else {
            return;
        };
        let (a, b) = (range.start, range.end - 1);
        self.edit(EditKind::Other, now, |ed| {
            let mut labels = crate::footnotes::free_labels(&ed.doc);
            let mut copies = Vec::with_capacity(b + 1 - a);
            for i in a..=b {
                let mut block = without_name(NewBlock::from(&ed.doc.blocks()[i]));
                if let BlockKind::FootnoteDef { label } = &mut block.kind {
                    *label = labels.next().unwrap_or_default();
                }
                copies.push((ed.doc.new_id(), block));
            }
            let ids: Vec<BlockId> = copies.iter().map(|(id, _)| *id).collect();
            ed.insert_ops(b + 1, copies)?;
            let (Some(&first), Some(&last)) = (ids.first(), ids.last()) else {
                return Ok(ed.sel);
            };
            let end = ed.block(last)?.char_len();
            Ok(Selection {
                anchor: Pos::new(first, 0),
                head: Pos::new(last, end),
            })
        });
    }

    /// Sets a document property (adding it when new), as one undo step.
    pub fn set_property(
        &mut self,
        key: &str,
        value: &crate::props::Value,
        now: f64,
    ) -> Result<(), crate::props::PropError> {
        let fm = crate::props::set(self.doc.front_matter.as_deref(), key, value)?;
        self.set_front_matter(fm, now);
        Ok(())
    }

    /// The number of words the document should have.
    pub fn word_goal(&self) -> Option<usize> {
        crate::props::word_goal(self.doc.front_matter.as_deref())
    }

    /// Sets the word goal as typed; empty text takes it away.
    pub fn set_word_goal(&mut self, text: &str, now: f64) -> Result<(), crate::props::PropError> {
        use crate::props::{PropError, Value, WORD_GOAL, parse_goal};
        if text.trim().is_empty() {
            return match self.remove_property(WORD_GOAL, now) {
                Err(PropError::NoSuchKey) => Ok(()),
                r => r,
            };
        }
        let goal = parse_goal(text).ok_or(PropError::NotANumber)?;
        self.set_property(WORD_GOAL, &Value::Text(goal.to_string()), now)
    }

    /// Lays the document's exports out as `name` (a book, a manuscript), or as a report again if they are
    /// already. Returns whether they now have that layout.
    pub fn toggle_layout(&mut self, name: &str, now: f64) -> Result<bool, crate::props::PropError> {
        use crate::props::{LAYOUT, Value, layout};
        if layout(self.doc.front_matter.as_deref()).as_deref() == Some(name) {
            self.remove_property(LAYOUT, now)?;
            return Ok(false);
        }
        self.set_property(LAYOUT, &Value::Text(name.to_owned()), now)?;
        Ok(true)
    }

    /// Puts a table of contents in the document's exports as a book, or takes it out. Returns whether they
    /// now have one.
    pub fn toggle_contents(&mut self, now: f64) -> Result<bool, crate::props::PropError> {
        use crate::props::{CONTENTS, Value, says};
        if says(self.doc.front_matter.as_deref(), CONTENTS) == Some(true) {
            self.remove_property(CONTENTS, now)?;
            return Ok(false);
        }
        self.set_property(CONTENTS, &Value::Text("true".to_owned()), now)?;
        Ok(true)
    }

    /// Runs a command that changes how the document's exports look, and says what they are now: the page
    /// doesn't show it. `None` for another command.
    pub fn run_layout(
        &mut self,
        cmd: crate::keymap::Command,
        now: f64,
    ) -> Option<Result<&'static str, crate::props::PropError>> {
        use crate::i18n::tr;
        use crate::keymap::Command;
        use crate::props::{BOOK, MANUSCRIPT, layout};
        let report = || tr("Exports of this document are laid out as a report.");
        Some(match cmd {
            Command::BookLayout => self.toggle_layout(BOOK, now).map(|on| {
                if on {
                    tr("Exports of this document are laid out as a book.")
                } else {
                    report()
                }
            }),
            Command::ManuscriptLayout => self.toggle_layout(MANUSCRIPT, now).map(|on| {
                if on {
                    tr("Exports of this document are laid out as a manuscript.")
                } else {
                    report()
                }
            }),
            Command::BookContents => self.toggle_contents(now).map(|on| {
                let is_book = layout(self.doc.front_matter.as_deref()).as_deref() == Some(BOOK);
                match (on, is_book) {
                    (true, true) => tr("Exports of this document have a table of contents."),
                    (true, false) => tr(
                        "Exports of this document will have a table of contents once they are laid out as a book.",
                    ),
                    (false, _) => tr("Exports of this document have no table of contents."),
                }
            }),
            _ => return None,
        })
    }

    /// Adds an empty property. Refused when the key is taken.
    pub fn add_property(
        &mut self,
        key: &str,
        value: &crate::props::Value,
        now: f64,
    ) -> Result<(), crate::props::PropError> {
        let fm = self.doc.front_matter.as_deref();
        if crate::props::properties(fm).iter().any(|p| p.key == key) {
            return Err(crate::props::PropError::Duplicate);
        }
        self.set_property(key, value, now)
    }

    /// Removes a document property, as one undo step.
    pub fn remove_property(&mut self, key: &str, now: f64) -> Result<(), crate::props::PropError> {
        let fm = crate::props::remove(self.doc.front_matter.as_deref(), key)?;
        self.set_front_matter(fm, now);
        Ok(())
    }

    /// Replaces the YAML between the `---` lines ("Edit as YAML"); empty text removes the front matter.
    pub fn set_properties_yaml(
        &mut self,
        yaml: &str,
        now: f64,
    ) -> Result<(), crate::props::PropError> {
        let fm = crate::props::with_body(self.doc.front_matter.as_deref(), yaml)?;
        self.set_front_matter(fm, now);
        Ok(())
    }

    /// Replaces the whole front matter, delimiters included.
    pub fn set_front_matter(&mut self, front_matter: Option<String>, now: f64) {
        let from = self.doc.front_matter.clone();
        if from == front_matter {
            return;
        }
        self.edit(EditKind::Other, now, |ed| {
            ed.run(Op::SetFrontMatter {
                from,
                to: front_matter,
            })?;
            Ok(ed.sel)
        });
    }

    // ---- Markdown shortcuts ---------------------------------------------------------------------------

    fn apply_input_rules(&mut self, now: f64) {
        let pos = self.sel.head;
        let after_space = self
            .doc
            .get(pos.block)
            .is_some_and(|b| b.text.ends_with(' '));
        if after_space && self.math_fence(now) {
            return;
        }
        let Some(b) = self.doc.get(pos.block) else {
            return;
        };
        if !b.kind.is_text() {
            return;
        }
        let chars: Vec<char> = b.text.chars().collect();
        if pos.offset == 0 || pos.offset > chars.len() {
            return;
        }
        let typed = chars[pos.offset - 1];
        let prefix: String = chars[..pos.offset].iter().collect();
        if let Some(kind) = block_rule(&prefix, &b.kind) {
            let n = pos.offset;
            self.edit(EditKind::Other, now, |ed| {
                ed.delete_text(pos.block, 0, n)?;
                if !kind.nests() {
                    ed.set_indent_op(pos.block, 0)?;
                }
                ed.set_kind_op(pos.block, kind)?;
                Ok(Selection::caret(Pos::new(pos.block, 0)))
            });
            return;
        }
        if typed == '-' && b.kind == BlockKind::Paragraph && b.text == "---" {
            self.edit(EditKind::Other, now, |ed| {
                ed.delete_text(pos.block, 0, 3)?;
                ed.divider_at(Pos::new(pos.block, 0)).map(Selection::caret)
            });
            return;
        }
        // Inline rules look back to the start of the cell in a table.
        let from = self.cell_bounds(pos).0;
        let marks = spans::marks_at(&b.spans, pos.offset - 1);
        let literal = marks.iter().any(|m| matches!(m, Mark::Code | Mark::Raw));
        if let Some(address) = link_address(&chars[from..pos.offset]) {
            // The marks of an address (`_`, `*`, `$`) are its own, until its `)` makes the link.
            if !literal && let Some((open, url)) = typed_link(&chars[from..pos.offset], address) {
                let (open, mid) = (open + from, address + from - 2);
                let mark = Mark::Link(url);
                let active = self.active_marks().into_iter();
                let rest = active.filter(|m| !matches!(m, Mark::Link(_))).collect();
                self.edit(EditKind::Other, now, |ed| {
                    ed.delete_text(pos.block, mid, pos.offset)?;
                    ed.delete_text(pos.block, open, open + 1)?;
                    let end = mid - 1;
                    let spans = &ed.block(pos.block)?.spans;
                    let spans = spans::with_mark(spans, open, end, &mark, true);
                    ed.set_spans_op(pos.block, spans)?;
                    Ok(Selection::caret(Pos::new(pos.block, end)))
                });
                // Text typed after the link is not in it.
                self.typing_marks = Some(rest);
            }
        } else if !literal && let Some(start) = inline::completed(&chars, from, pos.offset) {
            // `$x$`, `[^1]`, `[[Note]]`: from here on an element, kept as its source.
            let spans = spans::with_mark(&b.spans, start, pos.offset, &Mark::Raw, true);
            self.edit(EditKind::Other, now, |ed| {
                ed.set_spans_op(pos.block, spans)?;
                Ok(Selection::caret(pos))
            });
        } else if let Some((open, close, delim_len, mark)) =
            inline_rule(&chars[from..], pos.offset - from)
        {
            let (open, close) = (open + from, close + from);
            let rest = self
                .active_marks()
                .into_iter()
                .filter(|m| *m != mark)
                .collect();
            self.edit(EditKind::Other, now, |ed| {
                ed.delete_text(pos.block, close, close + delim_len)?;
                ed.delete_text(pos.block, open, open + delim_len)?;
                let (start, end) = (open, close - delim_len);
                let spans = spans::with_mark(&ed.block(pos.block)?.spans, start, end, &mark, true);
                ed.set_spans_op(pos.block, spans)?;
                Ok(Selection::caret(Pos::new(pos.block, end)))
            });
            // Text typed after the closing delimiter is not in the mark.
            self.typing_marks = Some(rest);
        }
    }

    pub fn undo(&mut self) {
        if let Ok(Some(sel)) = self.history.undo(&mut self.doc) {
            self.sel = sel;
            self.typing_marks = None;
        }
    }

    pub fn redo(&mut self) {
        if let Ok(Some(sel)) = self.history.redo(&mut self.doc) {
            self.sel = sel;
            self.typing_marks = None;
        }
    }
}

/// `b` without the name links and references find it by.
fn without_name(mut b: NewBlock) -> NewBlock {
    match &mut b.kind {
        BlockKind::Image { attrs, .. } | BlockKind::Math { attrs } => attrs.id = None,
        BlockKind::Table(t) => t.attrs.id = None,
        BlockKind::Heading(_) => {
            if let Some((head, mut attrs)) = crate::Attrs::split_trailing(&b.text)
                && attrs.id.take().is_some()
            {
                b.text = if attrs.is_empty() {
                    head.trim_end().to_owned()
                } else {
                    format!("{} {attrs}", head.trim_end())
                };
            }
        }
        BlockKind::Paragraph | BlockKind::ListItem { .. } => {
            let chars: Vec<char> = b.text.chars().collect();
            let found = crate::inline::tokens_in(&b.kind, &b.text, &b.spans);
            if let Some(f) = found.last()
                && matches!(f.token, crate::inline::Token::BlockId(_))
            {
                b.text = chars[..f.start].iter().collect();
            }
        }
        _ => {}
    }
    let len = text::char_len(&b.text);
    b.spans = spans::extract(&b.spans, 0, len);
    b
}

/// A table with only the text of `from..to` left in its cells, for copying part of it with other blocks.
fn with_only(b: &crate::model::Block, from: usize, to: usize) -> NewBlock {
    let mut out = NewBlock::from(b);
    for (a, z) in cells_between(&b.text, 0, b.char_len()).into_iter().rev() {
        for (a, z) in [(a.max(to), z), (a, z.min(from))] {
            if a < z {
                out.spans = spans::after_delete(&out.spans, a, z);
                let bytes = text::byte_of(&out.text, a)..text::byte_of(&out.text, z);
                out.text.replace_range(bytes, "");
            }
        }
    }
    out
}

/// The parts of a table's text in `from..to`, one per cell, without the separators; empty ones left out.
fn cells_between(text: &str, from: usize, to: usize) -> Vec<(usize, usize)> {
    table::grid(text)
        .into_iter()
        .flatten()
        .map(|c| (c.start.max(from), c.end.min(to)))
        .filter(|(a, z)| a < z)
        .collect()
}

/// The block kind a typed prefix (ending with the space just typed) turns a block into.
fn block_rule(prefix: &str, kind: &BlockKind) -> Option<BlockKind> {
    let bullet = BlockKind::ListItem {
        ordered: false,
        checked: None,
    };
    let task = |checked| BlockKind::ListItem {
        ordered: false,
        checked: Some(checked),
    };
    match kind {
        BlockKind::Paragraph => match prefix {
            "# " => Some(BlockKind::Heading(1)),
            "## " => Some(BlockKind::Heading(2)),
            "### " => Some(BlockKind::Heading(3)),
            "- " | "* " | "+ " => Some(bullet),
            "[] " | "[ ] " => Some(task(false)),
            "[x] " | "[X] " => Some(task(true)),
            "> " => Some(BlockKind::Quote),
            _ if prefix.starts_with("[!") => typed_callout(prefix),
            _ => {
                let digits = prefix
                    .strip_suffix(". ")
                    .or_else(|| prefix.strip_suffix(") "))?;
                (!digits.is_empty()
                    && digits.len() <= 3
                    && digits.chars().all(|c| c.is_ascii_digit()))
                .then_some(BlockKind::ListItem {
                    ordered: true,
                    checked: None,
                })
            }
        },
        // "> [!note] " typed in order: "> " made a quote.
        BlockKind::Quote => typed_callout(prefix),
        // "- [ ] " typed in order: "- " made a bullet, then "[ ] " makes it a task.
        BlockKind::ListItem { checked: None, .. } => match prefix {
            "[] " | "[ ] " => Some(task(false)),
            "[x] " | "[X] " => Some(task(true)),
            _ => None,
        },
        _ => None,
    }
}

/// Where the address of a link starts, when the end of `chars` is in one: after the `](` of `[text](address`,
/// up to the `)` that closes it.
fn link_address(chars: &[char]) -> Option<usize> {
    let start = (2..=chars.len())
        .rev()
        .find(|&i| chars[i - 2..i] == [']', '('])?;
    let mut depth = 1;
    for c in &chars[start..] {
        match c {
            _ if c.is_whitespace() || depth == 0 => return None,
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
    }
    chars[..start - 2].contains(&'[').then_some(start)
}

/// The link completed by the `)` just typed, whose address starts at `address`: where its `[` is, and the
/// address.
fn typed_link(chars: &[char], address: usize) -> Option<(usize, String)> {
    let inside = &chars[address..];
    let count = |c: char| inside.iter().filter(|x| **x == c).count();
    if chars.last() != Some(&')') || count(')') != count('(') + 1 {
        return None;
    }
    let url: String = inside[..inside.len() - 1].iter().collect();
    let bare = url.strip_prefix('<').and_then(|u| u.strip_suffix('>'));
    let url = bare.unwrap_or(&url);
    let mid = address - 2;
    let open = chars[..mid].iter().rposition(|c| *c == '[')?;
    let label = &chars[open + 1..mid];
    // `![…](…)` is a picture, `[[…]]` and `[^…]` are elements of their own, and `t[i](x)` is code.
    let other = open > 0 && {
        let before = chars[open - 1];
        before.is_alphanumeric() || matches!(before, '!' | '[' | '\\')
    };
    let empty = url.is_empty() || label.iter().all(|c| c.is_whitespace());
    (!other && !empty && label[0] != '^' && !label.contains(&']')).then(|| (open, url.to_owned()))
}

/// An inline shortcut completed by the char just typed (at `offset - 1`): `**bold**`, `__bold__`,
/// `*italic*`, `_italic_`, `` `code` ``, `==highlight==`, `~~strike~~`. Returns the opener's start, the
/// closer's start, the delimiter length and the mark.
fn inline_rule(chars: &[char], offset: usize) -> Option<(usize, usize, usize, Mark)> {
    const RULES: &[(&str, Mark)] = &[
        ("**", Mark::Bold),
        ("__", Mark::Bold),
        ("==", Mark::Highlight),
        ("~~", Mark::Strike),
        ("*", Mark::Italic),
        ("_", Mark::Italic),
        ("`", Mark::Code),
    ];
    for (delim, mark) in RULES {
        let d: Vec<char> = delim.chars().collect();
        let n = d.len();
        if offset < 2 * n + 1 || chars[offset - n..offset] != d[..] {
            continue;
        }
        let close = offset - n;
        // A single `*` or `_` closer must not be part of a longer run.
        if n == 1 && close > 0 && chars[close - 1] == d[0] {
            continue;
        }
        let inner_end = close;
        if chars[inner_end - 1].is_whitespace() {
            continue;
        }
        // Find the nearest opener before the closer.
        let mut open = None;
        let mut i = inner_end.checked_sub(1 + n)?;
        loop {
            if chars[i..i + n] == d[..] {
                // The opener must start a word, so `2*3*4` or `snake_case` stay literal.
                let before_ok = i == 0 || (chars[i - 1] != d[0] && !chars[i - 1].is_alphanumeric());
                let after = chars[i + n];
                if before_ok && !after.is_whitespace() && i + n < inner_end {
                    open = Some(i);
                }
                break;
            }
            if i == 0 {
                break;
            }
            i -= 1;
        }
        if let Some(open) = open {
            return Some((open, close, n, mark.clone()));
        }
    }
    None
}
