//! Editing code blocks: the language in the info string, indentation, and leaving the block.

use crate::editor::Editor;
use crate::history::EditKind;
use crate::id::BlockId;
use crate::model::{BlockKind, NewBlock};
use crate::ops::{Op, OpError};
use crate::selection::{Pos, Selection};
use crate::text;

/// Where the language is in an info string, in bytes: its first word, or the first class of Pandoc
/// attributes (`{.rust .numberLines}`).
fn language_span(info: &str) -> std::ops::Range<usize> {
    let start = info.len() - info.trim_start().len();
    if info[start..].starts_with('{') {
        let Some(dot) = info[start..].find('.').map(|i| start + i + 1) else {
            return start..start;
        };
        let len = info[dot..].find(|c: char| c.is_whitespace() || c == '}');
        return dot..len.map_or(info.len(), |l| dot + l);
    }
    let len = info[start..].find(|c: char| c.is_whitespace() || c == '{');
    start..len.map_or(info.len(), |l| start + l)
}

/// The language of an info string; empty when it names none.
pub fn language(info: &str) -> &str {
    &info[language_span(info)]
}

/// `info` with another language, keeping what follows it.
pub fn with_language(info: &str, language: &str) -> String {
    let language = language.trim();
    let span = language_span(info);
    let (before, after) = (&info[..span.start], &info[span.end..]);
    if before.is_empty() && info.starts_with('{') {
        // Attributes without a class.
        return if language.is_empty() {
            info.to_owned()
        } else {
            format!("{{.{language} {}", info[1..].trim_start())
        };
    }
    if language.is_empty() {
        let before = before.strip_suffix('.').unwrap_or(before);
        return format!("{before}{}", after.trim_start());
    }
    // Something else than a language came first (`{…}` right after the fence).
    let gap = if span.is_empty() && !after.is_empty() && !after.starts_with(char::is_whitespace) {
        " "
    } else {
        ""
    };
    format!("{before}{language}{gap}{after}")
}

/// The info string of a line that opens a code block (three backquotes, optionally with a language).
fn fence(text: &str) -> Option<&str> {
    let info = text.strip_prefix("```")?;
    (!info.contains(['`', '\n'])).then(|| info.trim())
}

/// One level of indentation in `code`: a tab when its lines use tabs, else the smallest run of leading
/// spaces found, four when there is none.
fn unit(code: &str) -> String {
    if code.lines().any(|l| l.starts_with('\t')) {
        return "\t".to_owned();
    }
    let n = code
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start_matches(' ').len())
        .filter(|n| *n > 1)
        .min()
        .unwrap_or(4);
    " ".repeat(n.min(8))
}

impl Editor {
    /// Changes a code block's language; what follows it in the info string stays.
    pub fn set_code_language(&mut self, block: BlockId, language: &str, now: f64) {
        self.edit(EditKind::Other, now, |ed| {
            if let BlockKind::Code { info } = &ed.block(block)?.kind {
                let info = with_language(info, language);
                ed.set_kind_op(block, BlockKind::Code { info })?;
            }
            Ok(ed.selection())
        });
    }

    /// Turns the selected blocks of text into one code block, a line for each. Marks are dropped. Nothing
    /// happens when the selection holds anything else than text, or crosses the edge of a callout.
    pub fn turn_into_code(&mut self, now: f64) {
        let blocks = self.selected_block_indices();
        let (Some(&a), Some(&b)) = (blocks.first(), blocks.last()) else {
            return;
        };
        let all = &self.doc().blocks()[a..=b];
        let plain = |k: &BlockKind| (k.converts() && !k.is_container()) || *k == BlockKind::Divider;
        if all
            .iter()
            .any(|b| !plain(&b.kind) || b.depth != all[0].depth)
        {
            return;
        }
        let first = all[0].id;
        let head = self.selection().head;
        self.edit(EditKind::Other, now, |ed| {
            let info = String::new();
            ed.set_kind_op(first, BlockKind::Code { info })?;
            ed.set_indent_op(first, 0)?;
            let mut caret = Pos::new(first, head.offset);
            for _ in a..b {
                let next = &ed.doc().blocks()[a + 1];
                let line = format!("\n{}", next.text);
                let at = ed.block(first)?.char_len();
                if next.id == head.block {
                    caret.offset = at + 1 + head.offset;
                }
                ed.remove_op(a + 1)?;
                ed.insert_plain(first, at, &line, &[])?;
            }
            ed.clamp_indent(a + 1)?;
            Ok(Selection::caret(caret))
        });
    }

    /// Enter after a typed fence turns the paragraph into a code block. Returns whether it did.
    pub(crate) fn fence_enter(&mut self, now: f64) -> bool {
        let sel = self.selection();
        let Some(b) = self.doc().get(sel.head.block) else {
            return false;
        };
        if !sel.is_caret() || b.kind != BlockKind::Paragraph || sel.head.offset != b.char_len() {
            return false;
        }
        let Some(info) = fence(&b.text).map(str::to_owned) else {
            return false;
        };
        let id = b.id;
        self.edit(EditKind::Other, now, |ed| {
            let len = ed.block(id)?.char_len();
            ed.delete_text(id, 0, len)?;
            ed.set_kind_op(id, BlockKind::Code { info })?;
            if ed.doc().last().id == id {
                // Somewhere to go on typing.
                ed.paragraph_after(id)?;
            }
            Ok(Selection::caret(Pos::new(id, 0)))
        })
    }

    /// What Enter inserts at `caret` in a source block: a newline, and in code the line's indentation.
    pub(crate) fn source_newline(&self, caret: Pos) -> String {
        let Some(b) = self.doc().get(caret.block) else {
            return "\n".to_owned();
        };
        let before = &b.text[..text::byte_of(&b.text, caret.offset)];
        let line = before.rsplit('\n').next().unwrap_or_default();
        let indent: String = line
            .chars()
            .take_while(|c| matches!(c, ' ' | '\t'))
            .collect();
        match b.kind {
            BlockKind::Code { .. } => format!("\n{indent}"),
            _ => "\n".to_owned(),
        }
    }

    /// Tab and Shift+Tab in a code block: at a caret, Tab inserts one level of indentation; otherwise the
    /// selected lines are indented or outdented. Returns whether the selection is in one code block.
    pub(crate) fn indent_code(&mut self, delta: i8, now: f64) -> bool {
        let sel = self.selection();
        let (s, e) = sel.ordered(self.doc());
        let Some(b) = self.doc().get(s.block) else {
            return false;
        };
        if s.block != e.block || !matches!(b.kind, BlockKind::Code { .. }) {
            return false;
        }
        let unit = unit(&b.text);
        let width = text::char_len(&unit);
        // Start (in chars) and content of the lines touched; a selection up to a line's start leaves it out.
        let mut lines: Vec<(usize, String)> = Vec::new();
        let mut start = 0;
        for l in b.text.split('\n') {
            let end = start + text::char_len(l);
            let touched =
                start <= e.offset && end >= s.offset && (start < e.offset || start <= s.offset);
            if touched {
                lines.push((start, l.to_owned()));
            }
            start = end + 1;
        }
        self.edit(EditKind::Other, now, |ed| {
            if delta > 0 && s == e {
                let col = lines.first().map_or(0, |(start, _)| s.offset - start);
                let pad = if unit == "\t" {
                    unit
                } else {
                    " ".repeat(width - col % width)
                };
                let n = ed.insert_plain(s.block, s.offset, &pad, &[])?;
                return Ok(Selection::caret(Pos::new(s.block, s.offset + n)));
            }
            let mut sel = sel;
            for (start, line) in lines.iter().rev() {
                let shift = |p: &mut Pos, f: &dyn Fn(usize) -> usize| {
                    if p.offset >= *start {
                        p.offset = f(p.offset);
                    }
                };
                if delta > 0 {
                    if line.is_empty() {
                        continue;
                    }
                    ed.insert_plain(s.block, *start, &unit, &[])?;
                    // A selection from the line's start goes on covering the whole line.
                    shift(&mut sel.head, &|o| if o == *start { o } else { o + width });
                    shift(&mut sel.anchor, &|o| {
                        if o == *start { o } else { o + width }
                    });
                } else {
                    let n = if line.starts_with('\t') {
                        1
                    } else {
                        line.chars()
                            .take(width.max(2))
                            .take_while(|c| *c == ' ')
                            .count()
                    };
                    ed.delete_text(s.block, *start, start + n)?;
                    shift(&mut sel.head, &|o| o.saturating_sub(n).max(*start));
                    shift(&mut sel.anchor, &|o| o.saturating_sub(n).max(*start));
                }
            }
            Ok(sel)
        });
        true
    }

    /// Leaves the caret's source block (code, a formula) downwards: to the block after it in the same
    /// callout, or to a new paragraph there. Returns false when the caret isn't in one.
    pub fn leave_source(&mut self, now: f64) -> bool {
        let id = self.selection().head.block;
        let doc = self.doc();
        let Some(i) = doc.index_of(id) else {
            return false;
        };
        let b = &doc.blocks()[i];
        if !b.kind.is_source() {
            return false;
        }
        let next = doc
            .blocks()
            .get(i + 1)
            .filter(|n| n.depth == b.depth && !matches!(n.kind, BlockKind::FootnoteDef { .. }));
        if let Some(n) = next {
            let to = Pos::new(n.id, 0);
            self.set_selection(Selection::caret(to));
            return true;
        }
        self.edit(EditKind::Other, now, |ed| {
            ed.paragraph_after(id).map(Selection::caret)
        });
        true
    }

    /// An empty paragraph right after a block, at its depth.
    fn paragraph_after(&mut self, block: BlockId) -> Result<Pos, OpError> {
        let depth = self.block(block)?.depth;
        let at = self
            .doc()
            .index_of(block)
            .ok_or(OpError::NoSuchBlock(block))?;
        let id = self.new_block_id();
        self.run(Op::InsertBlock {
            at: at + 1,
            id,
            block: NewBlock::new(BlockKind::Paragraph, "").depth(depth),
        })?;
        Ok(Pos::new(id, 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_is_replaced_and_the_rest_of_the_info_kept() {
        for (info, lang, with) in [
            ("rust", "rust", "go"),
            ("", "", "go"),
            ("rust title=\"a b\"", "rust", "go title=\"a b\""),
            ("{.rust .numberLines}", "rust", "{.go .numberLines}"),
            ("{#id}", "", "{.go #id}"),
            ("rust{1,3}", "rust", "go{1,3}"),
        ] {
            assert_eq!(language(info), lang, "{info}");
            let new = with_language(info, "go");
            assert_eq!(new, with);
            assert_eq!(language(&new), "go");
        }
        assert_eq!(with_language("rust x", ""), "x");
        assert_eq!(with_language("{.rust .n}", ""), "{.n}");
    }
}
