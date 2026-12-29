//! Notes to self in the text, kept in the file as HTML comments: `<!-- check this date -->`. The page shows
//! them; exports, word counts and the names of headings leave them out.

use std::borrow::Cow;

use crate::editor::Editor;
use crate::history::EditKind;
use crate::inline::{self, Token};
use crate::model::{Block, BlockKind};
use crate::ops::OpError;
use crate::selection::{Pos, Selection};
use crate::spans::{Mark, Span};
use crate::table::is_sep;

const OPEN: &str = "<!--";
const CLOSE: &str = "-->";

/// Whether source is only comments, with nothing for a reader.
pub fn only_comments(source: &str) -> bool {
    let mut rest = source.trim();
    if rest.is_empty() {
        return false;
    }
    while !rest.is_empty() {
        let Some((_, after)) = rest
            .strip_prefix(OPEN)
            .and_then(|inside| inside.split_once(CLOSE))
        else {
            return false;
        };
        rest = after.trim_start();
    }
    true
}

/// The chars to take out of a text to leave its notes out, in order: the notes, each with the space that
/// would be one too many without it.
pub fn ranges(kind: &BlockKind, text: &str, spans: &[Span]) -> Vec<(usize, usize)> {
    if !text.contains(OPEN) {
        return Vec::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let edge = |c: char| c == '\n' || is_sep(c);
    let mut out: Vec<(usize, usize)> = Vec::new();
    // Up to here nothing is left on the line.
    let mut front = 0;
    for f in inline::tokens_in(kind, text, spans) {
        if !matches!(f.token, Token::Comment { .. }) {
            continue;
        }
        let (mut start, mut end) = (f.start, f.end);
        let last = out.last().map_or(0, |r| r.1);
        if start == front || edge(chars[start - 1]) {
            while chars.get(end) == Some(&' ') {
                end += 1;
            }
            front = end;
        } else if start > last
            && chars[start - 1] == ' '
            && chars
                .get(end)
                .is_none_or(|c| edge(*c) || matches!(c, ' ' | '.' | ',' | ')'))
        {
            start -= 1;
        }
        out.push((start, end));
    }
    out
}

/// A block's text without its notes.
pub fn without(b: &Block) -> Cow<'_, str> {
    let ranges = ranges(&b.kind, &b.text, &b.spans);
    if ranges.is_empty() {
        return Cow::Borrowed(&b.text);
    }
    let out = |i: usize| ranges.iter().any(|(a, z)| *a <= i && i < *z);
    let kept = b.text.chars().enumerate().filter(|(i, _)| !out(*i));
    Cow::Owned(kept.map(|(_, c)| c).collect())
}

impl Editor {
    /// Inserts an empty note at the caret (after the selection), with the caret in it. Returns whether one
    /// can go there: not in source, nor in a picture's caption, which has no place for it.
    pub fn insert_comment(&mut self, now: f64) -> bool {
        let (_, at) = self.selection().ordered(self.doc());
        let mut done = false;
        self.edit(EditKind::Other, now, |ed| {
            let caret = ed.comment_at(at)?;
            done = true;
            Ok(Selection::caret(caret))
        });
        done
    }

    /// The ops of [`Editor::insert_comment`]. Returns the place to write in.
    pub(crate) fn comment_at(&mut self, at: Pos) -> Result<Pos, OpError> {
        let b = self.block(at.block)?;
        if !b.kind.is_text() || matches!(b.kind, BlockKind::Image { .. }) {
            return Err(OpError::Mismatch);
        }
        // Not in the middle of a formula or another note.
        let offset = inline::tokens(b)
            .iter()
            .find(|f| f.start < at.offset && at.offset < f.end)
            .map_or(at.offset, |f| f.end);
        self.insert_plain(at.block, offset, "<!--  -->", &[Mark::Raw])?;
        Ok(Pos::new(at.block, offset + OPEN.len() + 1))
    }

    /// Enter in a note ends it: the caret goes after it. A line break could cut it in two.
    pub(crate) fn leave_comment(&mut self) -> bool {
        let head = self.selection().head;
        if !self.selection().is_caret() {
            return false;
        }
        let end = self.doc().get(head.block).and_then(|b| {
            inline::tokens(b)
                .into_iter()
                .find(|f| f.start < head.offset && head.offset < f.end)
                .filter(|f| matches!(f.token, Token::Comment { .. }))
                .map(|f| f.end)
        });
        let Some(end) = end else {
            return false;
        };
        self.set_selection(Selection::caret(Pos::new(head.block, end)));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_leaves_no_double_space_behind() {
        for (text, left) in [
            ("un <!-- a --> deux", "un deux"),
            ("un<!-- a --> deux", "un deux"),
            ("un <!-- a -->. Deux", "un. Deux"),
            ("un <!-- a --> <!-- b -->", "un"),
            ("<!-- a --> <!-- b --> un", "un"),
            ("<!-- a -->", ""),
        ] {
            let mut spans = Vec::new();
            let chars: Vec<char> = text.chars().collect();
            for i in 0..chars.len() {
                if let Some(f) = inline::token_at(&chars, i, chars.len()) {
                    spans.push(Span::new(f.start, f.end, Mark::Raw));
                }
            }
            let doc =
                crate::Document::from_blocks([
                    crate::NewBlock::new(BlockKind::Paragraph, text).spans(spans)
                ]);
            assert_eq!(without(doc.first()), left, "{text:?}");
        }
    }

    #[test]
    fn only_whole_comments_are_nothing_to_read() {
        assert!(only_comments("<!-- a\n\nb -->\n<!-- c -->\n"));
        for source in ["<!-- a --> b", "<!-- a", "<div><!-- a --></div>", ""] {
            assert!(!only_comments(source), "{source:?}");
        }
    }
}
