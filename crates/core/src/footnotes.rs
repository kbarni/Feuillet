//! Footnotes: a reference in the text (`[^1]`, an inline element) and its definition, a block of its own.

use std::collections::HashSet;

use crate::editor::Editor;
use crate::history::EditKind;
use crate::id::BlockId;
use crate::inline::{self, Token};
use crate::model::{Block, BlockKind, Document, NewBlock};
use crate::ops::{Op, OpError};
use crate::selection::{Pos, Selection};
use crate::spans::{self, Mark};
use crate::text;

/// The footnote references of a block: their start and end, and label.
fn references(b: &Block) -> impl Iterator<Item = (usize, usize, String)> {
    inline::tokens(b).into_iter().filter_map(|f| match f.token {
        Token::Footnote { label } => Some((f.start, f.end, label)),
        _ => None,
    })
}

/// Where a footnote is first referred to.
pub fn reference(doc: &Document, label: &str) -> Option<Pos> {
    doc.blocks().iter().find_map(|b| {
        references(b)
            .find(|(_, _, l)| l == label)
            .map(|(s, _, _)| Pos::new(b.id, s))
    })
}

/// The definition of a footnote.
pub fn definition<'a>(doc: &'a Document, label: &str) -> Option<&'a Block> {
    doc.blocks()
        .iter()
        .find(|b| matches!(&b.kind, BlockKind::FootnoteDef { label: l } if l == label))
}

/// The label of the footnote whose definition a block is in.
pub fn note_of(doc: &Document, block: BlockId) -> Option<&str> {
    let mut at = doc.index_of(block);
    while let Some(i) = at {
        if let BlockKind::FootnoteDef { label } = &doc.blocks()[i].kind {
            return Some(label);
        }
        at = doc.container_of(i);
    }
    None
}

/// The label of the reference `pos` is on or right next to.
pub fn reference_at(doc: &Document, pos: Pos) -> Option<(usize, usize, String)> {
    let b = doc.get(pos.block)?;
    references(b).find(|(s, e, _)| *s <= pos.offset && pos.offset <= *e)
}

/// The first number that no reference or definition uses.
fn free_label(doc: &Document) -> String {
    free_labels(doc).next().unwrap_or_default()
}

/// The numbers that no reference or definition uses.
pub(crate) fn free_labels(doc: &Document) -> impl Iterator<Item = String> + use<> {
    let mut used: HashSet<String> = HashSet::new();
    for b in doc.blocks() {
        used.extend(references(b).map(|(_, _, l)| l));
        if let BlockKind::FootnoteDef { label } = &b.kind {
            used.insert(label.clone());
        }
        // References in raw source (HTML…) count too.
        if b.kind == BlockKind::Raw {
            let labels = b.text.split("[^").skip(1);
            used.extend(labels.filter_map(|s| s.split_once(']').map(|(l, _)| l.to_owned())));
        }
    }
    (1usize..)
        .map(|n| n.to_string())
        .filter(move |n| !used.contains(n))
}

impl Editor {
    /// Inserts a footnote at the caret (after the selection): the reference, and an empty definition at the
    /// end of the document. Returns the reference's place, or `None` where a reference can't go (source, a
    /// caption, another note).
    pub fn insert_footnote(&mut self, now: f64) -> Option<Pos> {
        let (_, at) = self.selection().ordered(self.doc());
        let mut done = None;
        self.edit(EditKind::Other, now, |ed| {
            let at = ed.footnote_at(at)?;
            done = Some(at);
            Ok(Selection::caret(Pos::new(
                at.block,
                at.offset + ed.ref_len(at),
            )))
        });
        done
    }

    /// The length of the reference at `at`.
    fn ref_len(&self, at: Pos) -> usize {
        reference_at(self.doc(), at).map_or(0, |(s, e, _)| e - s)
    }

    /// The ops of [`Editor::insert_footnote`]. Returns the start of the reference.
    pub(crate) fn footnote_at(&mut self, at: Pos) -> Result<Pos, OpError> {
        let b = self.block(at.block)?;
        let refused = !b.kind.is_text() || matches!(b.kind, BlockKind::Image { .. });
        if refused || note_of(self.doc(), at.block).is_some() {
            return Err(OpError::Mismatch);
        }
        // Not in the middle of a formula or another reference.
        let offset = inline::tokens(b)
            .iter()
            .find(|f| f.start < at.offset && at.offset < f.end)
            .map_or(at.offset, |f| f.end);
        let at = Pos::new(at.block, offset);
        let label = free_label(self.doc());
        self.insert_plain(at.block, at.offset, &format!("[^{label}]"), &[Mark::Raw])?;
        self.define(label, "")?;
        Ok(at)
    }

    fn define(&mut self, label: String, text: &str) -> Result<BlockId, OpError> {
        let id = self.new_block_id();
        self.run(Op::InsertBlock {
            at: self.doc().len(),
            id,
            block: NewBlock::new(BlockKind::FootnoteDef { label }, text),
        })?;
        Ok(id)
    }

    /// Changes the text of a footnote (its definition's first paragraph) to `new`, from a field outside the
    /// document: only the part that differs is edited, so marks elsewhere stay. Creates the definition when
    /// there is none. The selection stays where it is.
    pub fn set_footnote_text(&mut self, label: &str, new: &str, now: f64) {
        let sel = self.selection();
        let Some(b) = definition(self.doc(), label) else {
            let label = label.to_owned();
            self.edit(EditKind::Other, now, |ed| {
                ed.define(label, new)?;
                Ok(sel)
            });
            return;
        };
        let (id, old): (_, Vec<char>) = (b.id, b.text.chars().collect());
        let new: Vec<char> = new.chars().collect();
        let same =
            |a: &mut dyn Iterator<Item = (&char, &char)>| a.take_while(|(x, y)| x == y).count();
        let head = same(&mut old.iter().zip(&new));
        let tail = same(&mut old[head..].iter().rev().zip(new[head..].iter().rev()));
        let (gone, added) = (old.len() - tail, new.len() - tail);
        let kind = if added > head {
            EditKind::Typing
        } else {
            EditKind::Deleting
        };
        self.edit(kind, now, |ed| {
            let marks: Vec<Mark> = spans::marks_for_typing(&ed.block(id)?.spans, head);
            ed.delete_text(id, head, gone)?;
            let text: String = new[head..added].iter().collect();
            ed.insert_plain(id, head, &text, &marks)?;
            // A formula or another inline element completed by what was typed.
            let literal = marks.iter().any(|m| matches!(m, Mark::Code | Mark::Raw));
            if added > head
                && !literal
                && let Some(start) = inline::completed(&new, 0, added)
            {
                let spans = spans::with_mark(&ed.block(id)?.spans, start, added, &Mark::Raw, true);
                ed.set_spans_op(id, spans)?;
            }
            let clamp = |p: Pos, ed: &Self| {
                let len = ed.block(p.block).map_or(0, |b| b.char_len());
                Pos::new(p.block, p.offset.min(len))
            };
            Ok(if [sel.anchor.block, sel.head.block].contains(&id) {
                let snap = |p: Pos| {
                    let p = clamp(p, ed);
                    let t = ed.block(p.block).map_or("", |b| b.text.as_str());
                    Pos::new(p.block, text::snap_grapheme(t, p.offset))
                };
                Selection {
                    anchor: snap(sel.anchor),
                    head: snap(sel.head),
                }
            } else {
                sel
            })
        });
    }

    /// Removes the definitions no reference points to. Returns how many.
    pub fn delete_unused_footnotes(&mut self, now: f64) -> usize {
        let mut gone: HashSet<String> = HashSet::new();
        // A note used only by an unused note is unused too.
        loop {
            let doc = self.doc();
            let mut used: HashSet<String> = HashSet::new();
            for b in doc.blocks() {
                let home = note_of(doc, b.id);
                if home.is_none_or(|l| !gone.contains(l)) {
                    used.extend(
                        references(b)
                            .map(|(_, _, l)| l)
                            .filter(|l| Some(l.as_str()) != home),
                    );
                }
            }
            let before = gone.len();
            gone.extend(doc.blocks().iter().filter_map(|b| match &b.kind {
                BlockKind::FootnoteDef { label } if !used.contains(label) => Some(label.clone()),
                _ => None,
            }));
            if gone.len() == before {
                break;
            }
        }
        if gone.is_empty() {
            return 0;
        }
        let mut count = 0;
        self.edit(EditKind::Other, now, |ed| {
            let sel = ed.selection();
            let unused = |b: &Block| {
                matches!(&b.kind, BlockKind::FootnoteDef { label } if gone.contains(label))
            };
            // A document keeps at least one block.
            let id = ed.new_block_id();
            let at = ed.doc().len();
            ed.run(Op::InsertBlock {
                at,
                id,
                block: NewBlock::new(BlockKind::Paragraph, ""),
            })?;
            for i in (0..at).rev() {
                if unused(&ed.doc().blocks()[i]) {
                    count += 1;
                    for k in ed.doc().group(i).rev() {
                        ed.remove_op(k)?;
                    }
                }
            }
            if ed.doc().len() > 1 {
                ed.remove_op(ed.doc().len() - 1)?;
            }
            let keep = |p: Pos| ed.doc().get(p.block).is_some();
            Ok(if keep(sel.anchor) && keep(sel.head) {
                sel
            } else {
                let last = ed.doc().last();
                Selection::caret(Pos::new(last.id, last.char_len()))
            })
        });
        count
    }
}
