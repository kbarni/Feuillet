//! Citations in the text, in Pandoc's syntax: `[see @a, p. 4; @b]` (prefix, locator, several items),
//! `[-@a]` (year only) and `@a` (in prose). Code, links and other raw source are never read as citations,
//! nor are the labels of figures, tables, equations and sections (`@fig:x`). What a citation shows
//! depends on the bibliography, which this crate doesn't read.

use crate::editor::Editor;
use crate::inline::{self, Token};
use crate::selection::Pos;
use crate::spans::{Mark, Span};

/// One cited work in a group.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Item {
    pub key: String,
    /// The words before it.
    pub prefix: String,
    /// What follows the key, as written: a locator (`, p. 4`) or other words.
    pub rest: String,
    pub year_only: bool,
}

/// A citation found in a block: chars `start..end`, its items, and whether it was in brackets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub start: usize,
    pub end: usize,
    pub items: Vec<Item>,
    pub bracketed: bool,
}

/// The citations in a block's text, outside code and raw source.
pub fn find(text: &str, spans: &[Span]) -> Vec<Found> {
    if !text.contains('@') {
        return Vec::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let shielded = |a: usize, b: usize| {
        spans.iter().any(|s| {
            matches!(s.mark, Mark::Code | Mark::Raw | Mark::Link(_)) && s.start < b && a < s.end
        })
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let close = (c == '[')
            .then(|| (i + 1..chars.len()).find(|&j| chars[j] == ']' || chars[j] == '['))
            .flatten()
            .filter(|&j| chars[j] == ']');
        // The text of a link or a reference (`[…](…)`, `[…][…]`) is not a citation.
        if let Some(close) = close
            && matches!(chars.get(close + 1), Some('(' | '['))
        {
            i = close + 1;
            continue;
        }
        if let Some(close) = close
            && !shielded(i, close + 1)
        {
            let inner: String = chars[i + 1..close].iter().collect();
            if let Some(items) = group(&inner) {
                out.push(Found {
                    start: i,
                    end: close + 1,
                    items,
                    bracketed: true,
                });
                i = close + 1;
                continue;
            }
        }
        if c == '@'
            && i.checked_sub(1).is_none_or(|p| !chars[p].is_alphanumeric())
            && let Some((key, len)) = key(&chars[i + 1..])
            && !is_crossref(&key)
            && !shielded(i, i + 1 + len)
        {
            out.push(Found {
                start: i,
                end: i + 1 + len,
                items: vec![Item {
                    key,
                    ..Item::default()
                }],
                bracketed: false,
            });
            i += 1 + len;
            continue;
        }
        i += 1;
    }
    out
}

/// The items of a bracketed citation group (`see @a, p. 4; -@b`), when every part cites a key.
fn group(inner: &str) -> Option<Vec<Item>> {
    inner
        .split(';')
        .map(|part| item(part).filter(|it| !is_crossref(&it.key)))
        .collect()
}

/// A pandoc-crossref label (`@fig:x`, `@tbl:x`, `@eq:x`, `@sec:x`, `@lst:x`): not a citation.
fn is_crossref(key: &str) -> bool {
    ["fig:", "tbl:", "eq:", "sec:", "lst:"]
        .iter()
        .any(|p| key.starts_with(p))
}

fn item(part: &str) -> Option<Item> {
    let chars: Vec<char> = part.chars().collect();
    let at = (0..chars.len()).find(|&i| {
        chars[i] == '@'
            && i.checked_sub(1)
                .is_none_or(|p| matches!(chars[p], ' ' | '-' | '\t'))
    })?;
    let (key, len) = key(&chars[at + 1..])?;
    let year_only = at > 0 && chars[at - 1] == '-';
    let prefix_end = if year_only { at - 1 } else { at };
    let prefix: String = chars[..prefix_end].iter().collect();
    let rest: String = chars[at + 1 + len..].iter().collect();
    Some(Item {
        key,
        prefix: prefix.trim().to_owned(),
        rest,
        year_only,
    })
}

/// A citation key after `@`: `@{any key}`, or letters, digits and `_` with inner punctuation. Returns
/// the key and how many chars it takes.
fn key(chars: &[char]) -> Option<(String, usize)> {
    if chars.first() == Some(&'{') {
        let close = chars.iter().position(|&c| c == '}')?;
        let key: String = chars[1..close].iter().collect();
        return (!key.trim().is_empty()).then(|| (key.trim().to_owned(), close + 1));
    }
    let word = |c: char| c.is_alphanumeric() || c == '_';
    if !chars.first().is_some_and(|&c| word(c)) {
        return None;
    }
    let mut len = chars
        .iter()
        .position(|&c| !(word(c) || ":.#$%&-+?<>~/".contains(c)))
        .unwrap_or(chars.len());
    // Punctuation ends a key only when a word char follows it.
    while len > 0 && !word(chars[len - 1]) {
        len -= 1;
    }
    Some((chars[..len].iter().collect(), len))
}

/// `@key` as it is written in a citation: in braces when it couldn't be read back otherwise.
pub fn written(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    match key(&chars) {
        Some((k, len)) if len == chars.len() && k == name && !name.starts_with('{') => {
            format!("@{name}")
        }
        _ => format!("@{{{name}}}"),
    }
}

/// The source to write for a citation of `name` at `at`, where the `@` is typed: with the bracket that
/// closes its group when that isn't written yet.
pub fn completed(before: &str, after: &str, name: &str) -> String {
    // A cell of a table ends its text.
    let after = after.split(char::is_control).next().unwrap_or_default();
    let opened = in_brackets(before);
    let closed = after
        .find(['[', ']'])
        .is_some_and(|i| after[i..].starts_with(']'));
    let end = if opened && !closed { "]" } else { "" };
    format!("{}{end}", written(name))
}

/// Whether a citation being typed at `before`'s end is in brackets.
pub fn in_brackets(before: &str) -> bool {
    before
        .rfind(|c: char| "[]".contains(c) || c.is_control())
        .is_some_and(|i| before[i..].starts_with('['))
}

impl Editor {
    /// Starts a citation at the caret, for a list of works to complete: `[@`, or one more work in the
    /// citation the caret is in. Returns false where none can go (code, a formula block).
    pub fn begin_citation(&mut self, now: f64) -> bool {
        let head = self.selection().head;
        let Some(b) = self.doc().get(head.block).filter(|b| b.kind.is_text()) else {
            return false;
        };
        let chars: Vec<char> = b.text.chars().collect();
        let at = head.offset.min(chars.len());
        let inside = inline::tokens(b)
            .into_iter()
            .find(|f| f.start < at && at < f.end);
        let in_code = b
            .spans
            .iter()
            .any(|s| matches!(s.mark, Mark::Code | Mark::Link(_)) && s.start < at && at < s.end);
        if in_code {
            return false;
        }
        let (at, source) = match inside {
            Some(f) if matches!(f.token, Token::Cite { .. }) && chars[f.start] == '[' => {
                (f.end - 1, "; @")
            }
            other => {
                let at = other.map_or(at, |f| f.end);
                let word = at > 0 && chars[at - 1].is_alphanumeric();
                (at, if word { " [@" } else { "[@" })
            }
        };
        let at = Pos::new(head.block, at);
        self.complete_typed(at, at, source, false, now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_written_so_that_they_are_read_back() {
        for name in ["smith2020", "doe:2019", "odd key", "müller_1", "end."] {
            let found = find(&format!("[{}]", written(name)), &[]);
            assert_eq!(found[0].items[0].key, name);
        }
    }

    #[test]
    fn a_group_is_closed_once() {
        assert_eq!(completed("Vu [", " et", "a"), "@a]");
        assert_eq!(completed("Vu [@b; ", "] et", "a"), "@a");
        assert_eq!(completed("Vu [x] ", "", "a"), "@a");
    }
}
