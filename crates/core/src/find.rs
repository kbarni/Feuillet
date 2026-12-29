//! Finding text in a document. By default case and accents don't matter ("eleve" finds "Élève"), and a
//! match stays inside one block. Offsets are in chars, like everything in the model.

use crate::id::BlockId;
use crate::model::{BlockKind, Document};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FindOptions {
    /// Match case and accents exactly.
    pub exact: bool,
    /// Only whole words: no letter or digit right before or after the match.
    pub whole_word: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Match {
    pub block: BlockId,
    pub start: usize,
    pub end: usize,
}

/// A char without case or accent, one char for one char so offsets stay the same.
pub(crate) fn fold(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    let mut lower = c.to_lowercase();
    let l = match (lower.next(), lower.next()) {
        (Some(l), None) => l,
        _ => c,
    };
    match l {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => 'e',
        'ì' | 'í' | 'î' | 'ï' | 'ī' | 'į' => 'i',
        'ñ' | 'ń' | 'ň' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => 'o',
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' | 'ų' => 'u',
        'ý' | 'ÿ' => 'y',
        'ś' | 'š' => 's',
        'ź' | 'ż' | 'ž' => 'z',
        'ł' => 'l',
        'ř' => 'r',
        'ť' => 't',
        'ď' => 'd',
        // Typographic apostrophes and quotes match the plain ones.
        '\u{2019}' | '\u{2018}' | '\u{201A}' => '\'',
        '\u{201C}' | '\u{201D}' | '\u{201E}' => '"',
        other => other,
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// A text to look for, prepared once for searching many texts.
#[derive(Clone, Debug)]
pub struct Query {
    chars: Vec<char>,
    opts: FindOptions,
}

impl Query {
    pub fn new(query: &str, opts: FindOptions) -> Self {
        let chars = query.chars().map(|c| norm(c, opts)).collect();
        Self { chars, opts }
    }

    /// An empty query finds nothing.
    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    /// The matches in `text` as char ranges, in order, not overlapping.
    pub fn find_in(&self, text: &str) -> Vec<(usize, usize)> {
        let q = &self.chars;
        let mut out = Vec::new();
        if q.is_empty() || text.len() < q.len() {
            return out;
        }
        // Folding keeps one char for one char, so offsets in `t` are offsets in the text.
        let t: Vec<char> = text.chars().map(|c| norm(c, self.opts)).collect();
        let mut i = 0;
        while i + q.len() <= t.len() {
            let hit = t[i] == q[0] && t[i..i + q.len()] == q[..];
            let bounded = !self.opts.whole_word
                || ((i == 0 || !is_word(t[i - 1]))
                    && t.get(i + q.len()).is_none_or(|c| !is_word(*c)));
            if hit && bounded {
                out.push((i, i + q.len()));
                i += q.len();
            } else {
                i += 1;
            }
        }
        out
    }
}

fn norm(c: char, opts: FindOptions) -> char {
    match c {
        // No-break spaces look like spaces: they match them, even in an exact search.
        '\u{a0}' | '\u{202f}' => ' ',
        _ if opts.exact => c,
        _ => fold(c),
    }
}

/// Every match of `query` in `doc`, in document order, not overlapping. An empty query finds nothing.
pub fn find_all(doc: &Document, query: &str, opts: FindOptions) -> Vec<Match> {
    let query = Query::new(query, opts);
    let mut out = Vec::new();
    if query.is_empty() {
        return out;
    }
    for b in doc.blocks() {
        if b.kind == BlockKind::Divider {
            continue;
        }
        out.extend(
            query
                .find_in(&b.text)
                .into_iter()
                .map(|(start, end)| Match {
                    block: b.id,
                    start,
                    end,
                }),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(lines: &[&str]) -> Document {
        Document::from_blocks(
            lines
                .iter()
                .map(|l| (BlockKind::Paragraph, (*l).to_owned())),
        )
    }

    #[test]
    fn matching_ignores_case_and_accents_unless_asked() {
        let d = doc(&["L'Élève et l’élève", "eleve"]);
        let loose = find_all(&d, "l'eleve", FindOptions::default());
        assert_eq!(loose.len(), 2, "both apostrophes, both cases: {loose:?}");
        let exact = find_all(
            &d,
            "élève",
            FindOptions {
                exact: true,
                ..Default::default()
            },
        );
        assert_eq!(exact.len(), 1);
        assert_eq!((exact[0].start, exact[0].end), (13, 18));
    }

    #[test]
    fn whole_words_and_no_overlaps() {
        let d = doc(&["art partie art", "aaaa"]);
        let words = find_all(
            &d,
            "art",
            FindOptions {
                whole_word: true,
                ..Default::default()
            },
        );
        assert_eq!(words.iter().map(|m| m.start).collect::<Vec<_>>(), [0, 11]);
        assert_eq!(find_all(&d, "aa", FindOptions::default()).len(), 2);
        assert!(find_all(&d, "", FindOptions::default()).is_empty());
    }
}
