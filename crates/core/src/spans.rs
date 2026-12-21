//! Inline formatting: marks over char ranges of a block's text.
//!
//! A block's spans are always kept *normalized*: no empty spans, spans of the same mark never overlap or
//! touch (they are merged), sorted by start then mark. Every function here returns normalized spans, so
//! two documents with the same formatting have equal span lists, which is what makes undo exact.

/// An inline mark.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Mark {
    Bold,
    Italic,
    Underline,
    Strike,
    Code,
    Highlight,
    Link(String),
    /// Markdown source kept verbatim (an image, inline HTML, a footnote reference…) because the editor
    /// can't represent it yet. Written back unchanged.
    Raw,
}

impl Mark {
    /// Whether typing right after the mark continues it. Bold or italic does; a link, inline code or raw
    /// source doesn't, so you can type your way out of it.
    pub fn inclusive(&self) -> bool {
        !matches!(self, Mark::Code | Mark::Link(_) | Mark::Raw)
    }
}

/// A mark over the chars `start..end` of a block's text.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub mark: Mark,
}

impl Span {
    pub fn new(start: usize, end: usize, mark: Mark) -> Self {
        Self { start, end, mark }
    }
}

/// Puts spans in normal form (see the module docs).
pub fn normalize(spans: &mut Vec<Span>) {
    spans.retain(|s| s.start < s.end);
    spans.sort_by(|a, b| (&a.mark, a.start, a.end).cmp(&(&b.mark, b.start, b.end)));
    let mut out: Vec<Span> = Vec::with_capacity(spans.len());
    for s in spans.drain(..) {
        match out.last_mut() {
            Some(last) if last.mark == s.mark && s.start <= last.end => {
                last.end = last.end.max(s.end)
            }
            _ => out.push(s),
        }
    }
    // Links can't nest or overlap: the first one wins, later ones are trimmed to start after it.
    out.sort_by(|a, b| (a.start, &a.mark, a.end).cmp(&(b.start, &b.mark, b.end)));
    let mut link_end = 0;
    for s in out.iter_mut().filter(|s| matches!(s.mark, Mark::Link(_))) {
        s.start = s.start.max(link_end);
        s.end = s.end.max(s.start);
        link_end = link_end.max(s.end);
    }
    out.retain(|s| s.start < s.end);
    out.sort_by(|a, b| (a.start, &a.mark, a.end).cmp(&(b.start, &b.mark, b.end)));
    *spans = out;
}

/// Marks covering the char at `offset`.
pub fn marks_at(spans: &[Span], offset: usize) -> Vec<Mark> {
    spans
        .iter()
        .filter(|s| s.start <= offset && offset < s.end)
        .map(|s| s.mark.clone())
        .collect()
}

/// The marks text typed at `offset` should get: the inclusive marks of the char before it, or at the
/// start of the block, those of the first char.
pub fn marks_for_typing(spans: &[Span], offset: usize) -> Vec<Mark> {
    let probe = offset.saturating_sub(1);
    marks_at(spans, probe)
        .into_iter()
        .filter(|m| {
            m.inclusive()
                || spans
                    .iter()
                    .any(|s| &s.mark == m && s.start < offset && offset < s.end)
        })
        .collect()
}

/// The spans within `from..to`, clipped and made relative to `from`.
pub fn extract(spans: &[Span], from: usize, to: usize) -> Vec<Span> {
    let mut out: Vec<Span> = spans
        .iter()
        .filter(|s| s.start < to && s.end > from)
        .map(|s| {
            Span::new(
                s.start.max(from) - from,
                s.end.min(to) - from,
                s.mark.clone(),
            )
        })
        .collect();
    normalize(&mut out);
    out
}

/// Spans after inserting `len` chars at `at`. The inserted text gets exactly `inserted` (relative to
/// `at`); spans around the insertion point are split, not stretched over it.
pub fn after_insert(spans: &[Span], at: usize, len: usize, inserted: &[Span]) -> Vec<Span> {
    let mut out = Vec::with_capacity(spans.len() + inserted.len() + 1);
    for s in spans {
        if s.end <= at {
            out.push(s.clone());
        } else if s.start >= at {
            out.push(Span::new(s.start + len, s.end + len, s.mark.clone()));
        } else {
            out.push(Span::new(s.start, at, s.mark.clone()));
            out.push(Span::new(at + len, s.end + len, s.mark.clone()));
        }
    }
    out.extend(
        inserted
            .iter()
            .map(|s| Span::new(s.start + at, s.end + at, s.mark.clone())),
    );
    normalize(&mut out);
    out
}

/// Spans after deleting the chars `from..to`.
pub fn after_delete(spans: &[Span], from: usize, to: usize) -> Vec<Span> {
    let n = to - from;
    let shift = |x: usize| {
        if x <= from {
            x
        } else if x >= to {
            x - n
        } else {
            from
        }
    };
    let mut out: Vec<Span> = spans
        .iter()
        .map(|s| Span::new(shift(s.start), shift(s.end), s.mark.clone()))
        .collect();
    normalize(&mut out);
    out
}

/// Splits spans at `at`: those of the text before, and those of the text after (relative to `at`).
pub fn split(spans: &[Span], at: usize) -> (Vec<Span>, Vec<Span>) {
    (extract(spans, 0, at), extract(spans, at, usize::MAX))
}

/// Spans of text `a` (of `a_len` chars) followed by text `b`.
pub fn concat(a: &[Span], a_len: usize, b: &[Span]) -> Vec<Span> {
    let mut out = a.to_vec();
    out.extend(
        b.iter()
            .map(|s| Span::new(s.start + a_len, s.end + a_len, s.mark.clone())),
    );
    normalize(&mut out);
    out
}

/// Whether every char of `from..to` has `mark` (false for an empty range).
pub fn covers(spans: &[Span], from: usize, to: usize, mark: &Mark) -> bool {
    if from >= to {
        return false;
    }
    let mut pos = from;
    for s in spans.iter().filter(|s| &s.mark == mark) {
        if s.start <= pos && s.end > pos {
            pos = s.end;
        }
        if pos >= to {
            return true;
        }
    }
    pos >= to
}

/// Spans with `mark` added to (`on`) or removed from (`!on`) the chars `from..to`.
pub fn with_mark(spans: &[Span], from: usize, to: usize, mark: &Mark, on: bool) -> Vec<Span> {
    let mut out = Vec::with_capacity(spans.len() + 2);
    for s in spans {
        // Links don't nest: a new link replaces any link on the range.
        let same_kind =
            &s.mark == mark || (matches!(mark, Mark::Link(_)) && matches!(s.mark, Mark::Link(_)));
        if !same_kind || s.end <= from || s.start >= to {
            out.push(s.clone());
            continue;
        }
        if s.start < from {
            out.push(Span::new(s.start, from, s.mark.clone()));
        }
        if s.end > to {
            out.push(Span::new(to, s.end, s.mark.clone()));
        }
    }
    if on {
        out.push(Span::new(from, to, mark.clone()));
    }
    normalize(&mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(s: usize, e: usize) -> Span {
        Span::new(s, e, Mark::Bold)
    }

    #[test]
    fn touching_spans_of_one_mark_merge() {
        let mut v = vec![b(3, 5), b(0, 3), Span::new(1, 2, Mark::Italic)];
        normalize(&mut v);
        assert_eq!(v, vec![b(0, 5), Span::new(1, 2, Mark::Italic)]);
    }

    #[test]
    fn deleting_then_reinserting_restores_spans() {
        let spans = vec![b(0, 4), Span::new(2, 8, Mark::Italic)];
        let cut = extract(&spans, 3, 6);
        let after = after_delete(&spans, 3, 6);
        assert_eq!(after_insert(&after, 3, 3, &cut), spans);
    }

    #[test]
    fn split_then_concat_is_identity() {
        let spans = vec![b(1, 7), Span::new(3, 4, Mark::Code)];
        let (h, t) = split(&spans, 4);
        assert_eq!(concat(&h, 4, &t), spans);
    }

    #[test]
    fn typing_after_bold_continues_it_but_not_after_a_link() {
        let spans = vec![b(0, 3), Span::new(4, 6, Mark::Link("u".into()))];
        assert_eq!(marks_for_typing(&spans, 3), vec![Mark::Bold]);
        assert!(marks_for_typing(&spans, 6).is_empty());
        assert_eq!(marks_for_typing(&spans, 5), vec![Mark::Link("u".into())]);
    }

    #[test]
    fn removing_a_mark_from_the_middle_splits_it() {
        let spans = vec![b(0, 10)];
        assert_eq!(
            with_mark(&spans, 3, 5, &Mark::Bold, false),
            vec![b(0, 3), b(5, 10)]
        );
        assert!(covers(&[b(0, 3), b(3, 6)], 1, 6, &Mark::Bold));
    }
}
