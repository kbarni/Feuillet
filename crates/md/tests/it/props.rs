//! Random documents survive write → parse unchanged (after the writer's documented normalizations).

use feuillet_core::{BlockKind, Mark, NewBlock, Span};
use feuillet_md::{canonical_spans, collapse_breaks, parse, write_blocks};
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
        "[a-z:/.]{1,12}".prop_map(Mark::Link),
    ]
}

fn block() -> impl Strategy<Value = NewBlock> {
    (
        kind(),
        // Letters, accents, spaces, and the punctuation that matters to Markdown.
        "[a-zéÀ 1-3#*_`=~<>\\[\\]()!&$\\\\.\\-+|^\n]{0,24}",
        prop::collection::vec((0usize..24, 0usize..24, mark()), 0..4),
        0u8..3,
    )
        .prop_map(|(kind, text, raw_spans, indent)| {
            let text = if kind == BlockKind::Divider {
                String::new()
            } else {
                text
            };
            let len = text.chars().count();
            let spans = raw_spans
                .into_iter()
                .map(|(a, b, m)| Span::new(a.min(b).min(len), a.max(b).min(len), m))
                .collect();
            NewBlock::new(kind, text).spans(spans).indent(indent)
        })
}

/// What the writer is documented to do to a document: drop empty paragraphs, quotes and (non-checklist)
/// list items, keep list nesting
/// at most one level deeper than the previous item, put headings on one line, and keep marks canonical.
fn expected(blocks: &[NewBlock]) -> Vec<NewBlock> {
    let mut out: Vec<NewBlock> = Vec::new();
    let mut level: Option<u8> = None;
    for b in blocks {
        let mut b = b.clone();
        let empty = collapse_breaks(&b.text, &b.spans).0.is_empty();
        let droppable = matches!(
            b.kind,
            BlockKind::Paragraph | BlockKind::Quote | BlockKind::ListItem { checked: None, .. }
        );
        if empty && droppable {
            continue;
        }
        if matches!(b.kind, BlockKind::Heading(_)) {
            b.text = b.text.replace('\n', " ");
        }
        if !b.kind.nests() {
            b.indent = 0;
        }
        if let BlockKind::ListItem { .. } = b.kind {
            let max = level.map_or(0, |l| l + 1);
            b.indent = b.indent.min(max);
            level = Some(b.indent);
        } else {
            level = None;
        }
        // Code spans can't hold a newline; a divider has no text.
        let len = b.text.chars().count();
        let mut s = b.spans.clone();
        s.iter_mut().for_each(|x| x.end = x.end.min(len));
        // Same order as the writer: collapse line breaks, then make the marks canonical.
        let (text, s) = collapse_breaks(&b.text, &s);
        b.spans = canonical_spans(&text, s);
        b.text = text;
        out.push(b);
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(600))]
    #[test]
    fn write_then_parse_gives_the_document_back(blocks in prop::collection::vec(block(), 1..8)) {
        let md = write_blocks(None, &blocks);
        let back = parse(&md).blocks;
        let want = expected(&blocks);
        prop_assert_eq!(&back, &want, "markdown was:\n{}", md);
        // And writing again gives the same bytes.
        prop_assert_eq!(write_blocks(None, &back), md);
    }
}

proptest! {
    /// Properties set by the panel survive a save and a reopen, whatever the document starts with.
    #[test]
    fn properties_survive_write_and_parse(
        title in "[a-zé :#,'\"-]{0,12}",
        tags in proptest::collection::vec("[a-zé :#,'\"-]{1,8}", 0..3),
        first in block(),
    ) {
        use feuillet_core::props::{self, Value};
        let fail = |e: props::PropError| TestCaseError::fail(e.to_string());
        let fm = props::set(None, "title", &Value::Text(title.trim().to_owned())).map_err(fail)?;
        let tags = Value::List(tags.iter().map(|t| t.trim().to_owned()).collect());
        let fm = props::set(fm.as_deref(), "tags", &tags).map_err(fail)?;
        let written = write_blocks(fm.as_deref(), &[first]);
        let parsed = parse(&written);
        prop_assert_eq!(&parsed.front_matter, &fm);
        prop_assert_eq!(props::properties(parsed.front_matter.as_deref()), props::properties(fm.as_deref()));
    }
}
