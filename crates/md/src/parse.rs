//! Markdown → model. Blocks the flat model represents become normal blocks; everything else becomes a
//! `Raw` block with its exact source lines, and unsupported inline syntax becomes text with a `Raw` mark
//! holding its source. Nothing in the file is dropped: lines comrak gives no node for are kept as raw too.

use comrak::nodes::{AstNode, ListType, NodeValue};
use comrak::{Arena, parse_document};
use feuillet_core::table::{self, CELL_BREAK};
use feuillet_core::{Attrs, BlockKind, Mark, NewBlock, Span};

use crate::{containers, grid, options, tables};

/// The result of parsing: the blocks, and the front matter if any (verbatim, with its delimiters).
#[derive(Debug, Default, PartialEq)]
pub struct Parsed {
    pub front_matter: Option<String>,
    pub blocks: Vec<NewBlock>,
}

/// Source text with line offsets, to slice nodes by their source positions.
pub(crate) struct Source<'s> {
    text: &'s str,
    /// Byte offset of the start of each line (line 1 is index 0).
    lines: Vec<usize>,
    /// Check that pictures and tables come back the same after a save (off while checking one).
    check: bool,
    /// The lines after this one aren't the file's.
    count: usize,
}

impl<'s> Source<'s> {
    fn new(text: &'s str) -> Self {
        let mut lines = vec![0];
        lines.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        Self {
            text,
            lines,
            check: true,
            count: usize::MAX,
        }
    }

    /// Whole lines `first..=last` (1-based), without the final newline.
    pub(crate) fn lines(&self, first: usize, last: usize) -> &'s str {
        let start = self
            .lines
            .get(first.wrapping_sub(1))
            .copied()
            .unwrap_or(self.text.len());
        let last = last.min(self.count);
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
    parse_blocks(&text, true)
}

/// The text and marks of `source` when it is exactly one paragraph (or nothing).
pub(crate) fn parse_paragraph(source: &str) -> Option<(String, Vec<Span>)> {
    if source.is_empty() {
        return Some((String::new(), Vec::new()));
    }
    if source.trim_start().starts_with("<!--") {
        // At the start of a line a comment is an HTML block; after a letter it is part of the text.
        let (text, mut spans) = parse_paragraph(&format!("x{}", source.trim_start()))?;
        for s in &mut spans {
            (s.start, s.end) = (s.start.saturating_sub(1), s.end - 1);
        }
        return Some((text.strip_prefix('x')?.to_owned(), spans));
    }
    let full = with_footnotes(source, "");
    let arena = Arena::new();
    let root = parse_document(&arena, &full, &options(false));
    let last = source.split('\n').count();
    let mut nodes = root
        .children()
        .filter(|n| n.data().sourcepos.start.line <= last);
    let first = nodes.next()?;
    let covers = first.data().sourcepos.end.line == last;
    if nodes.next().is_some() || !covers || !matches!(first.data().value, NodeValue::Paragraph) {
        return None;
    }
    Some(inlines(first, &Source::new(&full)))
}

/// `text` followed by a use and a definition of every footnote label in it. comrak drops definitions
/// nothing refers to, and reads references without a definition (all of them, inside a callout or a
/// single block) as plain text. `closer` is the line put in between, to end what `text` leaves open.
fn with_footnotes(text: &str, closer: &str) -> String {
    let labels = containers::labels(text);
    if labels.is_empty() {
        return text.to_owned();
    }
    let mut out = format!("{}\n{closer}\n\n", text.trim_end_matches('\n'));
    for l in &labels {
        out.push_str(&format!("[^{l}] "));
    }
    out.push('\n');
    for l in &labels {
        out.push_str(&format!("\n[^{l}]: x\n"));
    }
    out
}

/// A line that ends any HTML block that doesn't end at a blank line (a comment, a script…).
const HTML_CLOSER: &str = "--></script></style></pre></textarea>?>]]>";

/// A fence that closes any code block of `text` fenced with `c`.
fn fence(text: &str, c: &str) -> Option<String> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim_start();
            let n = l.len() - l.trim_start_matches(c).len();
            (n >= 3).then_some(n)
        })
        .max()
        .map(|n| c.repeat(n))
}

/// The line to put after source that would take in the blocks after it: a code fence or an HTML block it
/// leaves open. `None` when it ends by itself.
pub(crate) fn missing_end(source: &str) -> Option<String> {
    if !["```", "~~~", "<"].iter().any(|c| source.contains(c)) {
        return None;
    }
    let ends = |closer: &str| {
        let full = format!("{source}\n{closer}\n\nx");
        let arena = Arena::new();
        let root = parse_document(&arena, &full, &options(false));
        let last = full.split('\n').count();
        root.children().any(|n| {
            n.data().sourcepos.start.line == last && matches!(n.data().value, NodeValue::Paragraph)
        })
    };
    if ends("") {
        return None;
    }
    let html = [
        "-->",
        "</script>",
        "</style>",
        "</pre>",
        "</textarea>",
        "?>",
        "]]>",
        ">",
    ];
    [fence(source, "`"), fence(source, "~")]
        .into_iter()
        .flatten()
        .chain(html.map(str::to_owned))
        .find(|c| ends(c))
}

fn parse_blocks(text: &str, front: bool) -> Parsed {
    parse_checked(text, front, true)
}

fn parse_checked(text: &str, front: bool, check: bool) -> Parsed {
    // Something left open at the end (a code fence, a comment) would swallow what is added: close it.
    [
        Some(String::new()),
        fence(text, "`"),
        fence(text, "~"),
        Some(HTML_CLOSER.to_owned()),
    ]
    .into_iter()
    .flatten()
    .find_map(|closer| parse_nodes(text, &with_footnotes(text, &closer), front, check))
    .or_else(|| parse_nodes(text, text, front, check))
    .unwrap_or_default()
}

/// Stands for a formula, a fenced div or a grid table while the rest of the file is parsed (a private-use char).
const MASK: &str = "\u{F0000}";

/// Reads `full`, which is `text` possibly followed by other lines, and returns the blocks of `text`.
/// `None` when a block of `text` runs into the lines after it.
///
/// Display math, fenced divs and grid tables, which comrak doesn't know, are found first and masked, so that what they
/// hold (a formula line like `- b`) can't open a list that takes in the blocks after them.
fn parse_nodes(text: &str, full: &str, front: bool, check: bool) -> Option<Parsed> {
    let count = text.trim_end_matches('\n').split('\n').count();
    let original = Source::new(full);
    let mut masked = full.to_owned();
    let mut special: Vec<(usize, usize, NewBlock)> = Vec::new();
    loop {
        let found = {
            let src = Source::new(&masked);
            let arena = Arena::new();
            let root = parse_document(&arena, &masked, &options(front));
            let nodes: Vec<_> = root.children().collect();
            let places = Places::of(&nodes, count);
            let divs = fenced_divs(&src, &places, count);
            let maths = math_blocks(&src, &places, &divs, count);
            let div = |&(a, b): &(usize, usize)| {
                (a, b, NewBlock::new(BlockKind::Raw, original.lines(a, b)))
            };
            let mut found: Vec<_> = divs.iter().map(div).chain(maths).collect();
            found.extend(grid_tables(&src, &nodes, &original, count, check));
            found.sort_by_key(|f| f.0);
            // One at a time when they depend on each other: the next pass finds the others.
            let mut last = 0;
            found.retain(|f| {
                let ok = f.0 > last;
                last = last.max(f.1);
                ok
            });
            found
        };
        if found.is_empty() {
            break;
        }
        let mut lines: Vec<&str> = masked.split('\n').collect();
        for (a, b, _) in &found {
            lines[a - 1..*b].fill("");
            lines[a - 1] = MASK;
        }
        masked = lines.join("\n");
        special.extend(found);
    }
    special.sort_by_key(|s| s.0);
    // A div can hold a formula found before it: keep the outer one.
    let mut last = 0;
    special.retain(|s| {
        let ok = s.0 > last;
        last = last.max(s.1);
        ok
    });
    build(
        &masked,
        full.len() != text.len(),
        count,
        special,
        front,
        check,
    )
}

fn build(
    full: &str,
    added_lines: bool,
    count: usize,
    special: Vec<(usize, usize, NewBlock)>,
    front: bool,
    check: bool,
) -> Option<Parsed> {
    let mut src = Source::new(full);
    src.check = check;
    src.count = count;
    let arena = Arena::new();
    let root = parse_document(&arena, full, &options(front));
    let mut out = Parsed::default();
    // comrak moves footnote definitions to the end; keep the file's order.
    let mut nodes: Vec<_> = root.children().collect();
    nodes.sort_by_key(|n| n.data().sourcepos.start.line);
    if added_lines {
        // The closing line, a blank one, then the paragraph of references.
        let added = nodes.iter().any(|n| {
            n.data().sourcepos.start.line == count + 3
                && matches!(n.data().value, NodeValue::Paragraph)
        });
        let runs_over = nodes.iter().any(|n| {
            let p = n.data().sourcepos;
            p.start.line <= count && p.end.line > count + 1
        });
        if !added || runs_over {
            return None;
        }
        nodes.retain(|n| n.data().sourcepos.start.line <= count);
    }
    let mut special = special.into_iter().peekable();
    // Lines up to here are in `out`.
    let mut done = 0;
    for (i, &node) in nodes.iter().enumerate() {
        let pos = node.data().sourcepos;
        let (line, mut end) = (pos.start.line, pos.end.line.clamp(pos.start.line, count));
        while let Some((a, b, block)) = special.next_if(|s| s.0 <= line) {
            keep_uncovered(&mut out, &src, done + 1, a - 1);
            out.blocks.push(block);
            done = done.max(b);
        }
        if line <= done {
            // Inside a special block.
            continue;
        }
        keep_uncovered(&mut out, &src, done + 1, line - 1);
        let value = node.data().value.clone();
        match value {
            NodeValue::FrontMatter(fm) => out.front_matter = Some(fm),
            // comrak takes the notes defined in a list or a quote out of it: the source has them.
            NodeValue::List(_) | NodeValue::BlockQuote
                if !looks_like_callout(node, &src)
                    && src.lines(line, end).split('\n').any(defines_footnote) =>
            {
                out.blocks.push(raw(node, &src));
            }
            NodeValue::List(_) => match list_blocks(node, 0, &src) {
                Some(items) => out.blocks.extend(items),
                None => out.blocks.push(raw(node, &src)),
            },
            NodeValue::BlockQuote | NodeValue::Alert(_) => {
                let plain =
                    || (!looks_like_callout(node, &src)).then(|| quote_blocks(node, &src))?;
                match callout(node, &src).or_else(plain) {
                    Some(blocks) => out.blocks.extend(blocks),
                    None => out.blocks.push(raw(node, &src)),
                }
            }
            NodeValue::FootnoteDefinition(_) => match footnote(node, &src) {
                Some(blocks) => out.blocks.extend(blocks),
                None => out.blocks.push(raw(node, &src)),
            },
            NodeValue::Table(_) => out.blocks.push(
                tables::read(node, &src)
                    .filter(|b| !src.check || survives(b))
                    .unwrap_or_else(|| raw(node, &src)),
            ),
            NodeValue::HtmlBlock(_) => {
                let next = nodes.get(i + 1).copied();
                match after_comment(node, next, &src) {
                    Some((block, joined)) => {
                        out.blocks.push(block);
                        if let Some(n) = next.filter(|_| joined) {
                            end = n.data().sourcepos.end.line.min(count);
                        }
                    }
                    None => out.blocks.push(raw(node, &src)),
                }
            }
            _ => {
                // The caption of the table just above.
                if let Some(NewBlock {
                    kind: BlockKind::Table(t),
                    ..
                }) = out.blocks.last_mut()
                    && t.caption.is_empty()
                    && t.attrs.is_empty()
                    && matches!(node.data().value, NodeValue::Paragraph)
                    && let Some((caption, attrs)) = tables::read_caption(src.lines(line, end))
                {
                    t.caption = caption;
                    t.attrs = attrs;
                } else {
                    out.blocks
                        .push(simple_block(node, &src).unwrap_or_else(|| raw(node, &src)));
                }
            }
        }
        done = done.max(end);
    }
    for (a, b, block) in special {
        keep_uncovered(&mut out, &src, done + 1, a - 1);
        out.blocks.push(block);
        done = done.max(b);
    }
    keep_uncovered(&mut out, &src, done + 1, count);
    Some(out)
}

/// Keeps lines the parser gave no block for (a second definition of the same footnote…) as raw source.
fn keep_uncovered(out: &mut Parsed, src: &Source<'_>, first: usize, last: usize) {
    if first > last {
        return;
    }
    let lines = src.lines(first, last);
    if !lines.trim().is_empty() {
        let text = lines.trim_matches('\n').trim_end();
        out.blocks.push(NewBlock::new(BlockKind::Raw, text));
    }
}

/// Whether a block comes back the same after a save.
fn survives(block: &NewBlock) -> bool {
    let md = crate::write_blocks(None, std::slice::from_ref(block));
    parse_checked(&md, false, false).blocks == std::slice::from_ref(block)
}

/// Moves blocks one level down, into a callout or a footnote definition.
fn nested(blocks: Vec<NewBlock>) -> impl Iterator<Item = NewBlock> {
    blocks.into_iter().map(|b| {
        let depth = b.depth.saturating_add(1);
        b.depth(depth)
    })
}

fn callout<'a>(node: &'a AstNode<'a>, src: &Source<'_>) -> Option<Vec<NewBlock>> {
    let pos = node.data().sourcepos;
    let lines = containers::unquote(src.lines(pos.start.line, pos.end.line))?;
    let (kind, folded, title) = containers::callout_head(lines.first()?)?;
    let (text, spans) = parse_paragraph(title)?;
    let kind = BlockKind::Callout {
        kind: kind.to_owned(),
        folded,
    };
    let mut out = vec![NewBlock::new(kind, text).spans(spans)];
    out.extend(nested(parse_blocks(&lines[1..].join("\n"), false).blocks));
    Some(out)
}

/// Whether a quote starts with `[!kind]`: when it can't be read as a callout, it stays raw.
fn looks_like_callout<'a>(node: &'a AstNode<'a>, src: &Source<'_>) -> bool {
    let line = node.data().sourcepos.start.line;
    matches!(node.data().value, NodeValue::Alert(_))
        || containers::unquote(src.lines(line, line))
            .is_some_and(|l| l.iter().any(|l| containers::callout_head(l).is_some()))
}

fn footnote<'a>(node: &'a AstNode<'a>, src: &Source<'_>) -> Option<Vec<NewBlock>> {
    let pos = node.data().sourcepos;
    let lines: Vec<&str> = src
        .lines(pos.start.line, pos.end.line)
        .trim_end()
        .split('\n')
        .collect();
    let (label, first) = containers::footnote_head(lines.first()?)?;
    let mut inner = vec![first.to_owned()];
    inner.extend(containers::unindent(&lines[1..])?);
    // The first paragraph is the block's own text.
    let end = inner
        .iter()
        .position(|l| l.trim().is_empty())
        .unwrap_or(inner.len());
    let (text, spans) = parse_paragraph(&inner[..end].join("\n"))?;
    let kind = BlockKind::FootnoteDef {
        label: label.to_owned(),
    };
    let mut out = vec![NewBlock::new(kind, text).spans(spans)];
    out.extend(nested(parse_blocks(&inner[end..].join("\n"), false).blocks));
    Some(out)
}

/// What each line of the file is to the parser, looked up while going through the lines one by one.
struct Places {
    /// A block starts there.
    starts: Vec<bool>,
    /// In a block, after its first line.
    inside: Vec<bool>,
    /// In a code or HTML block, where nothing else is recognised.
    code: Vec<bool>,
}

impl Places {
    /// The places of the lines up to `count`, and of the one after.
    fn of<'a>(nodes: &[&'a AstNode<'a>], count: usize) -> Self {
        let none = vec![false; count + 2];
        let mut p = Self {
            starts: none.clone(),
            inside: none.clone(),
            code: none,
        };
        for n in nodes {
            let data = n.data();
            let (first, last) = (data.sourcepos.start.line, data.sourcepos.end.line);
            if first > count + 1 {
                continue;
            }
            let last = last.min(count + 1);
            p.starts[first] = true;
            if first < last {
                p.inside[first + 1..=last].fill(true);
            }
            let code = matches!(
                data.value,
                NodeValue::CodeBlock(_) | NodeValue::HtmlBlock(_)
            );
            if code && first <= last {
                p.code[first..=last].fill(true);
            }
        }
        p
    }
}

/// Whether a line defines a footnote (`[^1]: …`), possibly in a quote or a list.
fn defines_footnote(line: &str) -> bool {
    let marker = |c: char| c.is_whitespace() || c.is_ascii_digit() || ">-*+.)".contains(c);
    let label = line
        .trim_start_matches(marker)
        .strip_prefix("[^")
        .and_then(|r| r.split_once("]:"));
    label.is_some_and(|(label, _)| !label.is_empty() && !label.contains([']', '[', ' ']))
}

/// Display math on its own (`$$ … $$ {#eq:x}`, between blank lines), as line ranges with their block. Found
/// line by line: to comrak it is part of a paragraph, which a formula line like `- b` would end.
fn math_blocks(
    src: &Source<'_>,
    places: &Places,
    divs: &[(usize, usize)],
    count: usize,
) -> Vec<(usize, usize, NewBlock)> {
    let mut in_div = vec![false; count + 1];
    for &(a, b) in divs {
        in_div[a..=b].fill(true);
    }
    let blank = |l: usize| l == 0 || l > count || src.lines(l, l).trim().is_empty();
    // A block can also start or end right against a list, a code block…
    // or a footnote definition: the parser has no node for one that is unused or repeated.
    let definition = |l: usize| {
        let line = src.lines(l, l).trim_start();
        let label = line.strip_prefix("[^").and_then(|r| r.split_once("]:"));
        label.is_some_and(|(label, _)| !label.is_empty() && !label.contains([']', '[', ' ']))
    };
    let starts = |l: usize| places.starts[l] || definition(l);
    let mut out = Vec::new();
    let mut l = 1;
    while l <= count {
        let first = src.lines(l, l);
        let start = first.trim_start_matches(' ');
        if !start.starts_with("$$")
            || places.inside[l]
            || first.len() - start.len() > 3
            || !(blank(l - 1) || starts(l))
            || places.code[l]
            || in_div[l]
        {
            l += 1;
            continue;
        }
        let mut last = l;
        for m in (l..=count).take_while(|&m| m == l || !blank(m)) {
            if !(blank(m + 1) || starts(m + 1)) {
                continue;
            }
            let body = src.lines(l, m).trim();
            let (body, attrs) = match Attrs::split_trailing(body) {
                Some((b, a)) if b.ends_with("$$") => (b, a),
                _ => (body, Attrs::default()),
            };
            if let Some(tex) = body
                .strip_prefix("$$")
                .and_then(|b| b.strip_suffix("$$"))
                .filter(|t| !t.contains("$$") && !t.contains(MASK))
            {
                let block = NewBlock::new(BlockKind::Math { attrs }, tex.trim());
                out.push((l, m, block));
                last = m;
                break;
            }
        }
        l = last + 1;
    }
    out
}

/// The grid tables, with the caption of those that stay raw, as line ranges (1-based, inclusive).
fn grid_tables<'a>(
    src: &Source<'_>,
    nodes: &[&'a AstNode<'a>],
    original: &Source<'_>,
    count: usize,
    check: bool,
) -> Vec<(usize, usize, NewBlock)> {
    let mut out = Vec::new();
    let mut done = 0;
    for n in nodes {
        let first = n.data().sourcepos.start.line;
        if first <= done || first > count || !matches!(n.data().value, NodeValue::Paragraph) {
            continue;
        }
        let Some(height) = grid::height((first..=count).map(|l| src.lines(l, l))) else {
            continue;
        };
        let mut last = first + height - 1;
        let block = grid::read(original.lines(first, last)).filter(|b| !check || survives(b));
        let block = block.unwrap_or_else(|| {
            // Its caption is part of it: alone, it would be written as text.
            let blank = |l: usize| src.lines(l, l).trim().is_empty();
            let next = (last + 1..=count).find(|l| !blank(*l));
            if let Some(from) = next.filter(|l| src.lines(*l, *l).starts_with(": ")) {
                last = (from..=count)
                    .take_while(|l| !blank(*l))
                    .last()
                    .unwrap_or(from);
            }
            NewBlock::new(BlockKind::Raw, original.lines(first, last))
        });
        out.push((first, last, block));
        done = last;
    }
    out
}

/// Whether a paragraph in a list or a quote is the drawing of a table: read as text, it would be lost.
fn is_grid<'a>(node: &'a AstNode<'a>, src: &Source<'_>) -> bool {
    let source = src.span(node).unwrap_or("");
    let line = |l: &'_ str| l.trim_start_matches([' ', '>']).len();
    grid::height(source.split('\n').map(|l| &l[l.len() - line(l)..])).is_some()
}

/// The top-level Pandoc fenced divs (`::: {#refs}` … `:::`, nested ones inside), as line ranges
/// (1-based, inclusive). Lines inside code blocks are
/// not fences, and an opening fence without a closing one is not a div.
fn fenced_divs(src: &Source<'_>, places: &Places, lines: usize) -> Vec<(usize, usize)> {
    let line = |l: usize| src.lines(l, l);
    let mut divs = Vec::new();
    let mut l = 1;
    while l <= lines {
        // Not in the middle of a paragraph or another block.
        if places.inside[l] || places.code[l] || !opens_div(line(l)) {
            l += 1;
            continue;
        }
        let mut depth = 1;
        let close = (l + 1..=lines).find(|&m| {
            if places.code[m] {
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
        divs.push((l, close));
        l = close + 1;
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

/// A paragraph that is only a picture, `![caption](url){attributes}`.
fn image<'a>(node: &'a AstNode<'a>, src: &Source<'_>) -> Option<NewBlock> {
    let mut children = node.children();
    let first = children.next()?;
    let NodeValue::Image(link) = first.data().value.clone() else {
        return None;
    };
    let source = src.span(first)?;
    if !link.title.is_empty() || !source.ends_with(')') || source.contains('\n') {
        return None;
    }
    let mut rest = String::new();
    for c in children {
        match &c.data().value {
            NodeValue::Text(t) => rest.push_str(t),
            _ => return None,
        }
    }
    let attrs = if rest.is_empty() {
        Attrs::default()
    } else {
        Attrs::parse(&rest)?
    };
    let (text, spans) = inlines(first, src);
    let kind = BlockKind::Image {
        url: link.url.clone(),
        attrs,
    };
    Some(NewBlock::new(kind, text).spans(spans)).filter(|b| !src.check || survives(b))
}

/// A paragraph, heading, picture, code block or thematic break; `None` for anything else.
fn simple_block<'a>(node: &'a AstNode<'a>, src: &Source<'_>) -> Option<NewBlock> {
    let value = node.data().value.clone();
    let kind = match value {
        NodeValue::Paragraph => {
            if let Some(b) = image(node, src) {
                return Some(b);
            }
            BlockKind::Paragraph
        }
        NodeValue::CodeBlock(c) => {
            // An info string with escapes or entities stays as written.
            if c.info.contains(['\\', '&', '\n']) {
                return None;
            }
            let text = c.literal.strip_suffix('\n').unwrap_or(&c.literal);
            let kind = BlockKind::Code {
                info: c.info.clone(),
            };
            return Some(NewBlock::new(kind, text));
        }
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

/// The text that starts with a comment, which comrak takes for an HTML block: what is after it on its line,
/// and the paragraph `next` when it goes on right under it. Says whether it does.
fn after_comment<'a>(
    node: &'a AstNode<'a>,
    next: Option<&'a AstNode<'a>>,
    src: &Source<'_>,
) -> Option<(NewBlock, bool)> {
    let NodeValue::HtmlBlock(html) = &node.data().value else {
        return None;
    };
    let first = html.literal.trim();
    // One left open is source, and may have run into the lines added after the text.
    if !first.starts_with("<!--")
        || !first.contains("-->")
        || node.data().sourcepos.end.line > src.count
    {
        return None;
    }
    let read = |source: &str| {
        let (text, spans) = parse_paragraph(source)?;
        let block = NewBlock::new(BlockKind::Paragraph, text).spans(spans);
        (!src.check || survives(&block)).then_some(block)
    };
    let under = next.filter(|n| {
        let (data, end) = (n.data(), node.data().sourcepos.end.line);
        data.sourcepos.start.line == end + 1
            && matches!(data.value, NodeValue::Paragraph)
            && image(n, src).is_none()
            && !is_grid(n, src)
    });
    // Nor a formula or a table that stands there.
    let under = under.and_then(|n| src.span(n).filter(|s| !s.contains(MASK)));
    let joined = under.and_then(|under| {
        let mut source = first.to_owned();
        for l in under.split('\n') {
            source.push('\n');
            source.push_str(l.trim_start_matches([' ', '\t', '>']));
        }
        read(&source)
    });
    match joined {
        Some(block) => Some((block, true)),
        None => read(first).map(|block| (block, false)),
    }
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
                if is_grid(first, src) {
                    return None;
                }
                inlines(first, src)
            }
            Some(NodeValue::HtmlBlock(_)) => {
                let first = children.next()?;
                let (block, joined) = after_comment(first, children.peek().copied(), src)?;
                if joined {
                    children.next();
                }
                (block.text, block.spans)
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
    let mut out = Vec::new();
    let mut children = quote.children().peekable();
    while let Some(c) = children.next() {
        let (text, spans) = match c.data().value {
            NodeValue::Paragraph if !is_grid(c, src) => inlines(c, src),
            _ => {
                let (block, joined) = after_comment(c, children.peek().copied(), src)?;
                if joined {
                    children.next();
                }
                (block.text, block.spans)
            }
        };
        out.push(NewBlock::new(BlockKind::Quote, text).spans(spans));
    }
    Some(out)
}

/// The text and marks of a block's inline content.
fn inlines<'a>(node: &'a AstNode<'a>, src: &Source<'_>) -> (String, Vec<Span>) {
    let w = InlineWriter::default().read(node, src);
    let spans = crate::canonical_spans(&w.text, w.spans);
    (w.text, spans)
}

#[derive(Default)]
pub(crate) struct InlineWriter {
    pub(crate) text: String,
    len: usize,
    pub(crate) spans: Vec<Span>,
    /// In a table cell: `<br>` is a line break, and `\|` in source is a pipe.
    cell: bool,
    /// The cell is in a grid table, where a pipe is a pipe.
    grid: bool,
    /// Marks open around the current position, with where they started and the number of their tag.
    open: Vec<(Mark, usize, usize)>,
    /// How many formatting tags were read.
    tags: usize,
    /// The numbers of the tags kept as source: those that are alone, or with nothing between them.
    alone: Vec<usize>,
}

impl InlineWriter {
    pub(crate) fn for_cell() -> Self {
        Self {
            cell: true,
            ..Self::default()
        }
    }

    /// Reads what a node holds. A tag that nothing closes is known only at the end, so when there is one the
    /// content is read again, with it as source.
    pub(crate) fn read<'a>(self, node: &'a AstNode<'a>, src: &Source<'_>) -> Self {
        let (cell, grid) = (self.cell, self.grid);
        let mut w = self;
        w.children(node, src);
        w.alone.extend(w.open.iter().map(|(_, _, tag)| *tag));
        if w.alone.is_empty() {
            return w;
        }
        let mut again = Self {
            cell,
            grid,
            alone: w.alone,
            ..Self::default()
        };
        again.children(node, src);
        again
    }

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
        let joined = if self.grid {
            joined.replace('\n', " ")
        } else if self.cell {
            joined.replace("\\|", "|")
        } else {
            joined
        };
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
            NodeValue::LineBreak if self.cell => self.push(&CELL_BREAK.to_string()),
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
                // So does a link around nothing: there is no text to mark.
                let plain = l.title.is_empty()
                    && source.starts_with('[')
                    && source.ends_with(')')
                    && node.first_child().is_some();
                if plain {
                    self.with_mark(Mark::Link(l.url.clone()), |w| w.children(node, src));
                } else {
                    self.raw(source);
                }
            }
            NodeValue::HtmlInline(h) => {
                let tag = h.trim().to_ascii_lowercase();
                if self.cell && matches!(tag.as_str(), "<br>" | "<br/>" | "<br />") {
                    self.push(&CELL_BREAK.to_string());
                    return;
                }
                let (opens, closes) = (html_mark(&tag, true), html_mark(&tag, false));
                let number = self.tags;
                self.tags += usize::from(opens.is_some() || closes.is_some());
                if self.alone.contains(&number) && (opens.is_some() || closes.is_some()) {
                    self.raw(&h);
                } else if let Some(mark) = opens {
                    self.open.push((mark, self.len, number));
                } else if let Some(mark) = closes
                    && let Some(i) = self.open.iter().rposition(|(m, _, _)| *m == mark)
                {
                    let (mark, start, opening) = self.open.remove(i);
                    if start == self.len {
                        self.alone.extend([opening, number]);
                    }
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
    if comrak::format_commonmark(node, &options(false), &mut out).is_err() {
        return String::new();
    }
    out.trim_end_matches('\n').to_owned()
}

/// A picture's caption and address, read back from its Markdown.
pub(crate) fn image_parts(md: &str) -> Option<(String, Vec<Span>, String)> {
    let full = with_footnotes(md, "");
    let arena = Arena::new();
    let root = parse_document(&arena, &full, &options(false));
    let para = root.first_child()?;
    let node = para.first_child()?;
    if node.next_sibling().is_some() {
        return None;
    }
    let NodeValue::Image(link) = node.data().value.clone() else {
        return None;
    };
    let (text, spans) = inlines(node, &Source::new(&full));
    Some((text, spans, link.url.clone()))
}

/// The text and marks of a cell of a grid table: one paragraph, or nothing.
pub(crate) fn grid_cell_parts(md: &str) -> Option<(String, Vec<Span>)> {
    if md.is_empty() {
        return Some((String::new(), Vec::new()));
    }
    let full = with_footnotes(md, "");
    let arena = Arena::new();
    let root = parse_document(&arena, &full, &options(false));
    let last = md.split('\n').count();
    let mut nodes = root
        .children()
        .filter(|n| n.data().sourcepos.start.line <= last);
    let para = nodes.next()?;
    let whole = para.data().sourcepos.end.line == last && nodes.next().is_none();
    if !whole || !matches!(para.data().value, NodeValue::Paragraph) {
        return None;
    }
    let w = InlineWriter {
        grid: true,
        ..InlineWriter::for_cell()
    };
    let w = w.read(para, &Source::new(&full));
    let text = w.text.replace(table::is_sep, " ");
    let spans = crate::canonical_spans(&text, w.spans);
    Some((text, spans))
}

/// The text and marks of a table cell, read back from its Markdown.
pub(crate) fn cell_parts(md: &str) -> Option<(String, Vec<Span>)> {
    let full = with_footnotes(&format!("| {md} |\n|---|"), "");
    let arena = Arena::new();
    let root = parse_document(&arena, &full, &options(false));
    let table = root.first_child()?;
    if !matches!(table.data().value, NodeValue::Table(_)) {
        return None;
    }
    let row = table.first_child()?;
    let cell = row.first_child()?;
    let w = InlineWriter::for_cell().read(cell, &Source::new(&full));
    let spans = crate::canonical_spans(&w.text, w.spans);
    Some((w.text, spans))
}
