//! Feuillet's Markdown dialect (design §4): CommonMark + GFM with Obsidian highlights, wiki links and
//! callouts, math and footnotes. [`parse`] reads a file into blocks; [`write`] writes a document back as
//! canonical Markdown. What the editor can't represent is kept verbatim, so opening and saving a file
//! never loses content.

mod containers;
mod grid;
mod parse;
pub mod source;
mod tables;
mod write;

use comrak::Options;
use feuillet_core::{BlockKind, Document, NewBlock, Span, spans};

pub use parse::{Parsed, parse};
pub use write::{Writer, collapse_breaks, write, write_blocks};

/// Parses a Markdown file into a document.
pub fn read(markdown: &str) -> Document {
    let parsed = parse(markdown);
    let mut doc = Document::from_blocks(parsed.blocks);
    doc.front_matter = parsed.front_matter;
    doc
}

/// The comrak options for the dialect. Extensions are on so their syntax is recognised (and kept as is)
/// rather than misread as plain text that the writer would then escape.
///
/// `front` allows front matter; without it (inside a callout or footnote) `---` is a divider.
fn options(front: bool) -> Options<'static> {
    let mut o = Options::default();
    let e = &mut o.extension;
    e.strikethrough = true;
    // Pandoc's `H~2~O`, kept as source: otherwise it would be read as struck out.
    e.subscript = true;
    e.table = true;
    e.tasklist = true;
    e.footnotes = true;
    e.front_matter_delimiter = front.then(|| "---".to_owned());
    e.math_dollars = true;
    e.wikilinks_title_after_pipe = true;
    e.highlight = true;
    e.alerts = true;
    o.parse.leave_link_reference_definitions = true;
    o
}

/// Spans in canonical form for `text`: normalized, and not covering newlines (hard line breaks carry no
/// formatting) except inside raw source.
pub fn canonical_spans(text: &str, mut spans: Vec<Span>) -> Vec<Span> {
    // Resolve overlaps (links) before splitting, so the result doesn't depend on the input's order.
    spans::normalize(&mut spans);
    let breaks: Vec<usize> = text
        .chars()
        .enumerate()
        .filter(|(_, c)| *c == '\n')
        .map(|(i, _)| i)
        .filter(|i| {
            let raw = |s: &&Span| s.mark == feuillet_core::Mark::Raw;
            !spans
                .iter()
                .filter(raw)
                .any(|s| s.start <= *i && *i < s.end)
        })
        .collect();
    if !breaks.is_empty() {
        let mut out = Vec::with_capacity(spans.len());
        for s in spans {
            if s.mark == feuillet_core::Mark::Raw {
                out.push(s);
                continue;
            }
            let mut start = s.start;
            for &b in breaks.iter().filter(|&&b| b >= s.start && b < s.end) {
                out.push(Span::new(start, b, s.mark.clone()));
                start = b + 1;
            }
            out.push(Span::new(start, s.end, s.mark));
        }
        spans = out;
    }
    spans::normalize(&mut spans);
    spans
}

/// What goes on the clipboard for copied blocks: plain text for part of one unformatted paragraph,
/// Markdown otherwise.
pub fn clipboard_text(blocks: &[NewBlock]) -> String {
    match blocks {
        [b] if b.spans.is_empty() && matches!(b.kind, BlockKind::Paragraph | BlockKind::Raw) => {
            b.text.clone()
        }
        _ => {
            let md = write_blocks(None, blocks);
            md.strip_suffix('\n').map(str::to_owned).unwrap_or(md)
        }
    }
}
