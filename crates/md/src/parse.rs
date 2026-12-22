//! Markdown → model. Blocks the flat model represents become normal blocks; everything else becomes a
//! `Raw` block with its exact source lines, and unsupported inline syntax becomes text with a `Raw` mark
//! holding its source. Nothing in the file is dropped.

use comrak::nodes::{AstNode, ListType, NodeValue};
use comrak::{Arena, parse_document};
use feuillet_core::{BlockKind, Mark, NewBlock, Span};

use crate::options;

/// The result of parsing: the blocks, and the front matter if any (verbatim, with its delimiters).
#[derive(Debug, Default, PartialEq)]
pub struct Parsed {
    pub front_matter: Option<String>,
    pub blocks: Vec<NewBlock>,
}

/// Source text with line offsets, to slice nodes by their source positions.
struct Source<'s> {
    text: &'s str,
    /// Byte offset of the start of each line (line 1 is index 0).
    lines: Vec<usize>,
}

impl<'s> Source<'s> {
    fn new(text: &'s str) -> Self {
        let mut lines = vec![0];
        lines.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        Self { text, lines }
    }

    /// Whole lines `first..=last` (1-based), without the final newline.
    fn lines(&self, first: usize, last: usize) -> &'s str {
        let start = self
            .lines
            .get(first.wrapping_sub(1))
            .copied()
            .unwrap_or(self.text.len());
        let end = self.lines.get(last).map_or(self.text.len(), |e| e - 1);
        self.text.get(start..end.max(start)).unwrap_or("")
    }

    /// The source of an inline node, from its line/column positions (columns are 1-based bytes).
    fn span<'a>(&self, node: &'a AstNode<'a>) -> Option<&'s str> {
        let pos = node.data().sourcepos;
        if pos.start.line == 0 {
            return None;
        }
        let start = self.lines.get(pos.start.line - 1)? + pos.start.column - 1;
        let end = self.lines.get(pos.end.line - 1)? + pos.end.column;
        self.text.get(start..end)
    }
}

pub fn parse(markdown: &str) -> Parsed {
    let text = markdown.replace("\r\n", "\n");
    let src = Source::new(&text);
    let arena = Arena::new();
    let root = parse_document(&arena, &text, &options());
    let mut out = Parsed::default();
    // comrak moves footnote definitions to the end; keep the file's order.
    let mut nodes: Vec<_> = root.children().collect();
    nodes.sort_by_key(|n| n.data().sourcepos.start.line);
    let divs = fenced_divs(&src, &nodes);
    let mut div = divs.iter().peekable();
    // The first line of the div already written out.
    let mut written = None;
    for node in nodes {
        let line = node.data().sourcepos.start.line;
        while div.next_if(|d| d.1 < line).is_some() {}
        if let Some(&&(first, last)) = div.peek()
            && first <= line
        {
            // A Pandoc fenced div, which the model doesn't represent: its lines stay as written.
            if written != Some(first) {
                written = Some(first);
                out.blocks
                    .push(NewBlock::new(BlockKind::Raw, src.lines(line, last)));
            }
            continue;
        }
        let value = node.data().value.clone();
        match value {
            NodeValue::FrontMatter(fm) => out.front_matter = Some(fm),
            NodeValue::List(_) => match list_blocks(node, 0, &src) {
                Some(items) => out.blocks.extend(items),
                None => out.blocks.push(raw(node, &src)),
            },
            NodeValue::BlockQuote => match quote_blocks(node, &src) {
                Some(paras) => out.blocks.extend(paras),
                None => out.blocks.push(raw(node, &src)),
            },
            _ => out
                .blocks
                .push(simple_block(node, &src).unwrap_or_else(|| raw(node, &src))),
        }
    }
    out
}

/// The top-level Pandoc fenced divs (`::: {#refs}` … `:::`, nested ones inside), as line ranges
/// (1-based, inclusive), each widened to the end of the last node it holds. Lines inside code blocks are
/// not fences, and an opening fence without a closing one is not a div.
fn fenced_divs<'a>(src: &Source<'_>, nodes: &[&'a AstNode<'a>]) -> Vec<(usize, usize)> {
    let lines = src.lines.len();
    let code: Vec<(usize, usize)> = nodes
        .iter()
        .filter(|n| {
            matches!(
                n.data().value,
                NodeValue::CodeBlock(_) | NodeValue::HtmlBlock(_)
            )
        })
        .map(|n| (n.data().sourcepos.start.line, n.data().sourcepos.end.line))
        .collect();
    let in_code = |l: usize| code.iter().any(|&(a, b)| a <= l && l <= b);
    let line = |l: usize| src.lines(l, l);
    let mut divs = Vec::new();
    let mut l = 1;
    while l <= lines {
        if in_code(l) || !opens_div(line(l)) {
            l += 1;
            continue;
        }
        let mut depth = 1;
        let close = (l + 1..=lines).find(|&m| {
            if in_code(m) {
                return false;
            }
            if opens_div(line(m)) {
                depth += 1;
            } else if closes_div(line(m)) {
                depth -= 1;
            }
            depth == 0
        });
        let Some(close) = close else {
            l += 1;
            continue;
        };
        // A node that starts inside and runs past the closing fence (no blank line after it).
        let end = nodes
            .iter()
            .map(|n| n.data().sourcepos)
            .filter(|p| (l..=close).contains(&p.start.line))
            .map(|p| p.end.line)
            .fold(close, usize::max);
        divs.push((l, end));
        l = end + 1;
    }
    divs
}

/// `::: {attributes}` or `::: class`, optionally followed by more colons.
fn opens_div(line: &str) -> bool {
    let rest = line.trim_start_matches(':');
    if line.len() - rest.len() < 3 {
        return false;
    }
    let attrs = rest.trim().trim_end_matches(':').trim_end();
    if let Some(inner) = attrs.strip_prefix('{') {
        inner.ends_with('}')
    } else {
        !attrs.is_empty()
            && attrs
                .chars()
                .all(|c| c.is_alphanumeric() || "-_.".contains(c))
    }
}

/// A line of only colons (at least three).
fn closes_div(line: &str) -> bool {
    let t = line.trim_end();
    t.len() >= 3 && t.chars().all(|c| c == ':')
}

/// A paragraph, heading or thematic break; `None` for anything else.
fn simple_block<'a>(node: &'a AstNode<'a>, src: &Source<'_>) -> Option<NewBlock> {
    let value = node.data().value.clone();
    let kind = match value {
        NodeValue::Paragraph => BlockKind::Paragraph,
        NodeValue::Heading(h) => BlockKind::Heading(h.level),
        NodeValue::ThematicBreak(_) => return Some(NewBlock::new(BlockKind::Divider, "")),
        _ => return None,
    };
    let (text, spans) = inlines(node, src);
    let text = if matches!(kind, BlockKind::Heading(_)) {
        text.replace('\n', " ")
    } else {
        text
    };
    Some(NewBlock::new(kind, text).spans(spans))
}

fn raw<'a>(node: &'a AstNode<'a>, src: &Source<'_>) -> NewBlock {
    let pos = node.data().sourcepos;
    NewBlock::new(BlockKind::Raw, src.lines(pos.start.line, pos.end.line))
}

/// The items of a list as flat blocks, or `None` if an item holds more than one paragraph followed by
/// nested lists, or the list doesn't start at 1 (those stay raw).
fn list_blocks<'a>(list: &'a AstNode<'a>, indent: u8, src: &Source<'_>) -> Option<Vec<NewBlock>> {
    let NodeValue::List(info) = list.data().value.clone() else {
        return None;
    };
    let ordered = info.list_type == ListType::Ordered;
    if ordered && info.start != 1 {
        return None;
    }
    let mut out = Vec::new();
    for item in list.children() {
        let checked = match item.data().value.clone() {
            NodeValue::Item(_) => None,
            NodeValue::TaskItem(t) => Some(t.symbol.is_some()),
            _ => return None,
        };
        let mut children = item.children().peekable();
        let (text, spans) = match children.peek().map(|c| c.data().value.clone()) {
            Some(NodeValue::Paragraph) => {
                let first = children.next()?;
                inlines(first, src)
            }
            _ => (String::new(), Vec::new()),
        };
        out.push(
            NewBlock::new(BlockKind::ListItem { ordered, checked }, text)
                .spans(spans)
                .indent(indent),
        );
        for child in children {
            if !matches!(child.data().value, NodeValue::List(_)) {
                return None;
            }
            out.extend(list_blocks(child, indent.checked_add(1)?, src)?);
        }
    }
    Some(out)
}

/// A quote made only of paragraphs, as one quote block per paragraph.
fn quote_blocks<'a>(quote: &'a AstNode<'a>, src: &Source<'_>) -> Option<Vec<NewBlock>> {
    quote
        .children()
        .map(|c| match c.data().value {
            NodeValue::Paragraph => {
                let (text, spans) = inlines(c, src);
                Some(NewBlock::new(BlockKind::Quote, text).spans(spans))
            }
            _ => None,
        })
        .collect()
}

/// The text and marks of a block's inline content.
fn inlines<'a>(node: &'a AstNode<'a>, src: &Source<'_>) -> (String, Vec<Span>) {
    let mut w = InlineWriter::default();
    for child in node.children() {
        w.node(child, src);
    }
    let spans = crate::canonical_spans(&w.text, w.spans);
    (w.text, spans)
}

#[derive(Default)]
struct InlineWriter {
    text: String,
    len: usize,
    spans: Vec<Span>,
    /// Marks open around the current position, with where they started.
    open: Vec<(Mark, usize)>,
}

impl InlineWriter {
    fn push(&mut self, s: &str) {
        self.text.push_str(s);
        self.len += s.chars().count();
    }

    fn with_mark(&mut self, mark: Mark, f: impl FnOnce(&mut Self)) {
        let start = self.len;
        f(self);
        self.spans.push(Span::new(start, self.len, mark));
    }

    fn raw(&mut self, source: &str) {
        // Continuation lines of a multi-line inline carry the container's indentation or `>`; drop it, the
        // writer adds it back.
        let joined = source
            .split('\n')
            .enumerate()
            .map(|(i, l)| {
                if i == 0 {
                    l
                } else {
                    l.trim_start_matches([' ', '\t', '>']).trim_start()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        self.with_mark(Mark::Raw, |w| w.push(&joined));
    }

    fn children<'a>(&mut self, node: &'a AstNode<'a>, src: &Source<'_>) {
        for c in node.children() {
            self.node(c, src);
        }
    }

    fn node<'a>(&mut self, node: &'a AstNode<'a>, src: &Source<'_>) {
        let value = node.data().value.clone();
        match value {
            NodeValue::Text(t) => self.push(&t),
            NodeValue::SoftBreak => self.push(" "),
            NodeValue::LineBreak => self.push("\n"),
            NodeValue::Code(c) => self.with_mark(Mark::Code, |w| w.push(&c.literal)),
            NodeValue::Emph(_) => self.with_mark(Mark::Italic, |w| w.children(node, src)),
            NodeValue::Strong(_) => self.with_mark(Mark::Bold, |w| w.children(node, src)),
            NodeValue::Strikethrough(_) => self.with_mark(Mark::Strike, |w| w.children(node, src)),
            NodeValue::Highlight => self.with_mark(Mark::Highlight, |w| w.children(node, src)),
            NodeValue::Link(l) => {
                let source = src.span(node).unwrap_or("");
                // Plain `[text](url)` links become a mark; autolinks, titled and reference links stay as
                // written.
                let plain = l.title.is_empty() && source.starts_with('[') && source.ends_with(')');
                if plain {
                    self.with_mark(Mark::Link(l.url.clone()), |w| w.children(node, src));
                } else {
                    self.raw(source);
                }
            }
            NodeValue::HtmlInline(h) => {
                let tag = h.trim().to_ascii_lowercase();
                if let Some(mark) = html_mark(&tag, true) {
                    self.open.push((mark, self.len));
                } else if let Some(mark) = html_mark(&tag, false)
                    && let Some(i) = self.open.iter().rposition(|(m, _)| *m == mark)
                {
                    let (mark, start) = self.open.remove(i);
                    self.spans.push(Span::new(start, self.len, mark));
                } else {
                    self.raw(&h);
                }
            }
            _ => {
                let source = src
                    .span(node)
                    .map(str::to_owned)
                    .unwrap_or_else(|| fallback(node));
                self.raw(&source);
            }
        }
    }
}

/// The mark of an HTML formatting tag: `<u>`, `<strong>`, `<em>`, `<s>`, `<mark>` (and their closing
/// tags when `opening` is false). The writer uses these when Markdown delimiters can't express a mark.
fn html_mark(tag: &str, opening: bool) -> Option<Mark> {
    let name = if opening {
        tag.strip_prefix('<')?.strip_suffix('>')?
    } else {
        tag.strip_prefix("</")?.strip_suffix('>')?
    };
    match name {
        "u" => Some(Mark::Underline),
        "strong" | "b" => Some(Mark::Bold),
        "em" | "i" => Some(Mark::Italic),
        "s" | "del" => Some(Mark::Strike),
        "mark" => Some(Mark::Highlight),
        _ => None,
    }
}

/// Markdown for an inline node without usable source positions, from comrak's formatter.
fn fallback<'a>(node: &'a AstNode<'a>) -> String {
    let mut out = String::new();
    if comrak::format_commonmark(node, &options(), &mut out).is_err() {
        return String::new();
    }
    out.trim_end_matches('\n').to_owned()
}
