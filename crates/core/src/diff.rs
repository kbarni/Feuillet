//! Differences between two texts or two lists: what version history shows, and how
//! [`crate::Editor::replace_document`] finds the blocks that changed.
//!
//! Items that appear once on both sides anchor the comparison (a patience diff, which keeps moved or
//! rewritten passages readable); what is left between two anchors goes through Myers' algorithm. That one is
//! given a limited effort: two long passages with nearly nothing in common are reported as replaced whole,
//! so comparing stays fast whatever the input.

use std::collections::HashMap;
use std::hash::Hash;
use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation as _;

/// The most insertions and deletions Myers' algorithm looks for between two anchors.
const MAX_EFFORT: usize = 1000;
/// How many times a passage is split again at the items that are unique within it.
const MAX_SPLITS: usize = 40;

/// One difference: the items `old` of the first list became the items `new` of the second. Either can be
/// empty (a pure insertion or deletion), never both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub old: Range<usize>,
    pub new: Range<usize>,
}

/// The differences between two lists, in order. Everything outside them is the same on both sides, and
/// two changes never touch.
pub fn diff<T: Eq + Hash>(old: &[T], new: &[T]) -> Vec<Change> {
    // Numbers instead of items: comparing them is cheap from here on.
    let mut ids: HashMap<&T, u32> = HashMap::new();
    let mut intern = |items| -> Vec<u32> {
        let number = |item| {
            let next = ids.len() as u32;
            *ids.entry(item).or_insert(next)
        };
        <&[T]>::into_iter(items).map(number).collect()
    };
    let (a, b) = (intern(old), intern(new));
    let kinds = ids.len();
    let mut finder = Finder {
        a: &a,
        b: &b,
        seen: vec![Seen::default(); kinds],
    };
    let mut raw = Vec::new();
    finder.compare(0..a.len(), 0..b.len(), &mut raw);
    // The pieces come in no particular order, and pieces that touch are one change.
    raw.sort_by_key(|c| (c.old.start, c.new.start));
    let mut out: Vec<Change> = Vec::with_capacity(raw.len());
    for c in raw {
        match out.last_mut() {
            Some(p) if p.old.end == c.old.start && p.new.end == c.new.start => {
                p.old.end = c.old.end;
                p.new.end = c.new.end;
            }
            _ => out.push(c),
        }
    }
    out
}

/// How often an item occurs in the passage being looked at, and where it was last.
#[derive(Clone, Copy, Default)]
struct Seen {
    in_a: u32,
    in_b: u32,
    at_b: usize,
}

struct Finder<'a> {
    a: &'a [u32],
    b: &'a [u32],
    seen: Vec<Seen>,
}

impl Finder<'_> {
    fn compare(&mut self, a: Range<usize>, b: Range<usize>, out: &mut Vec<Change>) {
        let mut todo = vec![(a, b, 0)];
        while let Some((mut a, mut b, splits)) = todo.pop() {
            while !a.is_empty() && !b.is_empty() && self.a[a.start] == self.b[b.start] {
                a.start += 1;
                b.start += 1;
            }
            while !a.is_empty() && !b.is_empty() && self.a[a.end - 1] == self.b[b.end - 1] {
                a.end -= 1;
                b.end -= 1;
            }
            if a.is_empty() && b.is_empty() {
                continue;
            }
            if a.is_empty() || b.is_empty() {
                out.push(Change { old: a, new: b });
                continue;
            }
            let anchors = if splits < MAX_SPLITS {
                self.anchors(a.clone(), b.clone())
            } else {
                Vec::new()
            };
            if anchors.is_empty() {
                self.myers(a, b, out);
                continue;
            }
            let (mut i, mut j) = (a.start, b.start);
            for (x, y) in anchors {
                todo.push((i..x, j..y, splits + 1));
                (i, j) = (x + 1, y + 1);
            }
            todo.push((i..a.end, j..b.end, splits + 1));
        }
    }

    /// Pairs of equal items that occur once on each side, in the longest run that is in order on both.
    fn anchors(&mut self, a: Range<usize>, b: Range<usize>) -> Vec<(usize, usize)> {
        for i in a.clone() {
            self.seen[self.a[i] as usize].in_a += 1;
        }
        for j in b.clone() {
            let s = &mut self.seen[self.b[j] as usize];
            s.in_b += 1;
            s.at_b = j;
        }
        let pairs: Vec<(usize, usize)> = a
            .clone()
            .filter_map(|i| {
                let s = self.seen[self.a[i] as usize];
                (s.in_a == 1 && s.in_b == 1).then_some((i, s.at_b))
            })
            .collect();
        for i in a {
            self.seen[self.a[i] as usize] = Seen::default();
        }
        for j in b {
            self.seen[self.b[j] as usize] = Seen::default();
        }
        // The longest increasing run of the second positions: `ends[n]` is the pair that ends the best run
        // of length n + 1, `before[i]` the pair before pair i in its run.
        let mut ends: Vec<usize> = Vec::new();
        let mut before: Vec<Option<usize>> = Vec::with_capacity(pairs.len());
        for (i, p) in pairs.iter().enumerate() {
            let n = ends.partition_point(|&e| pairs[e].1 < p.1);
            before.push(n.checked_sub(1).map(|m| ends[m]));
            if n == ends.len() {
                ends.push(i);
            } else {
                ends[n] = i;
            }
        }
        let mut run = Vec::with_capacity(ends.len());
        let mut at = ends.last().copied();
        while let Some(i) = at {
            run.push(pairs[i]);
            at = before[i];
        }
        run.reverse();
        run
    }

    /// The shortest edit script between two passages (E. Myers, "An O(ND) difference algorithm", 1986), or
    /// one change over both when they differ by more than [`MAX_EFFORT`].
    fn myers(&self, a: Range<usize>, b: Range<usize>, out: &mut Vec<Change>) {
        let (n, m) = (a.len() as isize, b.len() as isize);
        let most = (a.len() + b.len()).min(MAX_EFFORT) as isize;
        let at = |k: isize| (k + most + 1) as usize;
        // The furthest x reached on each diagonal k = x - y, and a copy of it per step to walk back.
        let mut v = vec![0isize; 2 * most as usize + 3];
        let mut steps: Vec<Vec<isize>> = Vec::new();
        for d in 0..=most {
            steps.push(v[at(-d - 1)..=at(d + 1)].to_vec());
            for k in (-d..=d).step_by(2) {
                let down = k == -d || (k != d && v[at(k - 1)] < v[at(k + 1)]);
                let mut x = if down { v[at(k + 1)] } else { v[at(k - 1)] + 1 };
                while x < n
                    && x - k < m
                    && self.a[a.start + x as usize] == self.b[b.start + (x - k) as usize]
                {
                    x += 1;
                }
                v[at(k)] = x;
                if x >= n && x - k >= m {
                    walk_back(&steps, (n, m), (a.start, b.start), out);
                    return;
                }
            }
        }
        out.push(Change { old: a, new: b });
    }
}

/// Reads the edit script from the saved steps, from the end `(x, y)` back to the start.
fn walk_back(
    steps: &[Vec<isize>],
    (mut x, mut y): (isize, isize),
    (a0, b0): (usize, usize),
    out: &mut Vec<Change>,
) {
    for (d, v) in steps.iter().enumerate().skip(1).rev() {
        let d = d as isize;
        let at = |k: isize| v[(k + d + 1) as usize];
        let k = x - y;
        let down = k == -d || (k != d && at(k - 1) < at(k + 1));
        let from_k = if down { k + 1 } else { k - 1 };
        let from_x = at(from_k);
        let from_y = from_x - from_k;
        let (i, j) = (a0 + from_x as usize, b0 + from_y as usize);
        out.push(if down {
            Change {
                old: i..i,
                new: j..j + 1,
            }
        } else {
            Change {
                old: i..i + 1,
                new: j..j,
            }
        });
        (x, y) = (from_x, from_y);
    }
}

/// Splits text into words, spaces and punctuation marks; joined together they are the text again.
pub fn words(text: &str) -> Vec<&str> {
    text.split_word_bounds().collect()
}

/// The differences between two lists of [`words`], for people to read: two changes with only spaces
/// between them are one.
pub fn diff_words(old: &[&str], new: &[&str]) -> Vec<Change> {
    let mut out: Vec<Change> = Vec::new();
    for c in diff(old, new) {
        match out.last_mut() {
            Some(p)
                if old[p.old.end..c.old.start]
                    .iter()
                    .all(|w| w.chars().all(|c| c == ' ')) =>
            {
                p.old.end = c.old.end;
                p.new.end = c.new.end;
            }
            _ => out.push(c),
        }
    }
    out
}

/// What happened to a piece of text between two versions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    Same,
    Removed,
    Added,
}

/// A stretch of the comparison of two texts, as [`compare`] gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hunk {
    /// Whole lines that are the same on both sides.
    Same(String),
    /// Changed lines: their pieces in reading order, removed text before what replaces it.
    Changed(Vec<(Tag, String)>),
}

/// Compares two texts line by line, and changed lines word by word. The `Same` and `Removed` pieces joined
/// together are the old text; the `Same` and `Added` ones the new text.
pub fn compare(old: &str, new: &str) -> Vec<Hunk> {
    let (a, b) = (lines(old), lines(new));
    let mut out = Vec::new();
    let mut at = 0;
    for c in diff(&a, &b) {
        if at < c.old.start {
            out.push(Hunk::Same(a[at..c.old.start].concat()));
        }
        at = c.old.end;
        out.push(Hunk::Changed(pieces(
            &a[c.old].concat(),
            &b[c.new].concat(),
        )));
    }
    if at < a.len() {
        out.push(Hunk::Same(a[at..].concat()));
    }
    out
}

/// Words added and removed from `old` to `new`.
pub fn count_words(old: &str, new: &str) -> (usize, usize) {
    let is_word = |w: &&str| w.chars().any(char::is_alphanumeric);
    let (mut added, mut removed) = (0, 0);
    let (a, b) = (lines(old), lines(new));
    for c in diff(&a, &b) {
        let (x, y) = (a[c.old].concat(), b[c.new].concat());
        let (x, y) = (words(&x), words(&y));
        for w in diff(&x, &y) {
            removed += x[w.old].iter().filter(|w| is_word(w)).count();
            added += y[w.new].iter().filter(|w| is_word(w)).count();
        }
    }
    (added, removed)
}

/// Lines with their line breaks.
fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

fn pieces(old: &str, new: &str) -> Vec<(Tag, String)> {
    let mut out: Vec<(Tag, String)> = Vec::new();
    let mut push = |tag, text: String| {
        if !text.is_empty() {
            out.push((tag, text));
        }
    };
    let (a, b) = (words(old), words(new));
    let changes = diff_words(&a, &b);
    let kept: usize = {
        let changed: usize = changes.iter().map(|c| c.old.len()).sum();
        a.len() - changed
    };
    // Text with little in common reads better as one passage replaced by another than word by word.
    if kept * 3 < a.len().min(b.len()) {
        push(Tag::Removed, old.to_owned());
        push(Tag::Added, new.to_owned());
        return out;
    }
    let mut at = 0;
    for c in changes {
        push(Tag::Same, a[at..c.old.start].concat());
        at = c.old.end;
        push(Tag::Removed, a[c.old].concat());
        push(Tag::Added, b[c.new].concat());
    }
    push(Tag::Same, a[at..].concat());
    out
}
