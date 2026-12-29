//! Random documents survive write → parse unchanged (after the writer's documented normalizations).

use feuillet_core::table::{Area, CELL_BREAK, Table, is_sep};
use feuillet_core::table_edit::table_of;
use feuillet_core::{Align, Attrs, BlockKind, Document, Mark, NewBlock, Span};
use feuillet_md::{Writer, canonical_spans, collapse_breaks, parse, write, write_blocks};
use proptest::prelude::*;

fn kind() -> impl Strategy<Value = BlockKind> {
    prop_oneof![
        3 => Just(BlockKind::Paragraph),
        1 => (1u8..4).prop_map(BlockKind::Heading),
        2 => (any::<bool>(), prop::option::of(any::<bool>()))
            .prop_map(|(ordered, checked)| BlockKind::ListItem { ordered, checked }),
        1 => Just(BlockKind::Quote),
        1 => Just(BlockKind::Divider),
        1 => ("[a-zA-Z]{1,6}", prop::option::of(any::<bool>()))
            .prop_map(|(kind, folded)| BlockKind::Callout { kind, folded }),
        1 => "[a-z0-9-]{1,4}".prop_map(|label| BlockKind::FootnoteDef { label }),
        1 => "[a-z]{0,4}".prop_map(|info| BlockKind::Code { info }),
        1 => attrs().prop_map(|attrs| BlockKind::Math { attrs }),
        1 => ("[a-z/ ()é.]{1,8}", attrs())
            .prop_map(|(url, attrs)| BlockKind::Image { url: url.trim().to_owned(), attrs }),
    ]
}

fn attrs() -> impl Strategy<Value = Attrs> {
    (
        prop::option::of("(fig|eq|tbl):[a-z]{1,4}"),
        prop::option::of("[a-z0-9 ,%]{1,5}"),
    )
        .prop_map(|(id, width)| Attrs {
            id,
            classes: Vec::new(),
            kv: width.into_iter().map(|w| ("width".to_owned(), w)).collect(),
        })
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
        "[a-zéÀ 1-3#*_`=~<>\\[\\]()!&$\\\\.\\-+|^:{}\n]{0,24}",
        prop::collection::vec((0usize..24, 0usize..24, mark()), 0..4),
        0u8..3,
        0u8..3,
    )
        .prop_map(|(kind, text, raw_spans, indent, depth)| {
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
            NewBlock::new(kind, text)
                .spans(spans)
                .indent(indent)
                .depth(depth)
        })
}

/// What the writer is documented to do to a document: drop empty paragraphs, quotes and (non-checklist)
/// list items, keep list nesting at most one level deeper than the previous item, put headings, callout
/// titles and captions on one line, leave blank lines out of formulas, keep depths to what the containers
/// allow, and keep marks canonical.
fn expected(blocks: &[NewBlock]) -> Vec<NewBlock> {
    let mut out: Vec<NewBlock> = Vec::new();
    // The list level at each depth, while a list goes on there.
    let mut levels: Vec<Option<u8>> = Vec::new();
    // The depth the writer gives the blocks of each open container.
    let mut open: Vec<u8> = Vec::new();
    for b in blocks {
        let mut b = b.clone();
        while open.last().is_some_and(|d| b.depth <= *d) {
            open.pop();
        }
        let given = b.depth;
        b.depth = u8::try_from(open.len()).unwrap_or(0);
        if b.kind.is_container() {
            open.push(given);
        }
        let empty = collapse_breaks(&b.text, &b.spans).0.is_empty();
        let droppable = matches!(
            b.kind,
            BlockKind::Paragraph | BlockKind::Quote | BlockKind::ListItem { checked: None, .. }
        );
        if empty && droppable {
            continue;
        }
        if matches!(
            b.kind,
            BlockKind::Heading(_) | BlockKind::Callout { .. } | BlockKind::Image { .. }
        ) {
            b.text = b.text.replace('\n', " ");
        }
        if b.kind.is_source() {
            b.spans.clear();
            b.indent = 0;
            levels.clear();
            if matches!(b.kind, BlockKind::Math { .. }) {
                let lines: Vec<&str> = b.text.lines().filter(|l| !l.trim().is_empty()).collect();
                b.text = lines.join("\n").trim().to_owned();
                while b.text.contains("$$") {
                    b.text = b.text.replace("$$", "$ $");
                }
            }
            out.push(b);
            continue;
        }
        let d = usize::from(b.depth);
        levels.resize(d + 1, None);
        if let BlockKind::ListItem { .. } = b.kind {
            let max = levels[d].map_or(0, |l| l + 1);
            b.indent = b.indent.min(max);
            levels[d] = Some(b.indent);
        } else {
            b.indent = 0;
            levels[d] = None;
        }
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
        // A second definition of a footnote stays raw: one per label here.
        let mut blocks = blocks;
        for (i, b) in blocks.iter_mut().enumerate() {
            if let BlockKind::FootnoteDef { label } = &mut b.kind {
                label.push_str(&format!("-{i}"));
            }
        }
        let md = write_blocks(None, &blocks);
        let back = parse(&md).blocks;
        let want = expected(&blocks);
        prop_assert_eq!(&back, &want, "markdown was:\n{}", md);
        // And writing again gives the same bytes.
        prop_assert_eq!(write_blocks(None, &back), md);
    }
}

proptest! {
    /// A writer keeps the Markdown of blocks between saves, never past a change. The blocks of these documents
    /// have the same ids, as `from_blocks` numbers them from the start.
    #[test]
    fn what_a_writer_keeps_is_never_out_of_date(
        blocks in prop::collection::vec(block(), 1..8),
        changes in prop::collection::vec((0usize..8, 0u8..5, block()), 1..6),
    ) {
        let mut writer = Writer::default();
        let mut blocks = blocks;
        for (at, change, new) in changes {
            let doc = Document::from_blocks(blocks.clone());
            prop_assert_eq!(writer.write(&doc), write(&doc));
            let at = at % blocks.len();
            match change {
                0 => blocks.insert(at, new),
                1 => blocks[at].kind = new.kind,
                2 => blocks[at].text = new.text,
                3 => blocks[at].indent = new.indent,
                _ => {
                    let len = blocks[at].text.chars().count();
                    blocks[at].spans = new.spans;
                    blocks[at].spans.retain(|s| s.end <= len);
                }
            }
        }
        let doc = Document::from_blocks(blocks);
        prop_assert_eq!(writer.write(&doc), write(&doc));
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

proptest! {
    #![proptest_config(ProptestConfig::with_cases(600))]
    /// Any text and marks in the cells of a table come back, with the caption and the alignment.
    #[test]
    fn tables_survive_write_and_parse(
        cells in prop::collection::vec(
            ("[a-zé 1#*_`=~<>\\[\\]()!&$\\\\|^:-]{0,10}", prop::option::of((0usize..10, 0usize..10, mark()))),
            6,
        ),
        cols in 1usize..4,
        br in any::<bool>(),
        caption in r"([a-zé$\\{}#]{0,5}[a-zé$])?",
        attrs in attrs(),
    ) {
        let mut text = String::new();
        let mut spans = Vec::new();
        for (i, (cell, mark)) in cells.iter().take(6 / cols * cols).enumerate() {
            if i > 0 {
                text.push(if i % cols == 0 { '\n' } else { '\t' });
            }
            let start = text.chars().count();
            text.push_str(cell.trim());
            let end = text.chars().count();
            // Code can't hold a backslash before a pipe in a GFM table.
            let unwritable = |m: &Mark| *m == Mark::Code && cell.contains("\\|");
            if let Some((a, b, m)) = mark.as_ref().filter(|(_, _, m)| !unwritable(m)) {
                let at = |x: usize| (start + x).min(end);
                spans.push(Span::new(at(*a.min(b)), at(*a.max(b)), m.clone()));
            }
            if br && i == 0 {
                text.push(CELL_BREAK);
                text.push('x');
            }
        }
        spans.retain(|s| s.start < s.end);
        let kind = BlockKind::Table(Table { aligns: vec![Align::Right; cols], caption, attrs, ..Table::default() });
        let block = NewBlock::new(kind, text).spans(canonical_spans("", spans));
        let md = write_blocks(None, std::slice::from_ref(&block));
        let back = parse(&md).blocks;
        prop_assert_eq!(&back, &vec![block], "markdown was:\n{}", &md);
        prop_assert_eq!(write_blocks(None, &back), md);
        prop_assert!(!back[0].spans.iter().any(|s| {
            let mut marked = back[0].text.chars().skip(s.start).take(s.end - s.start);
            marked.any(is_sep)
        }), "a mark over a separator");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(600))]
    /// So does a table with merged cells, whatever its cells hold.
    #[test]
    fn merged_cells_survive_write_and_parse(
        cells in prop::collection::vec(
            ("[a-zé 日1#*_`=~<>\\[\\]()!&$\\\\|^:+-]{0,10}(\u{2028}[a-z+|-]{1,3})?", prop::option::of((0usize..10, 0usize..10, mark()))),
            16,
        ),
        areas in prop::collection::vec((0usize..4, 0usize..4, 1usize..4, 1usize..4), 1..4),
        aligns in prop::collection::vec(prop::sample::select(vec![Align::None, Align::Left, Align::Center, Align::Right]), 4),
        attrs in attrs(),
    ) {
        let cell = |(cell, mark): &(String, Option<(usize, usize, Mark)>)| {
            let text = cell.trim().to_owned();
            let end = text.chars().count();
            let span = mark.as_ref().map(|(a, b, m)| Span::new(*a.min(b).min(&end), *a.max(b).min(&end), m.clone()));
            // Code can't hold a line break, nor, in a GFM table, a backslash before a pipe.
            let code = !text.contains([CELL_BREAK, '|']);
            let marks = span.into_iter().filter(|s| s.start < s.end && (code || s.mark != Mark::Code)).collect();
            (text, marks)
        };
        let rows = cells.chunks(4).map(|r| r.iter().map(cell).collect()).collect();
        let merged = areas.iter().map(|&(row, col, rows, cols)| Area { row, col, rows, cols }).collect();
        let block = table_of(rows, Table { aligns, merged, attrs, ..Table::default() });
        let block = NewBlock { spans: canonical_spans("", block.spans.clone()), ..block };
        let md = write_blocks(None, std::slice::from_ref(&block));
        let back = parse(&md).blocks;
        prop_assert_eq!(&back, &vec![block], "markdown was:\n{}", &md);
        prop_assert_eq!(write_blocks(None, &back), md);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]
    /// Text that starts with a note to self reads back the same, whatever is after the note.
    #[test]
    fn a_note_at_the_start_changes_nothing(
        kind in prop_oneof![
            Just(BlockKind::Paragraph),
            Just(BlockKind::Quote),
            any::<bool>().prop_map(|ordered| BlockKind::ListItem { ordered, checked: None }),
            Just(BlockKind::ListItem { ordered: false, checked: Some(true) }),
        ],
        space in " ?",
        rest in "[a-z1#*_`=~<>\\[\\]()!&$\\\\.\\-+|^:{}]([a-z 1#*_`=~<>\\[\\]()!&$\\\\.\\-+|^:{}\n]{0,12}[a-z.])?",
    ) {
        let note = "<!-- a, *b* -->";
        let (rest, _) = collapse_breaks(&rest, &[]);
        let text = format!("{note}{space}{rest}");
        let block = NewBlock::new(kind, text).spans(vec![Span::new(0, note.len(), Mark::Raw)]);
        let after = NewBlock::new(BlockKind::Heading(1), "after");
        let md = write_blocks(None, &[block.clone(), after.clone()]);
        prop_assert_eq!(parse(&md).blocks, [block, after], "{}", md);
    }
}
