//! Words and characters, as a reader counts them.

use crate::inline::{self, Token};
use crate::model::{Block, Document};

/// Words (separated by white space) and characters (spaces included, line ends not) of a text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub words: usize,
    pub chars: usize,
}

impl Count {
    pub fn of(text: &str) -> Self {
        Self {
            words: text.split_whitespace().count(),
            // A table's cells and rows, and the lines of a block, are separated by control characters.
            chars: text.chars().filter(|c| !c.is_control()).count(),
        }
    }
}

/// The count of chars `from..to` of a block as a reader sees them: a link counts as its text, the marks of
/// footnotes and the attributes of a block as nothing.
pub fn count_in(b: &Block, from: usize, to: usize) -> Count {
    let chars: Vec<char> = b.text.chars().collect();
    let to = to.min(chars.len());
    let mut seen = String::new();
    let mut at = from.min(to);
    for f in inline::tokens(b) {
        if f.start < at || f.end > to {
            continue;
        }
        let shown = match &f.token {
            Token::Wiki(w) if !w.embed => w.shown(),
            Token::Footnote { .. } | Token::Attrs(_) | Token::BlockId(_) => String::new(),
            _ => continue,
        };
        seen.extend(&chars[at..f.start]);
        seen.push_str(&shown);
        at = f.end;
    }
    seen.extend(&chars[at..to]);
    Count::of(&seen)
}

/// The count of a whole document.
pub fn count_document(doc: &Document) -> Count {
    let blocks = doc.blocks().iter();
    blocks
        .map(|b| count_in(b, 0, b.char_len()))
        .fold(Count::default(), |a, b| a + b)
}

impl std::ops::Add for Count {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self {
            words: self.words + other.words,
            chars: self.chars + other.chars,
        }
    }
}
