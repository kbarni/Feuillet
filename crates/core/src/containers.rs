//! Callouts and toggles: their families, wrapping blocks in one and taking them out, and how blocks and
//! sections move around them. A block moves with its content, and a step (`Alt+↑/↓`) makes one visible
//! change: past a neighbour, into a callout through its nearer edge, or out of the callout it is in.

use std::ops::Range;

use crate::editor::Editor;
use crate::history::EditKind;
use crate::id::BlockId;
use crate::model::{Block, BlockKind, Document, NewBlock, max_depth_after};
use crate::ops::{Op, OpError};
use crate::selection::{Pos, Selection};

/// The looks a callout can have. Every kind written in a file belongs to one; unknown kinds look like notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    Note,
    Info,
    Tip,
    Warning,
    Danger,
    Success,
    Question,
    Quote,
    Example,
    Abstract,
}

impl Family {
    pub const ALL: [Family; 10] = [
        Family::Note,
        Family::Info,
        Family::Tip,
        Family::Warning,
        Family::Danger,
        Family::Success,
        Family::Question,
        Family::Quote,
        Family::Example,
        Family::Abstract,
    ];

    /// The family of a kind as written in a file, with Obsidian's aliases.
    pub fn of(kind: &str) -> Family {
        match kind.to_lowercase().as_str() {
            "info" | "todo" => Family::Info,
            "tip" | "hint" | "important" => Family::Tip,
            "warning" | "caution" | "attention" => Family::Warning,
            "danger" | "error" | "bug" | "failure" | "fail" | "missing" => Family::Danger,
            "success" | "check" | "done" => Family::Success,
            "question" | "help" | "faq" => Family::Question,
            "quote" | "cite" => Family::Quote,
            "example" => Family::Example,
            "abstract" | "summary" | "tldr" => Family::Abstract,
            _ => Family::Note,
        }
    }

    /// The kind written in the file.
    pub fn key(self) -> &'static str {
        match self {
            Family::Note => "note",
            Family::Info => "info",
            Family::Tip => "tip",
            Family::Warning => "warning",
            Family::Danger => "danger",
            Family::Success => "success",
            Family::Question => "question",
            Family::Quote => "quote",
            Family::Example => "example",
            Family::Abstract => "abstract",
        }
    }
}

/// A callout of this kind; a toggle starts open.
pub fn callout(kind: &str, toggle: bool) -> BlockKind {
    BlockKind::Callout {
        kind: kind.to_owned(),
        folded: toggle.then_some(false),
    }
}

/// The callout started by typing `[!kind] `, `[!kind]- ` or `[!kind]+ ` at the start of a block.
pub(crate) fn typed_callout(prefix: &str) -> Option<BlockKind> {
    let (kind, rest) = prefix.strip_prefix("[!")?.split_once(']')?;
    let ok = |c: char| c.is_alphanumeric() || "-_".contains(c);
    if kind.is_empty() || !kind.chars().all(ok) {
        return None;
    }
    let folded = match rest {
        " " => None,
        "- " => Some(true),
        "+ " => Some(false),
        _ => return None,
    };
    Some(BlockKind::Callout {
        kind: kind.to_owned(),
        folded,
    })
}

/// Where the notes at the end of the document start: the first block of the last run of footnote
/// definitions, or the number of blocks when the document doesn't end with one.
pub fn notes_start(doc: &Document) -> usize {
    let blocks = doc.blocks();
    let mut start = blocks.len();
    for (i, b) in blocks.iter().enumerate().rev() {
        if b.depth > 0 {
            continue;
        }
        if !matches!(b.kind, BlockKind::FootnoteDef { .. }) {
            break;
        }
        start = i;
    }
    start
}

/// The heading whose section holds a block: the last one before it in its callout, or in the ones around it.
/// The notes at the end of the document are in no section.
pub fn section_of(doc: &Document, block: BlockId) -> Option<BlockId> {
    let at = doc.index_of(block)?;
    let blocks = &doc.blocks()[..=at];
    let notes = notes_start(doc);
    let mut depth = blocks[at].depth;
    let (i, h) = blocks.iter().enumerate().rev().find(|(_, b)| {
        let beside = b.depth <= depth;
        depth = depth.min(b.depth);
        beside && matches!(b.kind, BlockKind::Heading(_))
    })?;
    (at < notes || i >= notes).then_some(h.id)
}

fn is_note(b: &Block) -> bool {
    matches!(b.kind, BlockKind::FootnoteDef { .. })
}

impl Editor {
    /// The callout a block is, or the nearest one it is in.
    pub fn callout_of(&self, block: BlockId) -> Option<BlockId> {
        let doc = self.doc();
        let mut at = doc.index_of(block);
        while let Some(i) = at {
            if matches!(doc.blocks()[i].kind, BlockKind::Callout { .. }) {
                return Some(doc.blocks()[i].id);
            }
            at = doc.container_of(i);
        }
        None
    }

    /// The smallest run of whole blocks (each with its content, all in the same callout) that holds blocks
    /// `a..=b`.
    fn sibling_run(&self, a: usize, b: usize) -> Range<usize> {
        let blocks = self.doc().blocks();
        let depth = blocks[a..=b].iter().map(|b| b.depth).min().unwrap_or(0);
        let start = blocks[..=a]
            .iter()
            .rposition(|b| b.depth <= depth)
            .unwrap_or(a);
        let inside = blocks[b + 1..].iter().take_while(|b| b.depth > depth);
        start..b + 1 + inside.count()
    }

    fn selected_run(&self) -> Option<Range<usize>> {
        let blocks = self.selected_block_indices();
        Some(self.sibling_run(*blocks.first()?, *blocks.last()?))
    }

    // ---- callouts -------------------------------------------------------------------------------------

    /// Puts the selected blocks in a new callout with an empty title. The caret goes to the title when
    /// there was a selection or the callout is a toggle, otherwise it stays in the text.
    pub fn wrap_in_callout(&mut self, kind: BlockKind, now: f64) {
        let Some(run) = self.selected_run() else {
            return;
        };
        let sel = self.selection();
        self.edit(EditKind::Other, now, |ed| {
            let title = ed.wrap_run(run, kind.clone())?;
            let toggle = matches!(
                kind,
                BlockKind::Callout {
                    folded: Some(_),
                    ..
                }
            );
            Ok(if toggle || !sel.is_caret() {
                Selection::caret(title)
            } else {
                sel
            })
        });
    }

    /// [`Editor::wrap_in_callout`] for one block (a `/` menu entry). Returns the caret.
    pub(crate) fn wrap_block(&mut self, caret: Pos, kind: BlockKind) -> Result<Pos, OpError> {
        let i = self
            .doc()
            .index_of(caret.block)
            .ok_or(OpError::NoSuchBlock(caret.block))?;
        let toggle = matches!(
            kind,
            BlockKind::Callout {
                folded: Some(_),
                ..
            }
        );
        let title = self.wrap_run(self.doc().group(i), kind)?;
        Ok(if toggle { title } else { caret })
    }

    fn wrap_run(&mut self, run: Range<usize>, kind: BlockKind) -> Result<Pos, OpError> {
        if self.doc().blocks()[run.clone()].iter().any(is_note) {
            // Notes stay at the document's own level.
            return Err(OpError::Mismatch);
        }
        let depth = self.doc().blocks()[run.start].depth;
        let title = self.new_block_id();
        self.run(Op::InsertBlock {
            at: run.start,
            id: title,
            block: NewBlock::new(kind, "").depth(depth),
        })?;
        for i in run.start + 1..=run.end {
            self.shift_depth(i, 1)?;
        }
        self.clamp_indent(run.start + 1)?;
        self.clamp_indent(run.end + 1)?;
        Ok(Pos::new(title, 0))
    }

    /// Takes the content of the caret's callout out of it. Its title becomes a paragraph, or goes away when
    /// it is empty.
    pub fn unwrap_callout(&mut self, now: f64) {
        let Some(title) = self.callout_of(self.selection().head.block) else {
            return;
        };
        self.edit(EditKind::Other, now, |ed| {
            let i = ed
                .doc()
                .index_of(title)
                .ok_or(OpError::NoSuchBlock(title))?;
            let group = ed.doc().group(i);
            for k in group.start + 1..group.end {
                ed.shift_depth(k, -1)?;
            }
            let mut sel = ed.selection();
            if ed.block(title)?.text.is_empty() && group.len() > 1 {
                let next = Pos::new(ed.doc().blocks()[i + 1].id, 0);
                for p in [&mut sel.anchor, &mut sel.head] {
                    if p.block == title {
                        *p = next;
                    }
                }
                ed.remove_op(i)?;
            } else {
                ed.set_kind_op(title, BlockKind::Paragraph)?;
            }
            Ok(sel)
        });
    }

    /// Changes a callout's kind (`note`, `warning`…), keeping it a toggle if it is one.
    pub fn set_callout_kind(&mut self, block: BlockId, kind: &str, now: f64) {
        self.change_callout(block, now, |_, folded| (kind.to_owned(), folded));
    }

    /// Makes a callout a toggle, or a plain callout again.
    pub fn set_collapsible(&mut self, block: BlockId, on: bool, now: f64) {
        self.change_callout(block, now, |kind, folded| {
            (kind, if on { folded.or(Some(false)) } else { None })
        });
    }

    fn change_callout(
        &mut self,
        block: BlockId,
        now: f64,
        f: impl FnOnce(String, Option<bool>) -> (String, Option<bool>),
    ) {
        self.edit(EditKind::Other, now, |ed| {
            if let BlockKind::Callout { kind, folded } = ed.block(block)?.kind.clone() {
                let (kind, folded) = f(kind, folded);
                ed.set_kind_op(block, BlockKind::Callout { kind, folded })?;
            }
            Ok(ed.selection())
        });
    }

    fn shift_depth(&mut self, i: usize, by: i8) -> Result<(), OpError> {
        let b = &self.doc().blocks()[i];
        let to = b.depth.checked_add_signed(by).ok_or(OpError::OutOfRange)?;
        self.set_depth_op(b.id, to)
    }

    // ---- moving ---------------------------------------------------------------------------------------

    /// Moves the blocks `run` (from [`Editor::sibling_run`]) to `gap`: before the block now at that index,
    /// or to the end. They get `depth`, kept to what the place allows: the block after them must not become
    /// theirs, and they can only be in a callout that is open there. Then fixes list nesting around them (an
    /// item can be at most one level deeper than the item above it).
    fn place(&mut self, run: Range<usize>, gap: usize, depth: u8) -> Result<(), OpError> {
        if run.is_empty() || (run.start + 1..run.end).contains(&gap) {
            return Ok(());
        }
        let blocks = self.doc().blocks();
        let stays = gap == run.start || gap == run.end;
        let (before, after) = if stays {
            (run.start, run.end)
        } else {
            (gap, gap)
        };
        let max = before
            .checked_sub(1)
            .map_or(0, |i| max_depth_after(&blocks[i]));
        let min = blocks.get(after).map_or(0, |b| b.depth).min(max);
        let depth = depth.clamp(min, max);
        let by = i16::from(depth) - i16::from(blocks[run.start].depth);
        let by = i8::try_from(by).map_err(|_| OpError::OutOfRange)?;
        let first = blocks[run.start].id;
        let (from, count) = (run.start, run.len());
        let to = match gap {
            _ if stays => from,
            g if g > from => g - count,
            g => g,
        };
        if to != from {
            self.run(Op::MoveBlocks {
                first,
                count,
                from,
                to,
            })?;
        }
        if by != 0 {
            for i in to..to + count {
                self.shift_depth(i, by)?;
            }
        }
        // The moved blocks and the block after them, and the blocks around the place they left.
        for i in (to..=to + count).chain([from, from + count]) {
            self.clamp_indent(i)?;
        }
        Ok(())
    }

    /// `Alt+↑` / `Alt+↓`: moves the selected blocks one step. The selection moves with them.
    pub fn move_blocks(&mut self, up: bool, now: f64) {
        let Some(run) = self.selected_run() else {
            return;
        };
        let Some((gap, depth)) = self.step(&run, up) else {
            return;
        };
        self.edit(EditKind::Other, now, |ed| {
            ed.place(run, gap, depth)?;
            Ok(ed.selection())
        });
    }

    /// Where one step takes `run`. A callout is entered through its nearer edge and left through its first
    /// or last place; a note is stepped over whole, and notes don't enter callouts.
    fn step(&self, run: &Range<usize>, up: bool) -> Option<(usize, u8)> {
        let doc = self.doc();
        let blocks = doc.blocks();
        let depth = blocks[run.start].depth;
        let notes = blocks[run.clone()].iter().any(is_note);
        let enters = |i: usize| !notes && matches!(blocks[i].kind, BlockKind::Callout { .. });
        if up {
            let above = run.start.checked_sub(1)?;
            if blocks[above].depth < depth {
                return Some((above, depth - 1));
            }
            let sibling = blocks[..=above].iter().rposition(|b| b.depth <= depth)?;
            return Some(if enters(sibling) {
                (run.start, depth.checked_add(1)?)
            } else {
                (sibling, depth)
            });
        }
        match blocks.get(run.end) {
            Some(n) if n.depth == depth => {
                if enters(run.end) {
                    Some((run.end + 1, depth.checked_add(1)?))
                } else if !notes && run.end == notes_start(doc) {
                    None
                } else {
                    Some((doc.group(run.end).end, depth))
                }
            }
            _ => Some((run.end, depth.checked_sub(1)?)),
        }
    }

    /// Moves blocks `first..=last` so they start right before `before` (`None`: at the end), in the same
    /// callout as it. Nothing happens when `before` is one of them.
    pub fn move_blocks_to(
        &mut self,
        first: BlockId,
        last: BlockId,
        before: Option<BlockId>,
        now: f64,
    ) {
        self.drop_blocks(first, last, before, None, now);
    }

    /// [`Editor::move_blocks_to`] for dragging a block's handle: `depth` says which of the callouts that end
    /// right there takes the blocks (0 for none).
    pub fn drop_blocks(
        &mut self,
        first: BlockId,
        last: BlockId,
        before: Option<BlockId>,
        depth: Option<u8>,
        now: f64,
    ) {
        let doc = self.doc();
        let (Some(a), Some(b)) = (doc.index_of(first), doc.index_of(last)) else {
            return;
        };
        let run = self.sibling_run(a.min(b), a.max(b));
        let mut gap = match before {
            Some(id) => match doc.index_of(id) {
                Some(t) => t,
                None => return,
            },
            None => doc.len(),
        };
        let blocks = doc.blocks();
        let stays = gap == run.start || gap == run.end;
        if (stays && depth.is_none()) || (run.start + 1..run.end).contains(&gap) {
            return;
        }
        let mut depth = depth.unwrap_or_else(|| blocks.get(gap).map_or(0, |b| b.depth));
        if blocks[run.clone()].iter().any(is_note) {
            // Notes stay at the document's own level: after the callout they were dropped in.
            while blocks.get(gap).is_some_and(|b| b.depth > 0) {
                gap += 1;
            }
            depth = 0;
        } else if depth == 0 {
            gap = gap.min(notes_start(doc));
        }
        self.edit(EditKind::Other, now, |ed| {
            ed.place(run, gap, depth)?;
            Ok(ed.selection())
        });
    }

    // ---- sections -------------------------------------------------------------------------------------

    /// The blocks of the section a heading starts: up to the next heading of the same or a higher level
    /// beside it, the end of the callout the heading is in, or the notes at the end of the document.
    pub fn section_range(&self, heading: BlockId) -> Option<Range<usize>> {
        let doc = self.doc();
        let i = doc.index_of(heading)?;
        let h = &doc.blocks()[i];
        let BlockKind::Heading(level) = h.kind else {
            return None;
        };
        let end = doc.blocks()[i + 1..]
            .iter()
            .position(|b| {
                b.depth < h.depth
                    || (b.depth == h.depth && matches!(b.kind, BlockKind::Heading(l) if l <= level))
            })
            .map_or(doc.len(), |k| i + 1 + k);
        let notes = notes_start(doc);
        Some(i..if i < notes { end.min(notes) } else { end })
    }

    /// The heading whose section holds the caret.
    fn caret_section(&self) -> Option<BlockId> {
        section_of(self.doc(), self.selection().head.block)
    }

    /// Moves a section (a heading and its content) above the previous section of the same level, or below
    /// the next one. Sections don't leave their parent or their callout: nothing happens at the first or
    /// last sibling. `heading` is the caret's section when `None`.
    pub fn move_section(&mut self, heading: Option<BlockId>, up: bool, now: f64) {
        let Some(h) = heading.or_else(|| self.caret_section()) else {
            return;
        };
        let Some(range) = self.section_range(h) else {
            return;
        };
        let blocks = self.doc().blocks();
        let (kind, depth) = (blocks[range.start].kind.clone(), blocks[range.start].depth);
        let BlockKind::Heading(level) = kind else {
            return;
        };
        let gap = if up {
            // The nearest heading above that ends a section of this level, in the same callout.
            let sibling = blocks[..range.start]
                .iter()
                .enumerate()
                .rev()
                .take_while(|(_, b)| b.depth >= depth)
                .find(|(_, b)| {
                    b.depth == depth && matches!(b.kind, BlockKind::Heading(l) if l <= level)
                });
            match sibling {
                Some((i, b)) if b.kind == kind => i,
                _ => return,
            }
        } else {
            match blocks.get(range.end) {
                Some(n) if n.depth == depth && n.kind == kind => match self.section_range(n.id) {
                    Some(next) => next.end,
                    None => return,
                },
                _ => return,
            }
        };
        self.edit(EditKind::Other, now, |ed| {
            ed.place(range, gap, depth)?;
            Ok(ed.selection())
        });
    }

    /// Moves a section so it starts right before block `before` (`None`: at the end), for dragging in the
    /// outline. Nothing happens when `before` is inside the section or in another callout.
    pub fn move_section_to(&mut self, heading: BlockId, before: Option<BlockId>, now: f64) {
        let Some(range) = self.section_range(heading) else {
            return;
        };
        let doc = self.doc();
        let blocks = doc.blocks();
        let depth = blocks[range.start].depth;
        // The places in the same callout.
        let inside = match doc.container_of(range.start) {
            Some(c) => c + 1..doc.group(c).end,
            None => 0..notes_start(doc),
        };
        let gap = match before {
            Some(b) => match doc.index_of(b) {
                Some(t) => t,
                None => return,
            },
            None if depth == 0 => inside.end,
            None => return,
        };
        let beside = gap == inside.end || blocks.get(gap).is_some_and(|b| b.depth == depth);
        if range.contains(&gap)
            || gap == range.end
            || !(inside.start..=inside.end).contains(&gap)
            || !beside
        {
            return;
        }
        self.edit(EditKind::Other, now, |ed| {
            ed.place(range, gap, depth)?;
            Ok(ed.selection())
        });
    }
}
