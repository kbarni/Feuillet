//! Model → canonical Markdown.
//!
//! The same document always gives the same bytes. Blocks are separated by a blank line, list items by a
//! newline, consecutive quote paragraphs share one quote. Inline text is escaped as little as possible;
//! each block's inline Markdown is then parsed back, and if it doesn't give the same text and marks, it is
//! written again with full escaping, and finally with HTML tags for emphasis, which always parse back.

use feuillet_core::{BlockKind, Document, Mark, NewBlock, Span};

use crate::canonical_spans;

/// A block as the writer sees it.
struct BlockRef<'a> {
    kind: &'a BlockKind,
    text: &'a str,
    spans: &'a [Span],
    indent: u8,
}

/// Writes a document as Markdown.
pub fn write(doc: &Document) -> String {
    let blocks: Vec<BlockRef<'_>> = doc
        .blocks()
        .iter()
        .map(|b| BlockRef {
            kind: &b.kind,
            text: &b.text,
            spans: &b.spans,
            indent: b.indent,
        })
        .collect();
    write_refs(doc.front_matter.as_deref(), &blocks)
}

/// Writes blocks (and optional verbatim front matter) as Markdown.
pub fn write_blocks(front_matter: Option<&str>, blocks: &[NewBlock]) -> String {
    let refs: Vec<BlockRef<'_>> = blocks
        .iter()
        .map(|b| BlockRef {
            kind: &b.kind,
            text: &b.text,
            spans: &b.spans,
            indent: b.indent,
        })
        .collect();
    write_refs(front_matter, &refs)
}

/// One list level: whether it is ordered, the last number used, and the column its items' text starts at.
struct Level {
    ordered: bool,
    number: usize,
    content_col: usize,
}

fn write_refs(front_matter: Option<&str>, blocks: &[BlockRef<'_>]) -> String {
    let mut out = String::new();
    if let Some(fm) = front_matter {
        out.push_str(fm);
        if !out.ends_with('\n') {
            out.push('\n');
        }
    }
    let mut levels: Vec<Level> = Vec::new();
    let mut prev: Option<&BlockKind> = None;
    for b in blocks {
        // Empty paragraphs and quotes have no Markdown form (a lone line break counts as empty).
        let empty = *b.kind != BlockKind::Raw && collapse_breaks(b.text, b.spans).0.is_empty();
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
            BlockKind::Paragraph => out.push_str(&inline(b.text, b.spans, "")),
            BlockKind::Heading(level) => {
                let text = b.text.replace('\n', " ");
                out.push_str(&"#".repeat(usize::from((*level).clamp(1, 6))));
                out.push(' ');
                out.push_str(&escape_heading_end(&inline(&text, b.spans, "")));
            }
            BlockKind::Quote => {
                out.push_str("> ");
                out.push_str(&inline(b.text, b.spans, "> "));
            }
            // `---` on the first line would open front matter.
            BlockKind::Divider if out.is_empty() => out.push_str("***"),
            BlockKind::Divider => out.push_str("---"),
            BlockKind::Raw => out.push_str(b.text),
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
                let pad = " ".repeat(l.content_col);
                out.push_str(&" ".repeat(marker_col));
                out.push_str(&marker);
                match checked {
                    Some(true) => out.push_str(" [x]"),
                    Some(false) => out.push_str(" [ ]"),
                    None => {}
                }
                if !empty {
                    out.push(' ');
                    out.push_str(&inline(b.text, b.spans, &pad));
                }
            }
        }
        prev = Some(b.kind);
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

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
    let spans = canonical_spans(text, spans);
    let mut fallback = None;
    for (esc, emph) in [
        (Escape::Minimal, Emphasis::Markdown),
        (Escape::Full, Emphasis::Markdown),
        (Escape::Full, Emphasis::Html),
    ] {
        let md = render(text, &spans, esc, emph);
        if verify(&md, text, &spans) {
            return md.replace('\n', &format!("\n{cont}"));
        }
        fallback.get_or_insert(md);
    }
    fallback
        .unwrap_or_default()
        .replace('\n', &format!("\n{cont}"))
}

/// Whether `md`, parsed as a paragraph, gives back `text` with `spans`.
fn verify(md: &str, text: &str, spans: &[Span]) -> bool {
    let parsed = crate::parse(md);
    match parsed.blocks.as_slice() {
        [] => text.is_empty(),
        [b] => b.kind == BlockKind::Paragraph && b.text == text && b.spans == spans,
        _ => false,
    }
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
    if url.is_empty() || url.contains([' ', '\t', '<', '>']) || url.contains(['(', ')']) {
        let escaped = url
            .replace('\\', "\\\\")
            .replace('<', "\\<")
            .replace('>', "\\>");
        format!("<{escaped}>")
    } else {
        url.to_owned()
    }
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
            Escape::Full => c.is_ascii_punctuation(),
            Escape::Minimal => match c {
                '\\' | '`' | '*' | '~' => true,
                '_' => {
                    !(prev.is_some_and(char::is_alphanumeric)
                        && next.is_some_and(char::is_alphanumeric))
                }
                '<' => {
                    next.is_some_and(|n| n.is_ascii_alphabetic() || matches!(n, '/' | '!' | '?'))
                }
                '[' => next == Some('[') || next == Some('^') || prev == Some('!'),
                '=' => prev == Some('=') || next == Some('='),
                '$' => dollars >= 2,
                '&' => {
                    let rest: String = line[i + 1..].iter().take(32).collect();
                    let name: String = rest
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == '#')
                        .collect();
                    !name.is_empty() && rest[name.len()..].starts_with(';')
                }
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
