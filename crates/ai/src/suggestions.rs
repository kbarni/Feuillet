//! An answer as suggestions the user can take one by one. A correction is a few words; what is written anew
//! is taken by sentences, as half of a reworded sentence says nothing; and blocks that become others, a
//! list for a paragraph, are taken together.

use feuillet_core::diff::{self, Change, Hunk, Step, Tag};
use feuillet_core::i18n::tr;
use feuillet_core::text::char_len;
use feuillet_core::{Mark, NewBlock};

use crate::passage::{New, Passage, Rewrite, Rich, citations, joined, markdown, shown};
use crate::task::Task;

/// How much of the text around a correction is shown, in chars.
const AROUND: usize = 40;

/// A line to show: its pieces in reading order, removed text before what replaces it.
pub type Pieces = Vec<(Tag, String)>;

/// One change that can be made without the others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub lines: Vec<Pieces>,
}

/// All that an answer changes, in the order of the text; nothing when it changes nothing.
#[derive(Clone, Debug)]
pub struct Suggestions {
    pub list: Vec<Suggestion>,
    units: Vec<Unit>,
    all: Rewrite,
}

/// What an answer is made of. The numbers are places in the list of suggestions.
#[derive(Clone, Debug)]
enum Unit {
    /// The text of a block that stays.
    Text {
        block: Box<NewBlock>,
        parts: Vec<Part>,
        /// What goes between two sentences; `None` when the parts are words, spaces included.
        gap: Option<String>,
    },
    /// Blocks instead of others.
    Blocks {
        number: usize,
        old: Vec<NewBlock>,
        new: Vec<NewBlock>,
    },
    /// A paragraph after the passage.
    Added { number: usize, text: Rich },
}

/// A stretch of a text: the same on both sides without a number.
#[derive(Clone, Debug)]
struct Part {
    number: Option<usize>,
    old: Rich,
    new: Rich,
}

impl Suggestions {
    pub(crate) fn new(passage: &Passage, task: Task, rewrite: Rewrite) -> Self {
        let mut out = Self {
            list: Vec::new(),
            units: Vec::new(),
            all: rewrite.clone(),
        };
        if passage.before() == passage.after(&rewrite) {
            return out;
        }
        match &rewrite.0 {
            New::Texts(texts) => {
                for (piece, new) in passage.pieces.iter().zip(texts) {
                    out.text(task, piece.was.paragraph(), &piece.was, new);
                }
                for text in texts.iter().skip(passage.pieces.len()) {
                    let number = out.add(vec![vec![(Tag::Added, show(text))]]);
                    out.units.push(Unit::Added {
                        number,
                        text: text.clone(),
                    });
                }
            }
            New::Blocks(new) => out.blocks(task, &passage.blocks, new),
        }
        out
    }

    fn add(&mut self, lines: Vec<Pieces>) -> usize {
        self.list.push(Suggestion { lines });
        self.list.len() - 1
    }

    /// A block whose text changes, and nothing else of it.
    fn text(&mut self, task: Task, block: NewBlock, was: &Rich, new: &Rich) {
        let (parts, gap) = if show(was) == show(new) {
            (Vec::new(), None)
        } else if task == Task::Correct {
            (self.words(was, new), None)
        } else if task == Task::Translate {
            // Words of two languages have nothing to compare, and half a paragraph translated is no use.
            let mut parts = Vec::new();
            self.replaced((was.clone(), new.clone()), &mut parts);
            (parts, None)
        } else {
            let (parts, gap) = self.sentences(was, new);
            (parts, Some(gap))
        };
        self.units.push(Unit::Text {
            block: Box::new(block),
            parts,
            gap,
        });
    }

    fn words(&mut self, was: &Rich, new: &Rich) -> Vec<Part> {
        let mut parts = compare_words(was, new);
        for i in 0..parts.len() {
            if parts[i].number.is_none() {
                continue;
            }
            let same = |i: usize| parts.get(i).filter(|p| p.number.is_none());
            let before = i.checked_sub(1).and_then(same);
            let before = before.map(|p| ending(&p.old.text, i == 1));
            let after = same(i + 1).map(|p| beginning(&p.old.text, i + 2 == parts.len()));
            let line = vec![
                (Tag::Same, before.unwrap_or_default()),
                (Tag::Removed, show(&parts[i].old)),
                (Tag::Added, show(&parts[i].new)),
                (Tag::Same, after.unwrap_or_default()),
            ];
            parts[i].number = Some(self.add(lines_of(line)));
        }
        parts
    }

    fn sentences(&mut self, was: &Rich, new: &Rich) -> (Vec<Part>, String) {
        let (a, b) = (
            cut(was, &diff::sentences(&was.text)),
            cut(new, &diff::sentences(&new.text)),
        );
        let gap = |all: &[Rich]| {
            let first = all.first().filter(|_| all.len() > 1)?;
            let end = first.text.trim_end().len();
            Some(first.text[end..].to_owned())
        };
        let gap = gap(&b)
            .or_else(|| gap(&a))
            .unwrap_or_else(|| " ".to_owned());
        let key = |r: &Rich| r.without_end();
        let (x, y): (Vec<Rich>, Vec<Rich>) =
            (a.iter().map(key).collect(), b.iter().map(key).collect());
        let mut parts = Vec::new();
        let mut run = (Rich::default(), Rich::default());
        for step in diff::pair(&x, &y, |r| &r.text) {
            match step {
                Step::Remove(i) => run.0.push(&a[i]),
                Step::Insert(j) => run.1.push(&b[j]),
                Step::Edit(i, j) => {
                    self.replaced(std::mem::take(&mut run), &mut parts);
                    let number = (x[i] != y[j]).then(|| {
                        let pieces = compare_words(&x[i], &y[j]).into_iter().flat_map(|p| {
                            if p.number.is_some() {
                                vec![(Tag::Removed, show(&p.old)), (Tag::Added, show(&p.new))]
                            } else {
                                vec![(Tag::Same, show(&p.old))]
                            }
                        });
                        self.add(lines_of(pieces.collect()))
                    });
                    parts.push(Part {
                        number,
                        old: a[i].clone(),
                        new: b[j].clone(),
                    });
                }
            }
        }
        self.replaced(run, &mut parts);
        (parts, gap)
    }

    /// Sentences that have nothing to do with those they replace.
    fn replaced(&mut self, (old, new): (Rich, Rich), parts: &mut Vec<Part>) {
        if old.text.is_empty() && new.text.is_empty() {
            return;
        }
        let side = |tag, r: &Rich| lines_of(vec![(tag, show(&r.without_end()))]);
        let mut lines = side(Tag::Removed, &old);
        lines.extend(side(Tag::Added, &new));
        parts.push(Part {
            number: Some(self.add(lines)),
            old,
            new,
        });
    }

    fn blocks(&mut self, task: Task, old: &[NewBlock], new: &[NewBlock]) {
        let key = |b: &NewBlock| (b.indent, source(b));
        let (x, y): (Vec<_>, Vec<_>) =
            (old.iter().map(key).collect(), new.iter().map(key).collect());
        let mut run = Vec::new();
        for step in diff::pair(&x, &y, |(_, text)| text) {
            if let Step::Edit(i, j) = step {
                let (a, b) = (&old[i], &new[j]);
                if x[i] == y[j] || (a.kind == b.kind && a.indent == b.indent && a.kind.is_text()) {
                    self.reshaped(std::mem::take(&mut run), old, new);
                    self.text(task, a.clone(), &Rich::of(a), &Rich::of(b));
                    continue;
                }
            }
            run.push(step);
        }
        self.reshaped(run, old, new);
    }

    /// Blocks that come, go, or become others. Only those that just come or go can be told apart.
    fn reshaped(&mut self, run: Vec<Step>, old: &[NewBlock], new: &[NewBlock]) {
        let alone = run.iter().all(|s| matches!(s, Step::Insert(_)))
            || run.iter().all(|s| matches!(s, Step::Remove(_)));
        let size = if alone { 1 } else { run.len().max(1) };
        for steps in run.chunks(size) {
            let (mut a, mut b) = (Vec::new(), Vec::new());
            for step in steps {
                match step {
                    Step::Remove(i) => a.push(old[*i].clone()),
                    Step::Insert(j) => b.push(new[*j].clone()),
                    Step::Edit(i, j) => {
                        a.push(old[*i].clone());
                        b.push(new[*j].clone());
                    }
                }
            }
            let text = |blocks: &[NewBlock]| {
                if blocks.is_empty() {
                    String::new()
                } else {
                    shown(blocks)
                }
            };
            let mut lines = Vec::new();
            for hunk in diff::compare(&text(&a), &text(&b)) {
                lines.extend(match hunk {
                    Hunk::Same(text) => lines_of(vec![(Tag::Same, text)]),
                    Hunk::Changed(pieces) => lines_of(pieces),
                });
            }
            let number = self.add(lines);
            self.units.push(Unit::Blocks {
                number,
                old: a,
                new: b,
            });
        }
    }

    /// The answer with only the suggestions that are `on`.
    pub fn chosen(&self, on: &[bool]) -> Rewrite {
        let is_on = |n: usize| on.get(n).copied().unwrap_or(false);
        if (0..self.list.len()).all(is_on) {
            return self.all.clone();
        }
        let (mut texts, mut blocks) = (Vec::new(), Vec::new());
        for unit in &self.units {
            match unit {
                Unit::Text { block, parts, gap } => {
                    let text = if parts.iter().any(|p| p.number.is_some_and(is_on)) {
                        assembled(parts, gap.as_deref(), is_on)
                    } else {
                        Rich::of(block)
                    };
                    let mut block = NewBlock::clone(block);
                    if block.kind.is_text() {
                        (block.text, block.spans) = (text.text.clone(), text.spans.clone());
                    }
                    blocks.push(block);
                    texts.push(text);
                }
                Unit::Blocks { number, old, new } => {
                    blocks.extend(if is_on(*number) { new } else { old }.iter().cloned());
                }
                Unit::Added { number, text } => {
                    if is_on(*number) {
                        texts.push(text.clone());
                    }
                }
            }
        }
        Rewrite(match self.all.0 {
            New::Texts(_) => New::Texts(texts),
            New::Blocks(_) => New::Blocks(blocks),
        })
    }

    /// The name of the button that accepts those that are `on`.
    pub fn accept_name(&self, on: &[bool]) -> String {
        let (n, all) = (on.iter().filter(|on| **on).count(), self.list.len());
        if all <= 1 {
            tr("Accept").to_owned()
        } else if n == all {
            tr("Accept all").to_owned()
        } else {
            format!("{} {n} {} {all}", tr("Accept"), tr("of"))
        }
    }
}

fn assembled(parts: &[Part], gap: Option<&str>, is_on: impl Fn(usize) -> bool) -> Rich {
    let mut out = Rich::default();
    for p in parts {
        let text = if p.number.is_some_and(&is_on) {
            &p.new
        } else {
            &p.old
        };
        if let Some(gap) = gap
            && !text.text.is_empty()
            && out.text.ends_with(|c: char| !c.is_whitespace())
        {
            out.push(&Rich {
                text: gap.to_owned(),
                spans: Vec::new(),
            });
        }
        out.push(text);
    }
    if gap.is_some() {
        out.without_end()
    } else {
        out
    }
}

/// The words of two texts, compared with their formatting. What changes has the number 0 for now.
fn compare_words(old: &Rich, new: &Rich) -> Vec<Part> {
    let (a, b) = (
        cut(old, &diff::words(&old.text)),
        cut(new, &diff::words(&new.text)),
    );
    // Words that follow each other are corrected together.
    let mut changes: Vec<Change> = Vec::new();
    for c in diff::diff(&a, &b) {
        match changes.last_mut() {
            Some(p)
                if a[p.old.end..c.old.start]
                    .iter()
                    .all(|w| w.text.chars().all(|c| c == ' ')) =>
            {
                p.old.end = c.old.end;
                p.new.end = c.new.end;
            }
            _ => changes.push(c),
        }
    }
    let join = |words: &[Rich]| {
        let mut out = Rich::default();
        words.iter().for_each(|w| out.push(w));
        out
    };
    let mut parts = Vec::new();
    let same = |words: &[Rich], parts: &mut Vec<Part>| {
        if !words.is_empty() {
            let text = join(words);
            parts.push(Part {
                number: None,
                old: text.clone(),
                new: text,
            });
        }
    };
    let mut at = 0;
    for c in changes {
        same(&a[at..c.old.start], &mut parts);
        at = c.old.end;
        parts.push(Part {
            number: Some(0),
            old: join(&a[c.old]),
            new: join(&b[c.new]),
        });
    }
    same(&a[at..], &mut parts);
    parts
}

/// Cuts a text where `pieces`, which are all of it, end; but never inside a formula, a note or a citation.
fn cut(text: &Rich, pieces: &[&str]) -> Vec<Rich> {
    let raw = text.spans.iter().filter(|s| s.mark == Mark::Raw);
    let mut whole: Vec<(usize, usize)> = raw.map(|s| (s.start, s.end)).collect();
    whole.extend(citations(&text.text.chars().collect::<Vec<_>>()));
    let whole = joined(whole);
    let mut out = Vec::new();
    let (mut from, mut at) = (0, 0);
    for p in pieces {
        at += char_len(p);
        if !whole.iter().any(|(a, z)| *a < at && at < *z) {
            out.push(Rich::slice(&text.text, &text.spans, from, at));
            from = at;
        }
    }
    out
}

/// A piece of text for people to read, with its formatting in Markdown.
fn show(text: &Rich) -> String {
    let bare = text.text.trim();
    if text.spans.is_empty() || bare.is_empty() {
        return text.text.clone();
    }
    let start = text.text.len() - text.text.trim_start().len();
    let (before, after) = (&text.text[..start], &text.text[start + bare.len()..]);
    let from = char_len(before);
    let inner = Rich::slice(&text.text, &text.spans, from, from + char_len(bare));
    let inner = markdown([&inner].into_iter());
    format!("{before}{}{after}", inner.trim_end_matches('\n'))
}

/// A block in Markdown, whatever its place.
fn source(b: &NewBlock) -> String {
    let mut b = b.clone();
    b.indent = 0;
    shown(&[b])
}

/// Pieces as the lines they make, without those that are blank.
fn lines_of(pieces: Pieces) -> Vec<Pieces> {
    let mut out = vec![Pieces::new()];
    for (tag, text) in pieces {
        for (i, part) in text.split('\n').enumerate() {
            if i > 0 {
                out.push(Pieces::new());
            }
            if let Some(line) = out.last_mut().filter(|_| !part.is_empty()) {
                line.push((tag, part.to_owned()));
            }
        }
    }
    out.retain(|l| {
        l.iter()
            .any(|(tag, t)| *tag != Tag::Same || !t.trim().is_empty())
    });
    out
}

/// The end of the text before a correction; `first`: nothing comes before it.
fn ending(text: &str, first: bool) -> String {
    let line = text.rsplit('\n').next().unwrap_or_default();
    let mut from = line.len();
    for w in diff::words(line).iter().rev() {
        if char_len(&line[from - w.len()..]) > AROUND {
            break;
        }
        from -= w.len();
    }
    let all = first && from == 0 && line.len() == text.len();
    format!("{}{}", if all { "" } else { "…" }, &line[from..])
}

/// The start of the text after a correction; `last`: nothing comes after it.
fn beginning(text: &str, last: bool) -> String {
    let line = text.split('\n').next().unwrap_or_default();
    let mut to = 0;
    for w in diff::words(line) {
        if char_len(&line[..to + w.len()]) > AROUND {
            break;
        }
        to += w.len();
    }
    let all = last && to == line.len() && line.len() == text.len();
    format!("{}{}", &line[..to], if all { "" } else { "…" })
}

impl Rich {
    fn of(b: &NewBlock) -> Rich {
        Rich {
            text: b.text.clone(),
            spans: b.spans.clone(),
        }
    }

    /// Without the blanks at its end.
    fn without_end(&self) -> Rich {
        let len = char_len(self.text.trim_end());
        Rich::slice(&self.text, &self.spans, 0, len)
    }
}
