//! The words of a block worth checking: not code, formulas, references, addresses, acronyms or anything
//! with a digit in it. Offsets are in chars, like everything in the model.

use feuillet_core::table::is_sep;
use feuillet_core::{Block, Mark, inline};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// A word at the chars `start..end` of its block, as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

pub fn words(block: &Block) -> Vec<Word> {
    if !block.kind.is_text() {
        return Vec::new();
    }
    let (chars, skip) = skipped(block);
    let mut out = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        if blank(chars[at]) {
            at += 1;
            continue;
        }
        let len = chars[at..].iter().position(|c| blank(*c));
        let end = len.map_or(chars.len(), |n| at + n);
        if !is_address(&chars[at..end]) {
            words_in(&chars, &skip, at, end, &mut out);
        }
        at = end;
    }
    out
}

/// The chars of a block, and which of them are code, formulas, references or other tokens.
fn skipped(block: &Block) -> (Vec<char>, Vec<bool>) {
    let chars: Vec<char> = block.text.chars().collect();
    let mut skip = vec![false; chars.len()];
    let tokens = inline::tokens(block);
    let source = block
        .spans
        .iter()
        .filter(|s| matches!(s.mark, Mark::Raw | Mark::Code))
        .map(|s| (s.start, s.end));
    for (a, b) in source.chain(tokens.iter().map(|f| (f.start, f.end))) {
        let b = b.min(chars.len());
        skip[a.min(b)..b].fill(true);
    }
    (chars, skip)
}

/// The same with addresses skipped too: what is left is sentences.
pub(crate) fn prose(block: &Block) -> (Vec<char>, Vec<bool>) {
    let (chars, mut skip) = skipped(block);
    let mut at = 0;
    for run in chars.split(|c| blank(*c)) {
        if is_address(run) {
            skip[at..at + run.len()].fill(true);
        }
        at += run.len() + 1;
    }
    (chars, skip)
}

fn blank(c: char) -> bool {
    c.is_whitespace() || is_sep(c)
}

/// The words of `chars[from..to]`, a run without blanks.
fn words_in(chars: &[char], skip: &[bool], from: usize, to: usize, out: &mut Vec<Word>) {
    let letter = |i: usize| i < to && !skip[i] && is_letter(chars[i]);
    let mut i = from;
    while i < to {
        if !letter(i) {
            i += 1;
            continue;
        }
        let start = i;
        // An apostrophe or a hyphen belongs to a word when it is between two letters.
        while letter(i) || (i < to && !skip[i] && is_joiner(chars[i]) && letter(i + 1)) {
            i += 1;
        }
        let word = &chars[start..i];
        let before = start
            .checked_sub(1)
            .filter(|b| *b >= from)
            .map(|b| chars[b]);
        // `file.txt`, `snake_case`, `#tag`, `\command`: names, not words.
        let name = matches!(before, Some('_' | '#' | '\\'))
            || (before == Some('.') && start - from >= 2 && is_letter(chars[start - 2]))
            || (i < to && chars[i] == '_')
            || (i < to && chars[i] == '.' && letter(i + 1));
        if !name && is_checked(word) {
            out.push(Word {
                start,
                end: i,
                text: word.iter().collect(),
            });
        }
    }
}

fn is_letter(c: char) -> bool {
    c.is_alphanumeric() || is_combining_mark(c)
}

/// What can be inside a word: apostrophes, hyphens, and the invisible soft hyphen and joiners.
fn is_joiner(c: char) -> bool {
    matches!(c, '\'' | '\u{2019}' | '\u{2BC}' | '-' | '\u{2011}') || is_invisible(c)
}

fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{AD}' | '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{2060}'
    )
}

/// Whether a run without blanks is a web or mail address, a citation (`[@smith2020`) or a path.
fn is_address(run: &[char]) -> bool {
    let starts = |p: &str| run.len() > p.len() && p.chars().zip(run).all(|(a, b)| a == *b);
    run.contains(&'@')
        || run.windows(3).any(|w| w == [':', '/', '/'])
        || starts("www.")
        || starts("/")
        || starts("~/")
}

/// Whether to look a word up: not one letter, a number, an acronym or a code such as `B2B`.
fn is_checked(word: &[char]) -> bool {
    let letters = word.iter().filter(|c| c.is_alphabetic()).count();
    letters > 1
        && !word.iter().any(|c| c.is_numeric())
        && (word.iter().any(|c| c.is_lowercase()) || !word.iter().any(|c| c.is_uppercase()))
}

/// A word as dictionaries write it: composed accents, plain apostrophes and hyphens, nothing invisible.
pub(crate) fn normal(word: &str) -> String {
    word.chars()
        .filter(|c| !is_invisible(*c))
        .map(|c| match c {
            '\u{2019}' | '\u{2BC}' => '\'',
            '\u{2011}' => '-',
            c => c,
        })
        .nfc()
        .collect()
}
