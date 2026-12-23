//! Random documents survive DOCX and ODT export and import unchanged.

use feuillet_core::{BlockKind, Document, Mark, NewBlock, Span, spans};
use feuillet_interop::{Format, export, import};

use crate::no_images;
use proptest::prelude::*;

fn kind() -> impl Strategy<Value = BlockKind> {
    prop_oneof![
        3 => Just(BlockKind::Paragraph),
        1 => (1u8..4).prop_map(BlockKind::Heading),
        2 => (any::<bool>(), prop::option::of(any::<bool>()))
            .prop_map(|(ordered, checked)| BlockKind::ListItem { ordered, checked }),
        1 => Just(BlockKind::Quote),
        1 => Just(BlockKind::Divider),
    ]
}

fn mark() -> impl Strategy<Value = Mark> {
    prop_oneof![
        Just(Mark::Bold),
        Just(Mark::Italic),
        Just(Mark::Underline),
        Just(Mark::Strike),
        Just(Mark::Code),
        Just(Mark::Highlight),
        "[a-z]{1,6}".prop_map(|s| Mark::Link(format!("https://{s}.org/"))),
    ]
}

fn block() -> impl Strategy<Value = NewBlock> {
    (
        kind(),
        "[a-zA-Zéèàç'*_<&#$@\\[\\]\"\\\\]([a-zA-Zéèàç'*_<&#$@\\[\\]\"\\\\ \n]{0,20}[a-zA-Zéèàç'*_<&#$@\\[\\]\"\\\\])?",
        0u8..3,
        prop::collection::vec((0usize..22, 0usize..22, mark()), 0..4),
    )
        .prop_map(|(kind, text, indent, raw)| {
            let len = text.chars().count();
            let mut marks: Vec<Span> = raw
                .into_iter()
                .map(|(a, b, mark)| Span {
                    start: a.min(b).min(len),
                    end: a.max(b).min(len),
                    mark,
                })
                .filter(|s| s.start < s.end)
                .collect();
            spans::normalize(&mut marks);
            match kind {
                BlockKind::Divider => NewBlock::new(BlockKind::Divider, ""),
                k @ BlockKind::ListItem { .. } => {
                    NewBlock::new(k, text).spans(marks).indent(indent)
                }
                k => NewBlock::new(k, text).spans(marks),
            }
        })
}

/// What a valid document looks like: nesting only under a list item, one level at a time.
fn valid(blocks: Vec<NewBlock>) -> Vec<NewBlock> {
    let mut out: Vec<NewBlock> = Vec::new();
    for mut b in blocks {
        let max = match out.last() {
            Some(p) if matches!(p.kind, BlockKind::ListItem { .. }) => p.indent + 1,
            _ => 0,
        };
        b.indent = b.indent.min(max);
        out.push(b);
    }
    out
}

proptest! {
    #[test]
    fn random_documents_round_trip(blocks in prop::collection::vec(block(), 1..12)) {
        let doc = Document::from_blocks(valid(blocks));
        let summary = |d: &Document| -> Vec<(BlockKind, String, Vec<Span>, u8)> {
            d.blocks().iter().map(|b| (b.kind.clone(), b.text.clone(), b.spans.clone(), b.indent)).collect()
        };
        for format in [Format::Docx, Format::Odt] {
            let bytes = export(&doc, format, &no_images).map(|e| e.bytes).map_err(|e| TestCaseError::fail(format!("{format:?}: {e}")))?;
            let back = import(&bytes, format, &mut feuillet_interop::NoPictures).map_err(|e| TestCaseError::fail(format!("{format:?}: {e}")))?;
            prop_assert_eq!(summary(&back.doc), summary(&expected(&doc)), "{:?}", format);
        }
    }

    /// Any document typesets (the generated typst never has a syntax error, whatever the text holds) and
    /// exports to the other formats.
    #[test]
    fn random_documents_export_to_pdf(blocks in prop::collection::vec(block(), 1..12)) {
        let doc = Document::from_blocks(valid(blocks));
        let pdf = export(&doc, Format::Pdf, &no_images).map(|e| e.bytes).map_err(|e| TestCaseError::fail(e.to_string()))?;
        prop_assert!(pdf.starts_with(b"%PDF-"));
        for format in [Format::Odt, Format::Html, Format::Latex, Format::Epub] {
            let out = export(&doc, format, &no_images).map(|e| e.bytes).map_err(|e| TestCaseError::fail(format!("{format:?}: {e}")))?;
            prop_assert!(!out.is_empty());
        }
    }
}

/// The document as DOCX gives it back: links are underlined by their style, so an underline inside a
/// link isn't told apart from the link and is dropped.
fn expected(doc: &Document) -> Document {
    let blocks: Vec<NewBlock> = doc
        .blocks()
        .iter()
        .map(|b| {
            let links: Vec<&Span> = b
                .spans
                .iter()
                .filter(|s| matches!(s.mark, Mark::Link(_)))
                .collect();
            let mut marks: Vec<Span> = Vec::new();
            for s in &b.spans {
                if s.mark != Mark::Underline {
                    marks.push(s.clone());
                    continue;
                }
                // The parts of the underline outside every link.
                let mut cuts = vec![s.start, s.end];
                for l in &links {
                    cuts.extend([l.start.clamp(s.start, s.end), l.end.clamp(s.start, s.end)]);
                }
                cuts.sort_unstable();
                cuts.dedup();
                for w in cuts.windows(2) {
                    let inside = links.iter().any(|l| l.start <= w[0] && w[1] <= l.end);
                    if !inside {
                        marks.push(Span {
                            start: w[0],
                            end: w[1],
                            mark: Mark::Underline,
                        });
                    }
                }
            }
            spans::normalize(&mut marks);
            let mut n = NewBlock::new(b.kind.clone(), b.text.clone()).spans(marks);
            n.indent = b.indent;
            n
        })
        .collect();
    Document::from_blocks(blocks)
}
