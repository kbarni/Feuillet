//! The document with only paragraphs, headings, lists, quotes, dividers and raw source, for consumers that
//! read the other kinds as Markdown (the export).

use feuillet_core::{BlockKind, Document, Mark, NewBlock, Span};

use crate::write::write_blocks;

/// Turns callouts and footnote definitions (with their content), code and tables into `Raw` blocks
/// holding their Markdown, and pictures and display math into a paragraph holding theirs as raw text.
pub fn lower(doc: &Document) -> Document {
    let mut out: Vec<NewBlock> = Vec::new();
    let mut i = 0;
    while i < doc.len() {
        let group = doc.group(i);
        i = group.end;
        let blocks: Vec<NewBlock> = doc.blocks()[group].iter().map(NewBlock::from).collect();
        let first = &blocks[0];
        let source = || write_blocks(None, &blocks).trim_end().to_owned();
        match &first.kind {
            BlockKind::Callout { .. }
            | BlockKind::FootnoteDef { .. }
            | BlockKind::Code { .. }
            | BlockKind::Table(_) => out.push(NewBlock::new(BlockKind::Raw, source())),
            BlockKind::Image { attrs, .. } | BlockKind::Math { attrs } => {
                let text = source();
                let raw = text.chars().count() - attrs.to_string().chars().count();
                out.push(
                    NewBlock::new(BlockKind::Paragraph, text).spans(vec![Span::new(
                        0,
                        raw,
                        Mark::Raw,
                    )]),
                );
            }
            _ => out.extend(blocks),
        }
    }
    let mut lowered = Document::from_blocks(out);
    lowered.front_matter.clone_from(&doc.front_matter);
    lowered
}
