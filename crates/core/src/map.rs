//! The mind map: the document's headings and list items seen as a tree of ideas, and the commands that add,
//! move and turn them. The map is only a way to see the document: nothing about it is in the file.
//!
//! A heading is under the last higher heading before it, a list item under the item it is nested in or the
//! heading of its section. Everything else (paragraphs, tables, callouts…) is the text of the heading it
//! follows, and moves with it.

use std::ops::Range;

use crate::containers::notes_start;
use crate::editor::Editor;
use crate::history::EditKind;
use crate::id::BlockId;
use crate::model::{Block, BlockKind, Document, NewBlock};
use crate::ops::{Op, OpError};
use crate::selection::{Pos, Selection};

/// The deepest heading Markdown has.
const MAX_LEVEL: u8 = 6;
/// Under a heading of this level, a new idea is a list item: menus offer three levels.
const LAST_OFFERED: u8 = 3;

/// One idea of the map.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Idea {
    /// Its heading or list item; `None` for the centre of a document without a single title.
    pub block: Option<BlockId>,
    pub parent: Option<usize>,
    /// List items come before headings.
    pub children: Vec<usize>,
    /// Its blocks: its own, its text, and the ideas under it.
    pub blocks: Range<usize>,
    /// Its text: the blocks that aren't ideas, by index.
    pub body: Vec<usize>,
    /// How many ideas it is under.
    pub depth: usize,
}

/// The ideas of a document, in its order. The first is the centre: the title when the document starts with
/// its only level 1 heading, otherwise an idea without a block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Map {
    ideas: Vec<Idea>,
}

/// Why a command on an idea did nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The idea, or one under it, has text, which a list item can't hold.
    HasText,
    /// A heading would be deeper than Markdown allows.
    TooDeep,
    /// There is no such place, or no such idea.
    Nowhere,
}

/// Where [`Editor::move_idea`] takes an idea.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Before the idea above it, or after the one below, under the same one.
    Up,
    Down,
    /// Under the idea above it.
    In,
    /// Next to the idea it is under.
    Out,
}

fn is_item(b: &Block) -> bool {
    matches!(b.kind, BlockKind::ListItem { .. })
}

impl Map {
    pub fn of(doc: &Document) -> Map {
        let all = doc.blocks();
        let end = notes_start(doc);
        let titles = all[..end]
            .iter()
            .filter(|b| b.depth == 0 && b.kind == BlockKind::Heading(1))
            .count();
        let blank = all.len() == 1 && all[0].kind == BlockKind::Paragraph && all[0].text.is_empty();
        let titled = blank || (end > 0 && titles == 1 && all[0].kind == BlockKind::Heading(1));
        let mut ideas = vec![Idea {
            block: titled.then(|| all[0].id),
            parent: None,
            children: Vec::new(),
            blocks: 0..end,
            body: Vec::new(),
            depth: 0,
        }];
        // The ideas the next block can be under, with their rank: a heading's level, then a list's nesting.
        let mut open: Vec<(u16, usize)> = vec![(0, 0)];
        for (i, b) in all[..end].iter().enumerate().skip(usize::from(titled)) {
            let rank = match b.kind {
                BlockKind::Heading(l) if b.depth == 0 => Some(u16::from(l)),
                BlockKind::ListItem { .. } if b.depth == 0 => {
                    Some(u16::from(MAX_LEVEL) + 1 + u16::from(b.indent))
                }
                _ => None,
            };
            // A text ends the list before it.
            let limit = rank.unwrap_or(u16::from(MAX_LEVEL) + 1);
            while open.len() > 1 && open.last().is_some_and(|(r, _)| *r >= limit) {
                if let Some((_, n)) = open.pop() {
                    ideas[n].blocks.end = i;
                }
            }
            let parent = open.last().map_or(0, |(_, n)| *n);
            let Some(rank) = rank else {
                ideas[parent].body.push(i);
                continue;
            };
            let n = ideas.len();
            ideas[parent].children.push(n);
            ideas.push(Idea {
                block: Some(b.id),
                parent: Some(parent),
                children: Vec::new(),
                blocks: i..end,
                body: Vec::new(),
                depth: ideas[parent].depth + 1,
            });
            open.push((rank, n));
        }
        Map { ideas }
    }

    pub fn ideas(&self) -> &[Idea] {
        &self.ideas
    }

    /// The idea that is this block, or whose text it is in. The notes at the end belong to the centre.
    pub fn idea_at(&self, doc: &Document, block: BlockId) -> usize {
        let Some(i) = doc.index_of(block) else {
            return 0;
        };
        self.ideas
            .iter()
            .rposition(|n| n.blocks.contains(&i))
            .unwrap_or(0)
    }

    /// The idea whose own block this is.
    fn find(&self, block: BlockId) -> Option<usize> {
        self.ideas.iter().position(|n| n.block == Some(block))
    }

    fn is_heading(&self, doc: &Document, n: usize) -> bool {
        let block = self.ideas[n].block.and_then(|b| doc.get(b));
        block.is_some_and(|b| matches!(b.kind, BlockKind::Heading(_)))
    }

    fn is_item(&self, doc: &Document, n: usize) -> bool {
        self.ideas[n]
            .block
            .and_then(|b| doc.get(b))
            .is_some_and(is_item)
    }

    /// The level of the headings right under an idea.
    fn level_under(&self, doc: &Document, n: usize) -> u8 {
        let level = |n: usize| match self.ideas[n].block.and_then(|b| doc.get(b))?.kind {
            BlockKind::Heading(l) => Some(l),
            _ => None,
        };
        let last = self.ideas[n].children.iter().rev().find_map(|c| level(*c));
        last.unwrap_or_else(|| level(n).unwrap_or(0) + 1)
    }

    /// Where a list item put last under this idea goes: after its other items, before its headings.
    fn item_gap(&self, doc: &Document, n: usize) -> usize {
        let idea = &self.ideas[n];
        if self.is_item(doc, n) {
            return idea.blocks.end;
        }
        let mut children = idea.children.iter();
        if let Some(last) = children.rfind(|c| self.is_item(doc, **c)) {
            return self.ideas[*last].blocks.end;
        }
        let first = idea.children.first();
        first.map_or(idea.blocks.end, |c| self.ideas[*c].blocks.start)
    }

    /// Where a heading that takes an item's place goes: before the other headings of its section, so that
    /// what follows doesn't fall under it.
    fn heading_gap(&self, doc: &Document, n: usize) -> usize {
        let idea = &self.ideas[n];
        let mut children = idea.children.iter();
        let first = children.find(|c| self.is_heading(doc, **c));
        first.map_or(idea.blocks.end, |c| self.ideas[*c].blocks.start)
    }

    /// The idea and all those under it.
    fn within(&self, n: usize) -> impl Iterator<Item = &Idea> {
        let blocks = &self.ideas[n].blocks;
        self.ideas[n..]
            .iter()
            .take_while(move |i| i.blocks.start < blocks.end)
    }

    /// What the blocks of an idea become when it is a list item of this nesting. Headings take `kind`.
    fn as_items(
        &self,
        doc: &Document,
        n: usize,
        indent: usize,
        kind: &BlockKind,
    ) -> Result<Vec<Change>, Refused> {
        let depth = self.ideas[n].depth;
        self.within(n)
            .map(|i| {
                let block = i.block.and_then(|b| doc.get(b)).ok_or(Refused::Nowhere)?;
                if !i.body.is_empty() {
                    return Err(Refused::HasText);
                }
                Ok(Change {
                    block: block.id,
                    kind: if is_item(block) {
                        block.kind.clone()
                    } else {
                        kind.clone()
                    },
                    indent: u8::try_from(indent + i.depth - depth).map_err(|_| Refused::TooDeep)?,
                })
            })
            .collect()
    }

    /// The same when it is a heading of this level: the headings under it follow, its items stay items.
    fn as_heading(&self, doc: &Document, n: usize, level: u8) -> Result<Vec<Change>, Refused> {
        let depth = self.ideas[n].depth;
        let top = self.ideas[n].block.and_then(|b| doc.get(b));
        let top = top.ok_or(Refused::Nowhere)?;
        let was = match top.kind {
            BlockKind::Heading(l) => Some(l),
            _ => None,
        };
        let mut out = Vec::new();
        for i in self.within(n) {
            let block = i.block.and_then(|b| doc.get(b)).ok_or(Refused::Nowhere)?;
            let (kind, indent) = match (&block.kind, was) {
                (BlockKind::Heading(l), Some(was)) => {
                    let to = level + (l - was);
                    if to > MAX_LEVEL {
                        return Err(Refused::TooDeep);
                    }
                    (BlockKind::Heading(to), 0)
                }
                (_, Some(_)) => continue,
                _ if block.id == top.id && level <= MAX_LEVEL => (BlockKind::Heading(level), 0),
                _ if block.id == top.id => return Err(Refused::TooDeep),
                (kind, None) => {
                    let indent = u8::try_from(i.depth - depth - 1);
                    (kind.clone(), indent.map_err(|_| Refused::TooDeep)?)
                }
            };
            out.push(Change {
                block: block.id,
                kind,
                indent,
            });
        }
        Ok(out)
    }
}

/// What a block becomes when its idea moves.
#[derive(Debug)]
struct Change {
    block: BlockId,
    kind: BlockKind,
    indent: u8,
}

impl Editor {
    /// Adds an empty idea after `from`: under it with `child`, next to it otherwise. `None` is the centre
    /// when it has no block; what is next to the centre is under it. The caret goes to the new idea.
    pub fn add_idea(
        &mut self,
        from: Option<BlockId>,
        child: bool,
        now: f64,
    ) -> Result<BlockId, Refused> {
        let map = Map::of(self.doc());
        let n = from.map_or(Some(0), |b| map.find(b));
        let n = n.ok_or(Refused::Nowhere)?;
        let doc = self.doc();
        let idea = &map.ideas[n];
        let new = |kind, indent, at| (NewBlock::new(kind, "").indent(indent), at);
        let own = idea.block.and_then(|b| doc.get(b));
        let (block, at) = match own {
            Some(b) if !child && idea.parent.is_some() => {
                let kind = match &b.kind {
                    k @ BlockKind::Heading(_) => k.clone(),
                    k => k.continuation(),
                };
                new(kind, b.indent, idea.blocks.end)
            }
            _ => {
                let last = idea.children.last().map(|c| &map.ideas[*c]);
                let last = last.and_then(|c| doc.get(c.block?));
                let level = map.level_under(doc, n);
                let bullet = BlockKind::ListItem {
                    ordered: false,
                    checked: None,
                };
                match (last, own) {
                    (Some(l), _) if is_item(l) => {
                        new(l.kind.continuation(), l.indent, map.item_gap(doc, n))
                    }
                    (None, Some(b)) if is_item(b) => {
                        let indent = b.indent.checked_add(1).ok_or(Refused::TooDeep)?;
                        new(b.kind.continuation(), indent, idea.blocks.end)
                    }
                    (None, _) if level > LAST_OFFERED => new(bullet, 0, map.item_gap(doc, n)),
                    _ => new(BlockKind::Heading(level), 0, idea.blocks.end),
                }
            }
        };
        let id = self.new_block_id();
        self.edit(EditKind::Other, now, |ed| {
            ed.run(Op::InsertBlock { at, id, block })?;
            Ok(Selection::caret(Pos::new(id, 0)))
        });
        Ok(id)
    }

    /// Deletes an idea with its text and the ideas under it. The caret goes to the idea before it, the one
    /// after it, or the one it was under. The centre stays.
    pub fn delete_idea(&mut self, block: BlockId, now: f64) -> Result<(), Refused> {
        let map = Map::of(self.doc());
        let n = map.find(block).filter(|n| *n > 0).ok_or(Refused::Nowhere)?;
        let idea = &map.ideas[n];
        let parent = idea.parent.unwrap_or(0);
        let siblings = &map.ideas[parent].children;
        let k = siblings.iter().position(|c| *c == n).unwrap_or(0);
        let beside = k.checked_sub(1).or(Some(k + 1));
        let next = beside
            .and_then(|k| siblings.get(k))
            .and_then(|c| map.ideas[*c].block)
            .or(map.ideas[parent].block);
        let range = idea.blocks.clone();
        self.edit(EditKind::Other, now, |ed| {
            if range.len() == ed.doc().len() {
                let id = ed.new_block_id();
                ed.run(Op::InsertBlock {
                    at: range.end,
                    id,
                    block: NewBlock::new(BlockKind::Paragraph, ""),
                })?;
            }
            for i in range.clone().rev() {
                ed.remove_op(i)?;
            }
            ed.clamp_indent(range.start)?;
            let caret = match next {
                Some(b) => Pos::new(b, ed.block(b)?.char_len()),
                None => Pos::new(ed.doc().first().id, 0),
            };
            Ok(Selection::caret(caret))
        });
        Ok(())
    }

    /// Puts an idea, with all it holds, last under another (`None`: the centre, when it has no block). A
    /// heading put under a list item becomes one.
    pub fn put_idea(
        &mut self,
        block: BlockId,
        under: Option<BlockId>,
        now: f64,
    ) -> Result<(), Refused> {
        let doc = self.doc();
        let map = Map::of(doc);
        let n = map.find(block).filter(|n| *n > 0).ok_or(Refused::Nowhere)?;
        let to = under.map_or(Some(0), |b| map.find(b));
        let to = to.ok_or(Refused::Nowhere)?;
        let range = map.ideas[n].blocks.clone();
        if range.contains(&map.ideas[to].blocks.start) && to != 0 {
            return Err(Refused::Nowhere);
        }
        let (changes, gap) = if let Some(b) = under.and_then(|b| doc.get(b)).filter(|b| is_item(b))
        {
            let changes =
                map.as_items(doc, n, usize::from(b.indent) + 1, &b.kind.continuation())?;
            (changes, map.ideas[to].blocks.end)
        } else if map.is_item(doc, n) {
            let changes = map.as_items(doc, n, 0, &BlockKind::Paragraph)?;
            (changes, map.item_gap(doc, to))
        } else {
            // Its own level doesn't count when it is there already.
            let level = map.level_under(doc, to);
            (map.as_heading(doc, n, level)?, map.ideas[to].blocks.end)
        };
        self.graft(range, gap, changes, now);
        Ok(())
    }

    /// Moves an idea one step, with all it holds.
    pub fn move_idea(&mut self, block: BlockId, step: Step, now: f64) -> Result<(), Refused> {
        let doc = self.doc();
        let map = Map::of(doc);
        let n = map.find(block).filter(|n| *n > 0).ok_or(Refused::Nowhere)?;
        let idea = &map.ideas[n];
        let parent = idea.parent.ok_or(Refused::Nowhere)?;
        let item = map.is_item(doc, n);
        let siblings = &map.ideas[parent].children;
        let k = siblings.iter().position(|c| *c == n);
        let k = k.ok_or(Refused::Nowhere)?;
        // Items and headings don't mix: items always come first.
        let beside = |k: Option<usize>| {
            k.and_then(|k| siblings.get(k))
                .copied()
                .filter(|c| map.is_item(doc, *c) == item)
                .and_then(|c| Some((&map.ideas[c], doc.get(map.ideas[c].block?)?)))
                .ok_or(Refused::Nowhere)
        };
        let (changes, gap) = match step {
            Step::Up | Step::Down => {
                let up = step == Step::Up;
                let (other, b) = beside(if up { k.checked_sub(1) } else { Some(k + 1) })?;
                let changes = if item {
                    map.as_items(doc, n, usize::from(b.indent), &b.kind)?
                } else if doc.get(block).is_some_and(|own| own.kind == b.kind) {
                    Vec::new()
                } else {
                    // Past a heading of another level, one of the two would fall under the other.
                    return Err(Refused::Nowhere);
                };
                let gap = if up {
                    other.blocks.start
                } else {
                    other.blocks.end
                };
                (changes, gap)
            }
            Step::In => {
                let (_, b) = beside(k.checked_sub(1))?;
                let under = Some(b.id);
                return self.put_idea(block, under, now);
            }
            Step::Out => {
                let b = map.ideas[parent].block.and_then(|b| doc.get(b));
                let b = b.filter(|_| parent > 0).ok_or(Refused::Nowhere)?;
                let changes = match b.kind {
                    BlockKind::Heading(level) => map.as_heading(doc, n, level)?,
                    _ => map.as_items(doc, n, usize::from(b.indent), &b.kind)?,
                };
                (changes, map.ideas[parent].blocks.end)
            }
        };
        self.graft(idea.blocks.clone(), gap, changes, now);
        Ok(())
    }

    /// Turns an idea into a heading, or a list item of this kind; it stays under the same one, or goes to
    /// the heading of its section. The level of a heading is the one of its place.
    pub fn turn_idea(&mut self, block: BlockId, to: &BlockKind, now: f64) -> Result<(), Refused> {
        let doc = self.doc();
        let map = Map::of(doc);
        let n = map.find(block).filter(|n| *n > 0).ok_or(Refused::Nowhere)?;
        let idea = &map.ideas[n];
        let mut parent = idea.parent.ok_or(Refused::Nowhere)?;
        let (changes, gap) = match (to, map.is_item(doc, n)) {
            (BlockKind::ListItem { .. }, true) => {
                let b = doc.get(block).ok_or(Refused::Nowhere)?;
                let change = Change {
                    block,
                    kind: to.clone(),
                    indent: b.indent,
                };
                (vec![change], idea.blocks.start)
            }
            (BlockKind::ListItem { .. }, false) => {
                (map.as_items(doc, n, 0, to)?, map.item_gap(doc, parent))
            }
            (BlockKind::Heading(_), true) => {
                while map.is_item(doc, parent) {
                    parent = map.ideas[parent].parent.ok_or(Refused::Nowhere)?;
                }
                let level = map.level_under(doc, parent);
                (map.as_heading(doc, n, level)?, map.heading_gap(doc, parent))
            }
            (BlockKind::Heading(_), false) => return Ok(()),
            _ => return Err(Refused::Nowhere),
        };
        self.graft(idea.blocks.clone(), gap, changes, now);
        Ok(())
    }

    /// Applies `changes`, then moves the blocks `range` before the block now at `gap`, as one undo step.
    fn graft(&mut self, range: Range<usize>, gap: usize, changes: Vec<Change>, now: f64) {
        self.edit(EditKind::Other, now, |ed| {
            for c in changes {
                ed.set_kind_op(c.block, c.kind)?;
                ed.set_indent_op(c.block, c.indent)?;
            }
            let (from, count) = (range.start, range.len());
            let to = match gap {
                g if g >= range.end => g - count,
                g if g <= from => g,
                _ => return Err(OpError::OutOfRange),
            };
            if to != from {
                let first = ed.doc().blocks()[from].id;
                ed.run(Op::MoveBlocks {
                    first,
                    count,
                    from,
                    to,
                })?;
            }
            for i in [to, to + count, from, from + count] {
                ed.clamp_indent(i)?;
            }
            Ok(ed.selection())
        });
    }
}
