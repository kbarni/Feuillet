//! Model → canonical Markdown.
//!
//! The same document always gives the same bytes. Blocks are separated by a blank line, list items by a
//! newline, consecutive quote paragraphs share one quote. Inline text is escaped as little as possible;
//! each block's inline Markdown is then parsed back, and if it doesn't give the same text and marks, it is
//! written again with full escaping, and finally with HTML tags for emphasis, which always parse back.

use std::borrow::Cow;
use std::collections::HashMap;

use feuillet_core::table::CELL_BREAK;
use feuillet_core::{Attrs, BlockId, BlockKind, Document, Mark, NewBlock, Span};

use crate::{canonical_spans, containers, tables};

/// A block as the writer sees it.
struct BlockRef<'a> {
    /// For what a [`Writer`] keeps.
    id: Option<BlockId>,
    kind: &'a BlockKind,
    text: &'a str,
    spans: &'a [Span],
    indent: u8,
    depth: u8,
}

/// Writes a document as Markdown.
pub fn write(doc: &Document) -> String {
    Writer::default().write(doc)
}

/// Writes the same document again and again, as the autosave does. Writing a block's text takes long, as it is
/// parsed back to check it: the Markdown of each block is kept, and used again while the block is the same.
#[derive(Debug, Default)]
pub struct Writer {
    kept: HashMap<BlockId, Kept>,
}

/// A block as it was last written. All that its Markdown depends on is compared, not a revision: what is
/// saved can't be out of date.
#[derive(Debug)]
struct Kept {
    kind: BlockKind,
    text: String,
    spans: Vec<Span>,
    pad: usize,
    md: String,
}

impl Writer {
    /// The same as [`write()`].
    pub fn write(&mut self, doc: &Document) -> String {
        let blocks: Vec<BlockRef<'_>> = doc
            .blocks()
            .iter()
            .map(|b| BlockRef {
                id: Some(b.id),
                kind: &b.kind,
                text: &b.text,
                spans: &b.spans,
                indent: b.indent,
                depth: b.depth,
            })
            .collect();
        let mut memo = Memo {
            old: std::mem::take(&mut self.kept),
            new: HashMap::with_capacity(blocks.len()),
        };
        let out = write_refs(doc.front_matter.as_deref(), &blocks, &mut memo);
        self.kept = memo.new;
        out
    }
}

/// What was kept from the last time, and what is for the next: blocks that are gone are forgotten.
#[derive(Default)]
struct Memo {
    old: HashMap<BlockId, Kept>,
    new: HashMap<BlockId, Kept>,
}

impl Memo {
    /// The Markdown `write` gives for `b`, whose lines after the first start with `pad` spaces.
    fn get(
        &mut self,
        b: &BlockRef<'_>,
        pad: usize,
        write: impl FnOnce() -> String,
    ) -> Cow<'_, str> {
        let Some(id) = b.id else {
            return Cow::Owned(write());
        };
        let same =
            |k: &Kept| k.pad == pad && k.text == b.text && k.spans == b.spans && k.kind == *b.kind;
        let kept = self.old.remove(&id).filter(same).unwrap_or_else(|| Kept {
            kind: b.kind.clone(),
            text: b.text.to_owned(),
            spans: b.spans.to_vec(),
            pad,
            md: write(),
        });
        Cow::Borrowed(&self.new.entry(id).insert_entry(kept).into_mut().md)
    }
}

/// Writes blocks (and optional verbatim front matter) as Markdown.
pub fn write_blocks(front_matter: Option<&str>, blocks: &[NewBlock]) -> String {
    let refs: Vec<BlockRef<'_>> = blocks
        .iter()
        .map(|b| BlockRef {
            id: None,
            kind: &b.kind,
            text: &b.text,
            spans: &b.spans,
            indent: b.indent,
            depth: b.depth,
        })
        .collect();
    write_refs(front_matter, &refs, &mut Memo::default())
}

/// One list level: whether it is ordered, the last number used, and the column its items' text starts at.
struct Level {
    ordered: bool,
    number: usize,
    content_col: usize,
}

fn write_refs(front_matter: Option<&str>, blocks: &[BlockRef<'_>], memo: &mut Memo) -> String {
    let mut out = String::new();
    if let Some(fm) = front_matter {
        out.push_str(fm);
        if !out.ends_with('\n') {
            out.push('\n');
        }
    }
    write_into(&mut out, blocks, 0, memo);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// Writes blocks at `depth` and, inside their containers, the deeper ones. A block deeper than `depth`
/// with no container before it is written at `depth`.
fn write_into(out: &mut String, blocks: &[BlockRef<'_>], depth: u8, memo: &mut Memo) {
    let mut levels: Vec<Level> = Vec::new();
    let mut prev: Option<&BlockKind> = None;
    let mut next = 0;
    while let Some(b) = blocks.get(next) {
        next += 1;
        // Empty paragraphs and quotes have no Markdown form (a lone line break counts as empty).
        let empty = !b.kind.is_source() && collapse_breaks(b.text, b.spans).0.is_empty();
        // An empty list item can be misread (as a heading underline, or not at all): drop it too.
        let empty_item = matches!(b.kind, BlockKind::ListItem { checked: None, .. });
        if empty && (matches!(b.kind, BlockKind::Paragraph | BlockKind::Quote) || empty_item) {
            continue;
        }
        let in_list = matches!(prev, Some(BlockKind::ListItem { .. }));
        match (prev, b.kind) {
            (None, _) => {
                if !out.is_empty() && !out.ends_with("\n\n") {
                    out.push('\n');
                }
            }
            (Some(BlockKind::ListItem { .. }), BlockKind::ListItem { ordered, .. })
                if b.indent > 0 || levels.first().is_none_or(|top| top.ordered == *ordered) =>
            {
                out.push('\n');
            }
            (Some(BlockKind::Quote), BlockKind::Quote) => out.push_str("\n>\n"),
            _ => out.push_str("\n\n"),
        }
        let new_top_list = matches!(b.kind, BlockKind::ListItem { ordered, .. }
            if b.indent == 0 && levels.first().is_some_and(|top| top.ordered != *ordered));
        if !matches!(b.kind, BlockKind::ListItem { .. }) || new_top_list {
            levels.clear();
        }
        match b.kind {
            BlockKind::Paragraph => {
                let md = memo.get(b, 0, || lines(b.text, b.spans, ""));
                // Not the caption of the table above.
                if md.starts_with(": ") && takes_caption(blocks, next - 1) {
                    out.push('\\');
                }
                out.push_str(&md);
            }
            BlockKind::Code { info } => out.push_str(&code_block(info, b.text)),
            BlockKind::Math { attrs } => out.push_str(&math_block(b.text, attrs)),
            BlockKind::Table(t) => {
                out.push_str(&memo.get(b, 0, || tables::write(t, b.text, b.spans)))
            }
            BlockKind::Image { url, attrs } => {
                out.push_str(&memo.get(b, 0, || image(b.text, b.spans, url)));
                out.push_str(&attrs.to_string());
            }
            BlockKind::Callout { .. } | BlockKind::FootnoteDef { .. } => {
                let inside = blocks[next..]
                    .iter()
                    .take_while(|c| c.depth > b.depth)
                    .count();
                let mut inner = String::new();
                // `depth` and not `b.depth`: a stray deep container is written here.
                write_into(
                    &mut inner,
                    &blocks[next..next + inside],
                    depth.saturating_add(1),
                    memo,
                );
                next += inside;
                out.push_str(&container(b, &inner, memo));
            }
            BlockKind::Heading(level) => {
                out.push_str(&"#".repeat(usize::from((*level).clamp(1, 6))));
                out.push(' ');
                out.push_str(&memo.get(b, 0, || {
                    escape_heading_end(&inline(&b.text.replace('\n', " "), b.spans, ""))
                }));
            }
            BlockKind::Quote => {
                out.push_str("> ");
                out.push_str(&memo.get(b, 0, || lines(b.text, b.spans, "> ")));
            }
            // `---` on the first line would open front matter.
            BlockKind::Divider if out.is_empty() && depth == 0 => out.push_str("***"),
            BlockKind::Divider => out.push_str("---"),
            BlockKind::Raw => {
                out.push_str(b.text);
                // Source cut by an edit can leave a code fence open: the blocks after it would be read as code.
                if next < blocks.len()
                    && let Some(end) = crate::parse::missing_end(b.text)
                {
                    out.push('\n');
                    out.push_str(&end);
                }
            }
            BlockKind::ListItem { ordered, checked } => {
                let max = if in_list { levels.len() } else { 0 };
                let level = usize::from(b.indent).min(max);
                levels.truncate(level + 1);
                let marker_col = level.checked_sub(1).map_or(0, |l| levels[l].content_col);
                match levels.get_mut(level) {
                    Some(l) if l.ordered == *ordered => l.number += 1,
                    _ => {
                        levels.truncate(level);
                        levels.push(Level {
                            ordered: *ordered,
                            number: 1,
                            content_col: 0,
                        });
                    }
                }
                let Some(l) = levels.last_mut() else { continue };
                let marker = if *ordered {
                    format!("{}.", l.number)
                } else {
                    "-".to_owned()
                };
                l.content_col = marker_col + marker.len() + 1;
                let pad = l.content_col;
                out.push_str(&" ".repeat(marker_col));
                out.push_str(&marker);
                match checked {
                    Some(true) => out.push_str(" [x]"),
                    Some(false) => out.push_str(" [ ]"),
                    None => {}
                }
                if !empty {
                    out.push(' ');
                    let cont = " ".repeat(pad);
                    out.push_str(&memo.get(b, pad, || match checked {
                        None => lines(b.text, b.spans, &cont),
                        Some(_) => inline(b.text, b.spans, &cont),
                    }));
                }
            }
        }
        prev = Some(b.kind);
    }
}

/// Whether a `: caption` line written for block `at` would go to a table just above.
fn takes_caption(blocks: &[BlockRef<'_>], at: usize) -> bool {
    let above = blocks[..at]
        .iter()
        .rev()
        .find(|b| !(matches!(b.kind, BlockKind::Paragraph) && b.text.trim().is_empty()));
    above.is_some_and(|b| match b.kind {
        BlockKind::Table(t) => t.caption.is_empty() && t.attrs.is_empty(),
        BlockKind::Raw => b.text.starts_with(['|', '+']),
        _ => false,
    })
}

/// A callout or a footnote definition, around its already written content.
fn container(b: &BlockRef<'_>, inner: &str, memo: &mut Memo) -> String {
    match b.kind {
        BlockKind::Callout { kind, folded } => {
            let sign = match folded {
                Some(true) => "-",
                Some(false) => "+",
                None => "",
            };
            let mut s = format!("[!{kind}]{sign}");
            if !b.text.is_empty() {
                s.push(' ');
                s.push_str(&memo.get(b, 0, || inline(&b.text.replace('\n', " "), b.spans, "")));
            }
            if !inner.is_empty() {
                s.push('\n');
                s.push_str(inner);
            }
            format!("> {}", containers::prefix_lines(&s, "> ", ">"))
        }
        BlockKind::FootnoteDef { label } => {
            let text = memo.get(b, 0, || inline(b.text, b.spans, ""));
            let mut s = format!("[^{label}]:");
            if !text.is_empty() {
                s.push(' ');
                s.push_str(&text);
            }
            if !inner.is_empty() {
                s.push_str("\n\n");
                s.push_str(inner);
            }
            containers::prefix_lines(&s, "    ", "")
        }
        _ => String::new(),
    }
}

/// A fenced code block, the fence longer than any run of backticks inside.
fn code_block(info: &str, code: &str) -> String {
    let info = info.trim().replace('\n', " ");
    let mark = if info.contains('`') { '~' } else { '`' };
    let longest = code.split(|c| c != mark).map(str::len).max().unwrap_or(0);
    let fence = mark.to_string().repeat((longest + 1).max(3));
    if code.is_empty() {
        format!("{fence}{info}\n{fence}")
    } else {
        format!("{fence}{info}\n{code}\n{fence}")
    }
}

/// `$$ x $$ {#eq:label}`, on several lines when the formula is. Blank lines, an error in LaTeX math, would
/// end the block: they are left out.
fn math_block(tex: &str, attrs: &Attrs) -> String {
    let lines: Vec<&str> = tex.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut tex = lines.join("\n");
    while tex.contains("$$") {
        tex = tex.replace("$$", "$ $");
    }
    let tex = tex.trim();
    let mut out = if tex.is_empty() {
        "$$ $$".to_owned()
    } else if tex.contains('\n') {
        format!("$$\n{tex}\n$$")
    } else {
        format!("$$ {tex} $$")
    };
    if !attrs.is_empty() {
        out.push_str(&format!(" {attrs}"));
    }
    out
}

/// A picture without its attributes: the first way of writing its caption that is read back the same.
fn image(caption: &str, spans: &[Span], url: &str) -> String {
    let caption = caption.replace('\n', " ");
    let dest = link_destination(url);
    let form = Form {
        ways: &WAYS,
        write: &|text, spans, (esc, emph)| format!("![{}]({dest})", render(text, spans, esc, emph)),
        read: &|md| {
            crate::parse::image_parts(md)
                .filter(|(_, _, u)| u == url)
                .map(|(t, s, _)| (t, s))
        },
    };
    let spans = around_source(canonical_spans(&caption, spans.to_vec()));
    form.whole(&caption, &spans)
        .unwrap_or_else(|| (form.write)(&caption, &spans, (Escape::Full, Emphasis::Markdown)))
}

/// A table cell's Markdown: on one line, with `<br>` for line breaks and its pipes escaped.
pub(crate) fn cell(text: &str, spans: &[Span]) -> String {
    let form = Form {
        ways: &WAYS,
        write: &|text, spans, (esc, emph)| {
            render(text, spans, esc, emph)
                .replace('|', "\\|")
                .replace(CELL_BREAK, "<br>")
        },
        // Checked where it will be read: in a cell, `\|` is a pipe and leading blanks go.
        read: &crate::parse::cell_parts,
    };
    let mut spans = around_source(canonical_spans(text, spans.to_vec()));
    let text = &source_on_one_line(text, &spans);
    if let Some(md) = form.whole(text, &spans) {
        return md;
    }
    // Code holding a backslash before a pipe has no form in a GFM table: keep its text, not the mark.
    spans.retain(|s| s.mark != Mark::Code);
    form.whole(text, &spans)
        .unwrap_or_else(|| (form.write)(text, &spans, (Escape::Full, Emphasis::Markdown)))
}

/// The Markdown of a cell of a grid table, with a hard break for each line break.
pub(crate) fn grid_cell(text: &str, spans: &[Span]) -> String {
    let spans = around_source(canonical_spans(text, spans.to_vec()));
    let text = &source_on_one_line(text, &spans);
    // `<br>` where a line can't end, or start, with a break.
    let ways: Vec<_> = ["\\\n", "<br>"]
        .into_iter()
        .flat_map(|br| WAYS.map(|way| (way, br)))
        .collect();
    let form = Form {
        ways: &ways,
        write: &|text, spans, ((esc, emph), br)| {
            render(text, spans, esc, emph).replace(CELL_BREAK, br)
        },
        read: &crate::parse::grid_cell_parts,
    };
    form.whole(text, &spans).unwrap_or_else(|| {
        let way = (Escape::Full, Emphasis::Markdown);
        (form.write)(text, &spans, (way, "<br>"))
    })
}

/// A cell's text with a space for each line break inside source: `$a<br>b$` would be a formula with `<br>` in
/// it.
fn source_on_one_line(text: &str, spans: &[Span]) -> String {
    let raw = |i: usize| {
        let mut source = spans.iter().filter(|s| s.mark == Mark::Raw);
        source.any(|s| s.start <= i && i < s.end)
    };
    text.chars()
        .enumerate()
        .map(|(i, c)| if c == CELL_BREAK && raw(i) { ' ' } else { c })
        .collect()
}

/// What a piece of Markdown is read as.
type Parts = (String, Vec<Span>);

/// A place inline Markdown is written in: the ways to write it, from the lightest, and how it is read there.
struct Form<'a, W> {
    ways: &'a [W],
    write: &'a dyn Fn(&str, &[Span], W) -> String,
    read: &'a dyn Fn(&str) -> Option<Parts>,
}

impl<W: Copy> Form<'_, W> {
    /// The lightest Markdown that gives back `text` with `spans`, if any does.
    fn as_read(&self, text: &str, spans: &[Span]) -> Option<String> {
        self.ways
            .iter()
            .map(|way| (self.write)(text, spans, *way))
            .find(|md| (self.read)(md).is_some_and(|(t, s)| t == text && s == spans))
    }

    /// The same, or for source that is no longer whole (an edit cut it) what the next save would write too:
    /// the source as it is, or else the text it is.
    fn whole(&self, text: &str, spans: &[Span]) -> Option<String> {
        if let Some(md) = self.as_read(text, spans) {
            return Some(md);
        }
        if !spans.iter().any(|s| s.mark == Mark::Raw) {
            return None;
        }
        let md = (self.write)(text, spans, *self.ways.first()?);
        let again = (self.read)(&md).and_then(|(t, s)| self.as_read(&t, &s));
        if again.as_ref() == Some(&md) {
            return Some(md);
        }
        let spans: Vec<Span> = spans
            .iter()
            .filter(|s| s.mark != Mark::Raw)
            .cloned()
            .collect();
        let (text, spans) = collapse_breaks(text, &spans);
        self.as_read(&text, &canonical_spans(&text, spans))
    }
}

/// How inline Markdown is written, from the lightest to the safest.
const WAYS: [(Escape, Emphasis); 3] = [
    (Escape::Minimal, Emphasis::Markdown),
    (Escape::Full, Emphasis::Markdown),
    (Escape::Full, Emphasis::Html),
];

/// A heading's trailing `#`s would be read as a closing sequence: escape the last one.
fn escape_heading_end(s: &str) -> String {
    if s.ends_with('#') && !s.ends_with("\\#") {
        let mut t = s[..s.len() - 1].to_owned();
        t.push_str("\\#");
        t
    } else {
        s.to_owned()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Escape {
    Minimal,
    Full,
}

#[derive(Clone, Copy, PartialEq)]
enum Emphasis {
    Markdown,
    Html,
}

/// Removes hard line breaks Markdown can't express: at the start or end of a block, and repeated ones
/// (an empty line would end the paragraph). Newlines inside raw source are kept.
pub fn collapse_breaks(text: &str, spans: &[Span]) -> (String, Vec<Span>) {
    if !text.contains('\n') {
        return (text.to_owned(), spans.to_vec());
    }
    let chars: Vec<char> = text.chars().collect();
    let raw_at = |i: usize| {
        spans
            .iter()
            .any(|s| s.mark == Mark::Raw && s.start <= i && i < s.end)
    };
    let is_break = |i: usize| chars[i] == '\n' && !raw_at(i);
    let first = (0..chars.len()).find(|&i| !is_break(i));
    let last = (0..chars.len()).rev().find(|&i| !is_break(i));
    let drop: Vec<usize> = (0..chars.len())
        .filter(|&i| {
            is_break(i)
                && (first.is_none_or(|f| i < f)
                    || last.is_none_or(|l| i > l)
                    || (i > 0 && is_break(i - 1)))
        })
        .collect();
    if drop.is_empty() {
        return (text.to_owned(), spans.to_vec());
    }
    let mut spans = spans.to_vec();
    for &i in drop.iter().rev() {
        spans = feuillet_core::spans::after_delete(&spans, i, i + 1);
    }
    let text = chars
        .iter()
        .enumerate()
        .filter(|(i, _)| !drop.contains(i))
        .map(|(_, c)| c)
        .collect();
    (text, spans)
}

/// Inline Markdown for a block's text, lines after a hard break prefixed with `cont` (indentation for list
/// items, `> ` for quotes).
fn inline(text: &str, spans: &[Span], cont: &str) -> String {
    let (text, spans) = collapse_breaks(text, spans);
    let text = text.as_str();
    let spans = around_source(canonical_spans(text, spans));
    let form = Form {
        ways: &WAYS,
        write: &|text, spans, (esc, emph)| render(text, spans, esc, emph),
        read: &crate::parse::parse_paragraph,
    };
    let md = form
        .whole(text, &spans)
        .unwrap_or_else(|| render(text, &spans, Escape::Minimal, Emphasis::Markdown));
    md.replace('\n', &format!("\n{cont}"))
}

/// The same as [`inline`], for text at the start of a line. Notes to self that it starts with (`<!-- … -->`) go
/// on a line of their own: Markdown reads the rest of their line as HTML, and other apps would show its
/// `**` and links as they are written.
fn lines(text: &str, spans: &[Span], cont: &str) -> String {
    let md = inline(text, spans, "");
    let mut end = 0;
    while let Some(n) = md[end..]
        .trim_start_matches(' ')
        .strip_prefix("<!--")
        .and_then(|inside| inside.find("-->").map(|i| inside.len() - i - 3))
    {
        end = md.len() - n;
    }
    let read = crate::parse::parse_paragraph;
    let own_line = |rest: &str| {
        // The HTML ends with the line of the first `-->`. What starts another kind of block stays behind the note.
        let one_line = md[..end]
            .split_once("-->")
            .is_some_and(|(_, more)| !more.contains('\n'));
        if !one_line
            || rest.starts_with(['!', '$', ':', '+', '|', '^', ' '])
            || rest.starts_with("[^")
            || read(rest).is_none()
        {
            return None;
        }
        Some(format!("{}\n{rest}", &md[..end])).filter(|new| read(new) == read(&md))
    };
    let rest = md[end..].strip_prefix(' ').filter(|_| end > 0);
    let md = rest.and_then(own_line).unwrap_or(md);
    md.replace('\n', &format!("\n{cont}"))
}

/// Marks that end inside source (`[[a link]]` underlined in part) taken to its ends: their delimiters would
/// break it.
fn around_source(mut spans: Vec<Span>) -> Vec<Span> {
    let source: Vec<(usize, usize)> = spans
        .iter()
        .filter(|s| s.mark == Mark::Raw)
        .map(|s| (s.start, s.end))
        .collect();
    let mut moved = false;
    for s in spans.iter_mut().filter(|s| s.mark != Mark::Raw) {
        let inside = |at: usize| source.iter().find(|(a, b)| *a < at && at < *b);
        if let Some((a, _)) = inside(s.start) {
            s.start = *a;
            moved = true;
        }
        if let Some((_, b)) = inside(s.end) {
            s.end = *b;
            moved = true;
        }
    }
    if moved {
        feuillet_core::spans::normalize(&mut spans);
    }
    spans
}

/// Renders text with marks. Lines are split at hard breaks (newlines outside raw source).
fn render(text: &str, spans: &[Span], esc: Escape, emph: Emphasis) -> String {
    let chars: Vec<char> = text.chars().collect();
    let raw_at = |i: usize| {
        spans
            .iter()
            .any(|s| s.mark == Mark::Raw && s.start <= i && i < s.end)
    };
    let mut out = String::new();
    let mut line_start = 0;
    for i in 0..=chars.len() {
        let is_break = i < chars.len() && chars[i] == '\n' && !raw_at(i);
        if i == chars.len() || is_break {
            let line_spans: Vec<Span> = spans
                .iter()
                .filter(|s| s.start < i && s.end > line_start)
                .map(|s| {
                    Span::new(
                        s.start.max(line_start) - line_start,
                        s.end.min(i) - line_start,
                        s.mark.clone(),
                    )
                })
                .collect();
            out.push_str(&render_line(&chars[line_start..i], &line_spans, esc, emph));
            if is_break {
                out.push_str("\\\n");
            }
            line_start = i + 1;
        }
    }
    out
}

/// Opening and closing delimiters of a mark.
fn delims(mark: &Mark, emph: Emphasis) -> (String, String) {
    let pair = |o: &str, c: &str| (o.to_owned(), c.to_owned());
    match (mark, emph) {
        (Mark::Bold, Emphasis::Markdown) => pair("**", "**"),
        (Mark::Italic, Emphasis::Markdown) => pair("*", "*"),
        (Mark::Strike, Emphasis::Markdown) => pair("~~", "~~"),
        (Mark::Highlight, Emphasis::Markdown) => pair("==", "=="),
        (Mark::Bold, Emphasis::Html) => pair("<strong>", "</strong>"),
        (Mark::Italic, Emphasis::Html) => pair("<em>", "</em>"),
        (Mark::Strike, Emphasis::Html) => pair("<s>", "</s>"),
        (Mark::Highlight, Emphasis::Html) => pair("<mark>", "</mark>"),
        (Mark::Underline, _) => pair("<u>", "</u>"),
        (Mark::Link(url), _) => ("[".to_owned(), format!("]({})", link_destination(url))),
        // Code and raw text are written per segment.
        (Mark::Code | Mark::Raw, _) => (String::new(), String::new()),
    }
}

fn link_destination(url: &str) -> String {
    let url = &literal_url(url);
    if url.is_empty() || url.contains([' ', '\t', '<', '>']) || url.contains(['(', ')']) {
        let escaped = url.replace('<', "\\<").replace('>', "\\>");
        format!("<{escaped}>")
    } else {
        url.to_owned()
    }
}

/// An address in which nothing is read as an escape or a character reference (`&copy;`).
fn literal_url(url: &str) -> String {
    let chars: Vec<char> = url.chars().collect();
    let mut out = String::with_capacity(url.len());
    for (i, c) in chars.iter().enumerate() {
        match c {
            '\\' if chars.get(i + 1).is_none_or(char::is_ascii_punctuation) => out.push_str("\\\\"),
            '&' if is_reference(&chars[i + 1..]) => out.push_str("&amp;"),
            c => out.push(*c),
        }
    }
    out
}

/// Whether `rest`, after a `&`, makes a character reference with it.
fn is_reference(rest: &[char]) -> bool {
    let name = |c: &&char| c.is_ascii_alphanumeric() || **c == '#';
    let len = rest.iter().take(32).take_while(name).count();
    len > 0 && rest.get(len) == Some(&';')
}

/// Whether a mark is written per segment, innermost (its text isn't escaped and can't hold other marks).
fn atomic(m: &Mark) -> bool {
    matches!(m, Mark::Code | Mark::Raw)
}

fn render_line(chars: &[char], spans: &[Span], esc: Escape, emph: Emphasis) -> String {
    let n = chars.len();
    let mut cuts: Vec<usize> = vec![0, n];
    for s in spans {
        cuts.push(s.start.min(n));
        cuts.push(s.end.min(n));
    }
    cuts.sort_unstable();
    cuts.dedup();

    let mut out = String::new();
    let mut stack: Vec<Mark> = Vec::new();
    let close_to = |stack: &mut Vec<Mark>, keep: usize, out: &mut String| {
        while stack.len() > keep {
            if let Some(m) = stack.pop() {
                out.push_str(&delims(&m, emph).1);
            }
        }
    };
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if a >= b {
            continue;
        }
        // Marks over this segment, outermost first: longer-running marks outside, atomic ones last.
        let mut active: Vec<&Span> = spans
            .iter()
            .filter(|s| s.start <= a && a < s.end && !atomic(&s.mark))
            .collect();
        active.sort_by(|x, y| y.end.cmp(&x.end).then(x.mark.cmp(&y.mark)));
        let keep = stack
            .iter()
            .zip(&active)
            .take_while(|(m, s)| **m == s.mark)
            .count();
        let keep = keep.min(
            stack
                .iter()
                .take_while(|m| active.iter().any(|s| s.mark == **m))
                .count(),
        );
        close_to(&mut stack, keep, &mut out);
        for s in active.iter().skip(stack.len()) {
            out.push_str(&delims(&s.mark, emph).0);
            stack.push(s.mark.clone());
        }
        let seg: String = chars[a..b].iter().collect();
        let marks: Vec<&Mark> = spans
            .iter()
            .filter(|s| s.start <= a && a < s.end && atomic(&s.mark))
            .map(|s| &s.mark)
            .collect();
        if marks.contains(&&Mark::Raw) {
            out.push_str(&seg);
        } else if marks.contains(&&Mark::Code) {
            out.push_str(&code_span(&seg));
        } else {
            out.push_str(&escape(chars, a, b, esc));
        }
    }
    close_to(&mut stack, 0, &mut out);
    out
}

fn code_span(s: &str) -> String {
    let longest = s.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest + 1);
    let all_spaces = s.chars().all(|c| c == ' ');
    let pad = !all_spaces
        && (s.starts_with('`') || s.ends_with('`') || (s.starts_with(' ') && s.ends_with(' ')));
    if pad {
        format!("{fence} {s} {fence}")
    } else {
        format!("{fence}{s}{fence}")
    }
}

/// Escapes the text chars `a..b` of a line (the whole line is passed for context).
fn escape(line: &[char], a: usize, b: usize, esc: Escape) -> String {
    let mut out = String::new();
    let first_text = line
        .iter()
        .position(|c| !c.is_whitespace())
        .unwrap_or(line.len());
    let last_text = line
        .iter()
        .rposition(|c| !c.is_whitespace())
        .map_or(0, |i| i + 1);
    let dollars = line.iter().filter(|c| **c == '$').count();
    for i in a..b {
        let c = line[i];
        let prev = i.checked_sub(1).map(|j| line[j]);
        let next = line.get(i + 1).copied();
        // Leading and trailing whitespace would be stripped by a parser: write it as character references.
        if c == ' ' || c == '\t' {
            if i < first_text || i >= last_text {
                out.push_str(if c == ' ' { "&#32;" } else { "&#9;" });
            } else {
                out.push(c);
            }
            continue;
        }
        let needs = match esc {
            // A pipe is only special in a table, where every one is escaped.
            Escape::Full => c.is_ascii_punctuation() && c != '|',
            Escape::Minimal => match c {
                '\\' | '`' | '*' | '~' => true,
                '_' => {
                    !(prev.is_some_and(char::is_alphanumeric)
                        && next.is_some_and(char::is_alphanumeric))
                }
                '<' => {
                    next.is_some_and(|n| n.is_ascii_alphabetic() || matches!(n, '/' | '!' | '?'))
                }
                '[' if i == first_text && next == Some('!') => true, // a callout, in a quote
                '[' => next == Some('[') || next == Some('^') || prev == Some('!'),
                // `:::` would open or close a fenced div.
                ':' => i == first_text && line[i..].starts_with(&[':'; 3]),
                '=' => prev == Some('=') || next == Some('='),
                '$' => dollars >= 2,
                '&' => is_reference(&line[i + 1..]),
                // `1.` or `1)` starting a line would make a list: escape the delimiter, not the digit.
                '.' | ')' => {
                    i > first_text
                        && line[first_text..i].iter().all(char::is_ascii_digit)
                        && next.is_none_or(|n| n == ' ' || n == '\t')
                }
                _ => i == first_text && line_start_special(&line[i..]),
            },
        };
        if needs {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Whether a line starting with `rest` would be read as a block marker: heading, quote, list item,
/// thematic break or setext underline.
fn line_start_special(rest: &[char]) -> bool {
    let c = rest[0];
    let next = rest.get(1).copied();
    match c {
        '#' | '>' => true,
        '-' | '+' | '*' => {
            next.is_none_or(|n| n == ' ' || n == '\t') || rest.iter().all(|x| *x == c || *x == ' ')
        }
        '=' => rest.iter().all(|x| *x == '=' || *x == ' '),
        _ => false,
    }
}
