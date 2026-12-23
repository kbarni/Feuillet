//! Merging two versions of a document that come from the same earlier one (design §3.8): what the user
//! wrote and what another program saved meanwhile. Blocks are the unit: changes to different blocks are
//! put together, and nothing is guessed when both sides changed the same one.

use std::collections::HashMap;

use crate::diff::{Change, diff};
use crate::model::{Block, BlockKind, Document, NewBlock};
use crate::replace::Content;

/// `base` with the changes of both `mine` and `theirs`: its blocks and its front matter. `None` when the
/// changes overlap, and the user has to choose.
pub fn merge(
    base: &Document,
    mine: &Document,
    theirs: &Document,
) -> Option<(Vec<NewBlock>, Option<String>)> {
    let front = one_side(&base.front_matter, &mine.front_matter, &theirs.front_matter)?;
    let of = |d: &Document, r: std::ops::Range<usize>| -> Vec<NewBlock> {
        d.blocks()[r].iter().map(NewBlock::from).collect()
    };
    let content = |d: &'_ Document| d.blocks().iter().map(NewBlock::from).collect::<Vec<_>>();
    let changes = |to: &Document| {
        let old: Vec<Content<'_>> = base.blocks().iter().map(Content).collect();
        let new: Vec<Content<'_>> = to.blocks().iter().map(Content).collect();
        diff(&old, &new)
    };
    let (ours, others) = (changes(mine), changes(theirs));
    if others.is_empty() {
        return Some((content(mine), front));
    }
    if ours.is_empty() {
        return Some((content(theirs), front));
    }
    let (mut i, mut j, mut at) = (0, 0, 0);
    let mut out = Vec::new();
    let mut put = |out: &mut Vec<NewBlock>, c: &Change, new: Vec<NewBlock>| {
        out.extend(of(base, at..c.old.start));
        out.extend(new);
        at = c.old.end;
    };
    loop {
        match (ours.get(i), others.get(j)) {
            (None, None) => break,
            (Some(a), None) => {
                put(&mut out, a, of(mine, a.new.clone()));
                i += 1;
            }
            (None, Some(b)) => {
                put(&mut out, b, of(theirs, b.new.clone()));
                j += 1;
            }
            (Some(a), Some(b)) => {
                let (x, y) = (of(mine, a.new.clone()), of(theirs, b.new.clone()));
                if a.old == b.old && (x == y || a.old.is_empty()) {
                    // The same change on both sides, or an empty paragraph where the other side wrote.
                    let blank = |blocks: &[NewBlock]| blocks.iter().all(is_blank);
                    let both = match x == y {
                        true => x,
                        false if blank(&x) || blank(&y) => [x, y].concat(),
                        false => return None,
                    };
                    put(&mut out, a, both);
                    (i, j) = (i + 1, j + 1);
                } else if a.old.start < b.old.end && b.old.start < a.old.end {
                    return None;
                } else if (a.old.start, a.old.end) < (b.old.start, b.old.end) {
                    put(&mut out, a, x);
                    i += 1;
                } else {
                    put(&mut out, b, y);
                    j += 1;
                }
            }
        }
    }
    out.extend(of(base, at..base.len()));
    let (mine, theirs) = (content(mine), content(theirs));
    (!repeats(&out, &mine, &theirs)).then_some((out, front))
}

/// The value that changed, when only one side changed it or both did in the same way.
fn one_side<T: Clone + PartialEq>(base: &T, mine: &T, theirs: &T) -> Option<T> {
    if theirs == base || mine == theirs {
        Some(mine.clone())
    } else {
        (mine == base).then(|| theirs.clone())
    }
}

fn is_blank(b: &NewBlock) -> bool {
    b.kind == BlockKind::Paragraph && b.text.trim().is_empty()
}

/// Whether the result says something more often than either side does: a passage that both moved, to two
/// places, or a label or a note's number that both gave to something new.
fn repeats(merged: &[NewBlock], mine: &[NewBlock], theirs: &[NewBlock]) -> bool {
    fn count(blocks: &[NewBlock]) -> HashMap<(bool, &str), usize> {
        let mut out = HashMap::new();
        for b in blocks {
            let name = match &b.kind {
                BlockKind::FootnoteDef { label } => Some(label.as_str()),
                BlockKind::Math { attrs } | BlockKind::Image { attrs, .. } => attrs.id.as_deref(),
                BlockKind::Table(t) => t.attrs.id.as_deref(),
                _ => None,
            };
            let text = Some(b.text.as_str()).filter(|t| !t.trim().is_empty());
            for key in [text.map(|t| (false, t)), name.map(|n| (true, n))] {
                *out.entry(key.unwrap_or_default()).or_insert(0) += 1;
            }
        }
        out.remove(&(false, ""));
        out
    }
    let (a, b) = (count(mine), count(theirs));
    let most = |k| a.get(k).max(b.get(k)).copied().unwrap_or(0);
    count(merged).iter().any(|(k, n)| *n > most(k))
}

/// Whether `text`, read back as `read`, still says what `blocks` do. A merge can put together blocks that
/// can't stand next to each other in a file.
pub fn says_the_same(blocks: &[NewBlock], read: &Document) -> bool {
    let a = blocks.iter().filter(|b| !is_blank(b));
    let a = a.map(|b| (&b.kind, b.text.trim(), b.indent, b.depth));
    let seen = |b: &&Block| b.kind != BlockKind::Paragraph || !b.text.trim().is_empty();
    let b = read.blocks().iter().filter(seen);
    a.eq(b.map(|b| (&b.kind, b.text.trim(), b.indent, b.depth)))
}
