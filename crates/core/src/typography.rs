//! French typography while typing: « » for straight quotes, no-break spaces before `: ; ! ?`, the
//! typographic apostrophe, `…` and dashes. Only what is typed changes, never text that is already there,
//! and nothing inside code, formulas, links, citations or addresses. Each change is an undo step of its
//! own, so Ctrl+Z gives back what was typed.

use crate::editor::Editor;
use crate::history::EditKind;
use crate::selection::{Pos, Selection};
use crate::spans::{self, Mark};
use crate::table::is_sep;

/// Before `:` and inside « ».
const NBSP: char = '\u{a0}';
/// Before `;`, `!` and `?`.
const NARROW: char = '\u{202f}';

/// What the user wants changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// `"mot"` → « mot », and “ ” inside « ».
    pub quotes: bool,
    /// No-break spaces before `: ; ! ?` and inside « ».
    pub spaces: bool,
    /// `l'arbre` → `l’arbre`.
    pub apostrophes: bool,
    /// `...` → `…`.
    pub ellipsis: bool,
    /// `--` → `–` and `---` → `—`.
    pub dashes: bool,
}

impl Options {
    pub const ALL: Options = Options {
        quotes: true,
        spaces: true,
        apostrophes: true,
        ellipsis: true,
        dashes: true,
    };
    pub const NONE: Options = Options {
        quotes: false,
        spaces: false,
        apostrophes: false,
        ellipsis: false,
        dashes: false,
    };
}

impl Default for Options {
    fn default() -> Self {
        Self::ALL
    }
}

/// The rules for one document: the user's options, in its language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Typography {
    options: Options,
    /// Canadian French puts no space before `;`, `!` and `?`.
    space_before_high: bool,
}

impl Default for Typography {
    /// Changes nothing.
    fn default() -> Self {
        Self {
            options: Options::NONE,
            space_before_high: false,
        }
    }
}

impl Typography {
    /// The rules for a document in the language `tag` (`fr`, `fr-CA`, `fr_FR`); none if it isn't French.
    pub fn new(tag: &str, options: Options) -> Self {
        let tag = tag.to_ascii_lowercase();
        let mut parts = tag.split(['-', '_', '.']);
        if parts.next() != Some("fr") {
            return Self::default();
        }
        Self {
            options,
            space_before_high: !parts.any(|p| p == "ca"),
        }
    }
}

/// `chars[start..end]` becomes `text`; `end` is never past the caret.
#[derive(Debug, PartialEq, Eq)]
struct Change {
    start: usize,
    end: usize,
    text: String,
}

fn change(start: usize, end: usize, text: impl Into<String>) -> Option<Change> {
    Some(Change {
        start,
        end,
        text: text.into(),
    })
}

/// What the char just typed, `chars[at - 1]`, changes. `from` is the start of the text (or table cell) it
/// is in; the caller has checked that it isn't part of something written as source.
fn typed(chars: &[char], from: usize, at: usize, rules: Typography) -> Option<Change> {
    let o = rules.options;
    let last = at - 1;
    // The char `n` places before the typed one.
    let back = |n: usize| last.checked_sub(n).filter(|i| *i >= from).map(|i| chars[i]);
    let prev = back(1);
    match chars[last] {
        '"' if o.quotes => quote(chars, from, last),
        '\'' if o.apostrophes && prev.is_some_and(char::is_alphabetic) => {
            change(last, at, '\u{2019}')
        }
        '.' if o.ellipsis && prev == Some('.') && back(2) == Some('.') && back(3) != Some('.') => {
            change(last - 2, at, '…')
        }
        ';' | '!' | '?' if o.spaces && rules.space_before_high => {
            space_before(chars, from, last, NARROW, true)
        }
        ':' if o.spaces => space_before(chars, from, last, NBSP, false),
        '»' if o.spaces => space_before(chars, from, last, NBSP, true),
        '«' if o.spaces => change(at, at, NBSP),
        // `![`: a picture, not an exclamation.
        '[' if o.spaces && prev == Some('!') && back(2) == Some(NARROW) => {
            change(last - 2, last - 1, ' ')
        }
        // « mot »: the space typed after « is there already.
        ' ' if o.spaces && prev == Some(NBSP) && back(2) == Some('«') => change(last, at, ""),
        ' ' => before_blank(chars, from, last, rules),
        c if c.is_ascii_digit() && o.dashes => {
            // Ranges: `12--15`.
            let range = prev == Some('-')
                && back(2) == Some('-')
                && back(3).is_some_and(|c| c.is_ascii_digit());
            (range && !is_code_like(run(chars, from, last))).then_some(Change {
                start: last - 2,
                end: last,
                text: '–'.into(),
            })
        }
        _ => None,
    }
}

/// What is known only once the word is over, before the blank (or the end) at `end`: `mot:` isn't the
/// start of an address or a time, `--` isn't the start of an option.
fn before_blank(chars: &[char], from: usize, end: usize, rules: Typography) -> Option<Change> {
    let o = rules.options;
    let last = end.checked_sub(1).filter(|i| *i >= from)?;
    match chars[last] {
        ':' if o.spaces => space_before(chars, from, last, NBSP, true),
        '-' if o.dashes => {
            let dashes = run(chars, from, end);
            match dashes.len() {
                _ if dashes.iter().any(|c| *c != '-') => None,
                2 => change(end - 2, end, '–'),
                3 => change(end - 3, end, '—'),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Makes the space before the sign at `at` a `space`; when there is none and `insert`, puts one after a word.
fn space_before(
    chars: &[char],
    from: usize,
    at: usize,
    space: char,
    insert: bool,
) -> Option<Change> {
    let i = at.checked_sub(1).filter(|i| *i >= from)?;
    let before = chars[i];
    if before == ' ' {
        let after_text = i > from && !chars[i - 1].is_whitespace();
        return if after_text {
            change(i, at, space)
        } else {
            None
        };
    }
    let ends_word = before.is_alphanumeric()
        || matches!(before, ')' | ']' | '»' | '”' | '’' | '…' | '%' | '€' | '°');
    (insert && ends_word && !is_code_like(run(chars, from, at))).then_some(Change {
        start: at,
        end: at,
        text: space.into(),
    })
}

/// A straight quote at `at`: opens after a blank or an opening sign, closes the last quote opened otherwise.
fn quote(chars: &[char], from: usize, at: usize) -> Option<Change> {
    let mut open = Vec::new();
    for c in &chars[from..at] {
        match c {
            '«' | '“' => open.push(*c),
            '»' if open.last() == Some(&'«') => drop(open.pop()),
            '”' if open.last() == Some(&'“') => drop(open.pop()),
            _ => {}
        }
    }
    let prev = at.checked_sub(1).filter(|i| *i >= from).map(|i| chars[i]);
    let opens = prev.is_none_or(|c| {
        c.is_whitespace() || matches!(c, '(' | '[' | '«' | '“' | '’' | '\'' | '—' | '–' | '/')
    });
    let text = match (opens, open.last()) {
        (true, None) => "«\u{a0}",
        (true, Some(_)) => "“",
        (false, Some('“')) => "”",
        (false, Some(_)) => "\u{a0}»",
        // Inches, or a quote opened in another paragraph.
        (false, None) => return None,
    };
    change(at, at + 1, text)
}

/// The run without blanks that ends at `end`.
fn run(chars: &[char], from: usize, end: usize) -> &[char] {
    let blank = |c: &char| c.is_whitespace() || is_sep(*c);
    let start = chars[from..end].iter().rposition(blank);
    &chars[start.map_or(from, |i| from + i + 1)..end]
}

/// Whether a run is an address, a path, an entity or a piece of code rather than a word.
fn is_code_like(run: &[char]) -> bool {
    run.iter()
        .any(|c| matches!(c, '/' | '\\' | '@' | '&' | '=' | '#' | '_'))
        || run.starts_with(&['w', 'w', 'w', '.'])
}

/// Whether `chars[at]` is inside source still being typed: a formula, code, a link, a citation, attributes
/// or a tag that was opened in `chars[from..at]` and isn't closed yet. `source` tells the chars that
/// already are source.
fn in_source(chars: &[char], from: usize, at: usize, source: impl Fn(usize) -> bool) -> bool {
    let find = |start: usize, c: char| (start..at).find(|&i| chars[i] == c);
    let mut i = from;
    while i < at {
        let next = (i + 1 < at).then(|| chars[i + 1]);
        let close = match chars[i] {
            _ if source(i) => Some(i),
            '\\' => Some(i + 1),
            '`' => find(i + 1, '`'),
            '$' if next.is_some_and(|c| !c.is_whitespace()) || i + 1 == at => {
                let word_before = i > from && chars[i - 1].is_alphanumeric();
                if word_before {
                    Some(i)
                } else {
                    find(i + 1, '$')
                }
            }
            '[' if next == Some('[') => find(i + 2, ']'),
            '[' => match find(i + 1, ']') {
                Some(end) if end + 1 < at && chars[end + 1] == '(' => find(end + 1, ')'),
                Some(end) => Some(end),
                None => {
                    let inside = &chars[i + 1..at];
                    let source = inside.contains(&'@') || inside.first() == Some(&'^');
                    (!source).then_some(i)
                }
            },
            '{' if next.is_some_and(|c| matches!(c, '#' | '.')) => find(i + 1, '}'),
            '<' if next.is_some_and(|c| c.is_alphabetic() || matches!(c, '/' | '!')) => {
                find(i + 1, '>')
            }
            _ => Some(i),
        };
        match close {
            Some(end) => i = end + 1,
            None => return true,
        }
    }
    false
}

impl Editor {
    /// Sets the typography rules typing follows; by default, none.
    pub fn set_typography(&mut self, rules: Typography) {
        self.typography = rules;
    }

    /// Applies the rules to the char just typed.
    pub(crate) fn typeset_typed(&mut self, now: f64) {
        self.typeset(now, typed);
    }

    /// Applies the rules to a line that Enter is about to end.
    pub(crate) fn typeset_line_end(&mut self, now: f64) {
        self.typeset(now, before_blank);
    }

    fn typeset(
        &mut self,
        now: f64,
        rule: impl Fn(&[char], usize, usize, Typography) -> Option<Change>,
    ) {
        if self.typography.options == Options::NONE || !self.sel.is_caret() {
            return;
        }
        let pos = self.sel.head;
        let from = self.cell_bounds(pos).0;
        let Some(b) = self.doc.get(pos.block) else {
            return;
        };
        if !b.kind.is_text() || pos.offset <= from {
            return;
        }
        let chars: Vec<char> = b.text.chars().collect();
        let Some(c) = rule(&chars, from, pos.offset, self.typography) else {
            return;
        };
        let source = |i: usize| {
            b.spans
                .iter()
                .any(|s| matches!(s.mark, Mark::Raw | Mark::Code) && s.start <= i && i < s.end)
        };
        let last = pos.offset - 1;
        if source(last) || in_source(&chars, from, last, source) {
            return;
        }
        let marks = spans::marks_at(&b.spans, last);
        // A step of its own, which the typing that follows joins.
        self.break_burst();
        self.edit(EditKind::Typing, now, |ed| {
            // Before deleting, so a mark that covers only this text isn't lost.
            let added = ed.insert_plain(pos.block, c.end, &c.text, &marks)?;
            ed.delete_text(pos.block, c.start, c.end)?;
            let caret = pos.offset + added - (c.end - c.start);
            Ok(Selection::caret(Pos::new(pos.block, caret)))
        });
    }
}
