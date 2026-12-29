//! Typography while typing. In every language: the quotes of that language (or of the user's choice) for
//! straight ones, the typographic apostrophe, and arrows for `->` and the like. In French also no-break spaces
//! before `: ; ! ?`, `…` and dashes. Only what is typed changes, never text that is already there, and
//! nothing inside code, formulas, links, citations or addresses. Each change is an undo step of its own,
//! so Ctrl+Z gives back what was typed.

use crate::editor::Editor;
use crate::history::EditKind;
use crate::selection::{Pos, Selection};
use crate::spans::{self, Mark};
use crate::table::is_sep;

/// Before `:` and inside « ».
const NBSP: char = '\u{a0}';
/// Before `;`, `!` and `?`.
const NARROW: char = '\u{202f}';

/// The signs around a quotation, and around one inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuoteStyle {
    /// “ ” and ‘ ’.
    English,
    /// « » with no-break spaces inside, and “ ”.
    French,
    /// «» without spaces, and “ ”: Spanish, Italian, European Portuguese…
    Angles,
    /// «» and „ “: Russian, Ukrainian.
    Russian,
    /// «» and ‹ ›.
    Swiss,
    /// „ “ and ‚ ‘: also Czech, Croatian, Bulgarian…
    German,
    /// „ ” and « »: also Romanian.
    Polish,
    /// „ ” and » «.
    Hungarian,
    /// ” ” and ’ ’: also Finnish.
    Swedish,
    /// » « and › ‹: many German and Danish books.
    Inward,
}

impl QuoteStyle {
    pub const ALL: [QuoteStyle; 10] = [
        QuoteStyle::English,
        QuoteStyle::French,
        QuoteStyle::Angles,
        QuoteStyle::Russian,
        QuoteStyle::Swiss,
        QuoteStyle::German,
        QuoteStyle::Polish,
        QuoteStyle::Hungarian,
        QuoteStyle::Swedish,
        QuoteStyle::Inward,
    ];

    /// The name in the preferences.
    pub fn key(self) -> &'static str {
        match self {
            QuoteStyle::English => "english",
            QuoteStyle::French => "french",
            QuoteStyle::Angles => "angles",
            QuoteStyle::Russian => "russian",
            QuoteStyle::Swiss => "swiss",
            QuoteStyle::German => "german",
            QuoteStyle::Polish => "polish",
            QuoteStyle::Hungarian => "hungarian",
            QuoteStyle::Swedish => "swedish",
            QuoteStyle::Inward => "inward",
        }
    }

    /// The signs themselves, to choose from: “…” ‘…’.
    pub fn sample(self) -> String {
        let ((a, b), (c, d)) = self.pairs();
        let space = self.space();
        format!("{a}{space}…{space}{b}  {c}…{d}")
    }

    /// The outer signs, then the inner ones.
    fn pairs(self) -> ((char, char), (char, char)) {
        match self {
            QuoteStyle::English => (('“', '”'), ('‘', '’')),
            QuoteStyle::French | QuoteStyle::Angles => (('«', '»'), ('“', '”')),
            QuoteStyle::Russian => (('«', '»'), ('„', '“')),
            QuoteStyle::Swiss => (('«', '»'), ('‹', '›')),
            QuoteStyle::German => (('„', '“'), ('‚', '‘')),
            QuoteStyle::Polish => (('„', '”'), ('«', '»')),
            QuoteStyle::Hungarian => (('„', '”'), ('»', '«')),
            QuoteStyle::Swedish => (('”', '”'), ('’', '’')),
            QuoteStyle::Inward => (('»', '«'), ('›', '‹')),
        }
    }

    /// What goes inside the outer signs.
    fn space(self) -> &'static str {
        match self {
            QuoteStyle::French => "\u{a0}",
            _ => "",
        }
    }

    /// The usual style of a language, from the parts of its tag in lower case.
    fn of(language: &str, region: impl Fn(&str) -> bool) -> Self {
        match language {
            "fr" => QuoteStyle::French,
            "de" | "it" if region("ch") => QuoteStyle::Swiss,
            "de" | "cs" | "sk" | "sl" | "hr" | "bs" | "sr" | "bg" | "mk" | "is" | "lt" | "et" => {
                QuoteStyle::German
            }
            "pt" if region("pt") => QuoteStyle::Angles,
            "es" | "it" | "ca" | "gl" | "eu" | "oc" | "el" | "nb" | "nn" | "no" | "hy" => {
                QuoteStyle::Angles
            }
            "ru" | "uk" | "be" => QuoteStyle::Russian,
            "pl" | "ro" => QuoteStyle::Polish,
            "hu" => QuoteStyle::Hungarian,
            "sv" | "fi" => QuoteStyle::Swedish,
            _ => QuoteStyle::English,
        }
    }
}

/// What the user wants changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// `"word"` → “word”, in the style of the language.
    pub quotes: bool,
    /// The same quotes in every document, whatever its language.
    pub style: Option<QuoteStyle>,
    /// In French: no-break spaces before `: ; ! ?` and inside « ».
    pub spaces: bool,
    /// `l'arbre` → `l’arbre`.
    pub apostrophes: bool,
    /// In French: `...` → `…`.
    pub ellipsis: bool,
    /// In French: `--` → `–` and `---` → `—`.
    pub dashes: bool,
    /// `->` → `→`, `<-` → `←`, `<->` → `↔`, `=>` → `⇒` and `<=>` → `⇔`.
    pub arrows: bool,
}

impl Options {
    pub const ALL: Options = Options {
        quotes: true,
        style: None,
        spaces: true,
        apostrophes: true,
        ellipsis: true,
        dashes: true,
        arrows: true,
    };
    pub const NONE: Options = Options {
        quotes: false,
        style: None,
        spaces: false,
        apostrophes: false,
        ellipsis: false,
        dashes: false,
        arrows: false,
    };
}

impl Default for Options {
    /// Everything but the arrows.
    fn default() -> Self {
        Self {
            arrows: false,
            ..Self::ALL
        }
    }
}

/// The rules for one document: the user's options, in its language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Typography {
    options: Options,
    style: QuoteStyle,
    /// Canadian French puts no space before `;`, `!` and `?`.
    space_before_high: bool,
}

impl Default for Typography {
    /// Changes nothing.
    fn default() -> Self {
        Self {
            options: Options::NONE,
            style: QuoteStyle::English,
            space_before_high: false,
        }
    }
}

impl Typography {
    /// The rules for a document in the language `tag` (`fr`, `fr-CA`, `fr_FR`).
    pub fn new(tag: &str, mut options: Options) -> Self {
        let tag = tag.to_ascii_lowercase();
        let mut parts = tag.split(['-', '_', '.']);
        let language = parts.next().unwrap_or_default();
        let region = |r: &str| parts.clone().any(|p| p == r);
        if language != "fr" {
            options.spaces = false;
            options.ellipsis = false;
            options.dashes = false;
        }
        let usual = QuoteStyle::of(language, region);
        Self {
            options,
            style: options.style.unwrap_or(usual),
            space_before_high: !region("ca"),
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
        '"' if o.quotes => quote(chars, from, last, rules.style),
        '\'' => single(chars, from, last, rules),
        '>' if o.arrows => arrow(chars, from, last),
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
    if let Some(at) = elision(chars, from, end).filter(|_| o.apostrophes) {
        return change(at, at + 1, '’');
    }
    match chars[last] {
        ':' if o.spaces => space_before(chars, from, last, NBSP, true),
        // Only on its own: `a<-1` compares.
        '-' if o.arrows && run(chars, from, end) == ['<', '-'] => change(end - 2, end, '←'),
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

/// Whether a quote at `at` opens: it is after a blank or an opening sign.
fn opens(chars: &[char], from: usize, at: usize, style: QuoteStyle) -> bool {
    let Some(prev) = at.checked_sub(1).filter(|i| *i >= from).map(|i| chars[i]) else {
        return true;
    };
    let (outer, inner) = style.pairs();
    let opening = |(open, close): (char, char)| prev == open && open != close;
    prev.is_whitespace()
        || is_sep(prev)
        || matches!(prev, '(' | '[' | '—' | '–' | '/')
        || opening(outer)
        || opening(inner)
        // l'"arbre", unless the sign may also close a quote.
        || (matches!(prev, '’' | '\'') && inner.1 != '’')
}

/// The closing signs that the quotes opened in `chars[from..at]` wait for, the last one opened at the end.
fn awaited(chars: &[char], from: usize, at: usize, style: QuoteStyle) -> Vec<char> {
    let (outer, inner) = style.pairs();
    let mut open: Vec<char> = Vec::new();
    for i in from..at {
        let c = chars[i];
        // In a word, ’ is an apostrophe.
        let in_word = c == '’'
            && i > from
            && chars[i - 1].is_alphanumeric()
            && i + 1 < at
            && chars[i + 1].is_alphanumeric();
        if in_word {
            continue;
        }
        let twin = |(o, c): (char, char)| o == c;
        if open.last() == Some(&c) && !(twin(outer) && opens(chars, from, i, style)) {
            open.pop();
        } else if c == outer.0 && (!twin(outer) || opens(chars, from, i, style)) {
            open.push(outer.1);
        } else if c == inner.0
            && (!twin(inner) || (!open.is_empty() && opens(chars, from, i, style)))
        {
            open.push(inner.1);
        }
    }
    open
}

/// A straight quote at `at`: opens a quotation, or closes the last one opened.
fn quote(chars: &[char], from: usize, at: usize, style: QuoteStyle) -> Option<Change> {
    let (outer, inner) = style.pairs();
    let space = style.space();
    let last = awaited(chars, from, at, style).pop();
    let text = match (opens(chars, from, at, style), last) {
        (true, Some(c)) if c == outer.1 => inner.0.to_string(),
        (true, _) => format!("{}{space}", outer.0),
        (false, Some(c)) if c == outer.1 => format!("{space}{c}"),
        (false, Some(c)) => c.to_string(),
        // Inches, or a quote opened in another paragraph.
        (false, None) => return None,
    };
    change(at, at + 1, text)
}

/// A straight single quote at `at`: an apostrophe after a letter, and ‘ ’ around words where those are the
/// inner quotes. In other styles, `'word'` stays as it is: only what follows would tell its end from an
/// apostrophe.
fn single(chars: &[char], from: usize, at: usize, rules: Typography) -> Option<Change> {
    let (o, style) = (rules.options, rules.style);
    let pairs = style.pairs().1 == ('‘', '’');
    if opens(chars, from, at, style) && !(at > from && matches!(chars[at - 1], '’' | '\'')) {
        return (o.quotes && pairs)
            .then(|| change(at, at + 1, '‘'))
            .flatten();
    }
    let after_letter = at > from && chars[at - 1].is_alphabetic();
    let closes = o.quotes && pairs && awaited(chars, from, at, style).last() == Some(&'’');
    let straight = (from..at).rfind(|&i| chars[i] == '\'');
    let opened = straight.is_some_and(|i| opens(chars, from, i, style));
    (closes || (o.apostrophes && after_letter && !opened))
        .then(|| change(at, at + 1, '’'))
        .flatten()
}

/// The ‘ of the word that ends at `end`, when it stands for letters left out: ‘tis, ‘90s, and in Dutch ‘s
/// and ‘t. It can't be told from a quote before the word is there.
fn elision(chars: &[char], from: usize, end: usize) -> Option<usize> {
    let word = run(chars, from, end);
    let rest: String = word.strip_prefix(&['‘'])?.iter().collect();
    let rest = rest.to_lowercase();
    // A quoted word has its closing sign; only rock ’n’ roll has two apostrophes.
    let rest = match rest.trim_end_matches(['.', ',', ';', ':', '!', '?', ')']) {
        "n’" => "n",
        rest => rest,
    };
    let digits = rest.strip_suffix('s').unwrap_or(rest);
    let decade = digits.len() == 2 && digits.chars().all(|c| c.is_ascii_digit());
    let short = ["s", "t", "n", "k", "m", "tis", "twas", "em", "til", "cause"];
    (decade || short.contains(&rest)).then_some(end - word.len())
}

/// The arrow that the `>` at `at` ends. Longer runs (`-->`, `==>`) stay.
fn arrow(chars: &[char], from: usize, at: usize) -> Option<Change> {
    let back = |n: usize| at.checked_sub(n).filter(|i| *i >= from).map(|i| chars[i]);
    let line = back(1)?;
    let (one, both) = match line {
        '-' => ('→', '↔'),
        '=' => ('⇒', '⇔'),
        _ => return None,
    };
    match back(2) {
        Some('<') if !matches!(back(3), Some('<' | '-' | '=')) => change(at - 2, at + 1, both),
        Some('<' | '-' | '=' | '–' | '—') => None,
        _ => change(at - 1, at + 1, one),
    }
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
