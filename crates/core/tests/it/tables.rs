//! Table commands: what happens to the cells, their marks and the caret.

use feuillet_core::table::{self, Area, Table};
use feuillet_core::{
    Align, BlockKind, CaptionError, Document, Editor, Mark, NewBlock, Pos, Selection, Span,
    TableAction as A,
};

const HARVEST: &str = "Plot\tYield\nb\t10,5\na\t9\nÉ\t\nc\t1 200";

fn with(text: &str, spans: Vec<Span>, after: &[&str]) -> Editor {
    let cols = table::grid(text)[0].len();
    let kind = BlockKind::Table(Table {
        aligns: vec![Align::None; cols],
        ..Table::default()
    });
    let table = NewBlock::new(kind, text).spans(spans);
    let after = after
        .iter()
        .map(|t| NewBlock::new(BlockKind::Paragraph, *t));
    Editor::new(Document::from_blocks([table].into_iter().chain(after)))
}

fn at(ed: &mut Editor, row: usize, col: usize) {
    let b = ed.doc().first();
    let to = Pos::new(b.id, table::grid(&b.text)[row][col].end);
    ed.set_selection(Selection::caret(to));
}

fn text(ed: &Editor) -> &str {
    &ed.doc().first().text
}

/// The first block's table; an empty one when it isn't a table.
fn props(ed: &Editor) -> Table {
    match &ed.doc().first().kind {
        BlockKind::Table(t) => t.clone(),
        _ => Table::default(),
    }
}

/// The caret's row and column.
fn cell(ed: &Editor) -> Option<(usize, usize)> {
    ed.table_cell().map(|(_, r, c)| (r, c))
}

#[test]
fn sorting_reads_numbers_and_keeps_the_header_the_marks_and_the_caret() {
    let mut ed = with(HARVEST, vec![Span::new(11, 12, Mark::Bold)], &[]);
    at(&mut ed, 1, 1);
    ed.table_action(A::SortAscending, 0.0);
    assert_eq!(text(&ed), "Plot\tYield\na\t9\nb\t10,5\nc\t1 200\nÉ\t");
    assert_eq!(cell(&ed), Some((2, 1)), "the caret follows its row");
    assert_eq!(
        ed.doc().first().spans,
        [Span::new(15, 16, Mark::Bold)],
        "b is still bold"
    );
    ed.table_action(A::SortDescending, 0.0);
    assert_eq!(
        text(&ed),
        "Plot\tYield\nc\t1 200\nb\t10,5\na\t9\nÉ\t",
        "empty cells stay last"
    );
    at(&mut ed, 1, 0);
    ed.table_action(A::SortAscending, 0.0);
    assert_eq!(text(&ed), "Plot\tYield\na\t9\nb\t10,5\nc\t1 200\nÉ\t");
    for _ in 0..3 {
        ed.undo();
    }
    assert_eq!(text(&ed), HARVEST);
}

#[test]
fn tab_goes_through_the_cells_and_adds_a_row_after_the_last() {
    let mut ed = with("a\tb\nc\td", vec![], &["suite"]);
    at(&mut ed, 0, 1);
    ed.table_action(A::NextCell, 0.0);
    assert_eq!(cell(&ed), Some((1, 0)));
    ed.table_action(A::NextCell, 0.0);
    ed.table_action(A::NextCell, 0.0);
    assert_eq!((text(&ed), cell(&ed)), ("a\tb\nc\td\n\t", Some((2, 0))));
    ed.table_action(A::PreviousCell, 0.0);
    assert_eq!(cell(&ed), Some((1, 1)));
    ed.undo();
    assert_eq!(text(&ed), "a\tb\nc\td");
}

#[test]
fn enter_goes_down_then_out_of_the_table() {
    let mut ed = with("a\tb\nc\td", vec![], &["suite"]);
    at(&mut ed, 0, 1);
    ed.newline(0.0);
    assert_eq!(cell(&ed), Some((1, 1)));
    ed.newline(0.0);
    let suite = ed.doc().last().id;
    assert_eq!(ed.selection(), Selection::caret(Pos::new(suite, 0)));
    assert_eq!(ed.doc().len(), 2, "the paragraph there is used");

    let mut ed = with("a", vec![], &[]);
    ed.newline(0.0);
    assert_eq!(ed.doc().last().kind, BlockKind::Paragraph);
    assert_eq!(ed.selection().head.block, ed.doc().last().id);
}

#[test]
fn columns_move_with_their_alignment_and_deleting_the_last_removes_the_table() {
    let mut ed = with("a\tb\nc\td", vec![], &["suite"]);
    at(&mut ed, 1, 1);
    ed.table_action(A::Align(Align::Right), 0.0);
    ed.table_action(A::MoveColumnLeft, 0.0);
    assert_eq!((text(&ed), cell(&ed)), ("b\ta\nd\tc", Some((1, 0))));
    let t = props(&ed);
    assert_eq!(t.aligns, [Align::Right, Align::None]);
    ed.table_action(A::DeleteColumn, 0.0);
    assert_eq!((text(&ed), cell(&ed)), ("a\nc", Some((1, 0))));
    ed.table_action(A::DeleteColumn, 0.0);
    assert_eq!((ed.doc().len(), text(&ed)), (1, "suite"));
    assert!(!ed.table_action(A::DeleteColumn, 0.0), "not in a table");
}

#[test]
fn row_commands_act_on_every_selected_row() {
    let mut ed = with("h\n1\n2\n3", vec![], &[]);
    let id = ed.doc().first().id;
    ed.set_selection(Selection {
        anchor: Pos::new(id, 2),
        head: Pos::new(id, 5),
    });
    ed.table_action(A::MoveRowDown, 0.0);
    assert_eq!(text(&ed), "h\n3\n1\n2");
    ed.undo();
    ed.table_action(A::DeleteRow, 0.0);
    assert_eq!(text(&ed), "h\n3");
}

#[test]
fn pasted_cells_fill_the_table_from_the_caret_and_grow_it() {
    let mut ed = with("a\tb\nc\td", vec![], &[]);
    at(&mut ed, 1, 1);
    ed.insert_text("1\t2\r\n3\t4\r\n", 0.0);
    assert_eq!(text(&ed), "a\tb\t\nc\t1\t2\n\t3\t4");
    assert_eq!(cell(&ed), Some((2, 2)));

    // Cells from elsewhere keep their marks.
    let kind = ed.doc().first().kind.clone();
    let pasted = NewBlock::new(kind, "x\ty").spans(vec![Span::new(2, 3, Mark::Bold)]);
    at(&mut ed, 0, 0);
    ed.insert_fragment(&[pasted], 0.0);
    assert_eq!(text(&ed), "x\ty\t\nc\t1\t2\n\t3\t4");
    assert_eq!(ed.doc().first().spans, [Span::new(2, 3, Mark::Bold)]);

    // Text without tabs goes in the cell.
    ed.insert_text("un\ndeux", 0.0);
    assert!(text(&ed).starts_with("x\tyun deux\t"));
}

#[test]
fn captions_and_labels_that_would_not_read_back_are_refused() {
    let mut ed = with("a", vec![], &[]);
    ed.insert_block(feuillet_core::table_edit::new_table(2, 2), 0.0);
    let (first, second) = (ed.doc().blocks()[0].id, ed.doc().blocks()[1].id);
    assert_eq!(ed.set_table_caption(first, " Un\ntitre ", "x", 0.0), Ok(()));
    let t = props(&ed);
    assert_eq!(
        (t.caption.as_str(), t.attrs.id.as_deref()),
        ("Un titre", Some("tbl:x"))
    );
    assert_eq!(ed.set_table_caption(first, r"En $\mu$g", "x", 0.0), Ok(()));
    let mut refused = |block, caption, label| ed.set_table_caption(block, caption, label, 0.0);
    assert_eq!(refused(second, "", "tbl:x"), Err(CaptionError::Duplicate));
    for label in ["fig:x", "tbl:", "a b", "x."] {
        assert_eq!(refused(second, "", label), Err(CaptionError::Label));
    }
    for caption in [r"Titre\", "Titre {#tbl:y}"] {
        assert_eq!(refused(second, caption, ""), Err(CaptionError::Caption));
    }
}

/// Selects from one cell to another, by their places in the text.
fn select(ed: &mut Editor, from: (usize, usize), to: (usize, usize)) {
    let b = ed.doc().first();
    let grid = table::grid(&b.text);
    let anchor = Pos::new(b.id, grid[from.0][from.1].start);
    let head = Pos::new(b.id, grid[to.0][to.1].end);
    ed.set_selection(Selection { anchor, head });
}

fn area(row: usize, col: usize, rows: usize, cols: usize) -> Area {
    Area {
        row,
        col,
        rows,
        cols,
    }
}

/// A header on two rows: "Plot" beside "Yield", which is over two years.
fn two_level() -> Editor {
    let mut ed = with(
        "Plot\tYield\t\n\t2025\t2026\nb\t3\t4\na\t1\t2",
        vec![Span::new(5, 10, Mark::Italic)],
        &[],
    );
    select(&mut ed, (0, 1), (0, 2));
    ed.table_action(A::MergeCells, 0.0);
    select(&mut ed, (0, 0), (1, 0));
    ed.table_action(A::MergeCells, 0.0);
    ed
}

#[test]
fn merging_keeps_every_text_with_its_marks_and_the_caret() {
    let mut ed = with(
        "a\tb\tc\nd\t\tf\ng\th\ti",
        vec![Span::new(6, 7, Mark::Bold)],
        &[],
    );
    select(&mut ed, (0, 0), (1, 0));
    ed.table_action(A::MergeCells, 0.0);
    assert_eq!(text(&ed), "a\u{2028}d\tb\tc\n\tf\ng\th\ti");
    assert_eq!(ed.doc().first().spans, [Span::new(2, 3, Mark::Bold)]);
    assert_eq!(props(&ed).merged, [area(0, 0, 2, 1)]);
    assert_eq!(ed.selection().head.offset, 3, "the caret is still after d");
    assert_eq!(props(&ed).header_rows(), 2, "the header isn't cut");

    // A selection that touches a merged cell takes all of it.
    select(&mut ed, (0, 1), (1, 0));
    assert_eq!(ed.table_area().map(|(_, a)| a), Some(area(0, 1, 2, 1)));
    select(&mut ed, (0, 0), (0, 1));
    ed.table_action(A::MergeCells, 0.0);
    assert_eq!(text(&ed), "a\u{2028}d\u{2028}b\tc\nf\ng\th\ti");
    assert_eq!(props(&ed).merged, [area(0, 0, 2, 2)]);

    // Splitting leaves the text in the first cell.
    ed.table_action(A::SplitCells, 0.0);
    assert_eq!(text(&ed), "a\u{2028}d\u{2028}b\t\tc\n\t\tf\ng\th\ti");
    assert!(props(&ed).merged.is_empty());
    for _ in 0..3 {
        ed.undo();
    }
    assert_eq!(text(&ed), "a\tb\tc\nd\t\tf\ng\th\ti");
}

#[test]
fn a_merge_or_split_that_would_do_nothing_says_why() {
    let mut ed = with("a\tb\nc\td", vec![], &[]);
    at(&mut ed, 1, 1);
    assert!(ed.table_refusal(A::MergeCells).is_some());
    assert!(ed.table_refusal(A::SplitCells).is_some());
    let before = ed.doc().revision();
    ed.table_action(A::MergeCells, 0.0);
    ed.table_action(A::SplitCells, 0.0);
    assert_eq!(ed.doc().revision(), before);
    select(&mut ed, (0, 0), (0, 1));
    assert_eq!(ed.table_refusal(A::MergeCells), None);
}

#[test]
fn rows_and_columns_nobody_could_see_go_away() {
    let mut ed = with("a\tb\nc\td\ne\tf", vec![], &[]);
    select(&mut ed, (1, 0), (2, 1));
    ed.table_action(A::MergeCells, 0.0);
    // Two whole rows became one.
    assert_eq!(text(&ed), "a\tb\nc\u{2028}d\u{2028}e\u{2028}f");
    assert_eq!(props(&ed).merged, [area(1, 0, 1, 2)]);
    select(&mut ed, (0, 0), (1, 0));
    ed.table_action(A::MergeCells, 0.0);
    assert_eq!(table::grid(text(&ed)).len(), 1);
    assert_eq!((props(&ed).aligns.len(), props(&ed).merged.len()), (1, 0));
}

#[test]
fn row_and_column_commands_respect_merged_cells() {
    let start = two_level();
    let header = "Plot\tYield\n2025\t2026\n";
    assert_eq!(text(&start), format!("{header}b\t3\t4\na\t1\t2"));
    let run = |cell: (usize, usize), action| {
        let mut ed = two_level();
        at(&mut ed, cell.0, cell.1);
        ed.table_action(action, 0.0);
        (text(&ed).to_owned(), props(&ed).merged)
    };
    let merged = vec![area(0, 0, 2, 1), area(0, 1, 1, 2)];

    // Sorting leaves both header rows in place.
    let sorted = format!("{header}a\t1\t2\nb\t3\t4");
    assert_eq!(run((2, 0), A::SortAscending), (sorted, merged.clone()));
    // A column added inside a merged cell makes it wider.
    let (_, m) = run((1, 0), A::ColumnRight);
    assert_eq!(m, [area(0, 0, 2, 1), area(0, 1, 1, 3)]);
    // Deleting one of its columns makes it narrower, and never takes its text.
    let (t, m) = run((1, 0), A::DeleteColumn);
    assert_eq!(t, "Plot\tYield\n2026\nb\t4\na\t2");
    assert_eq!(m, [area(0, 0, 2, 1)]);
    // "Yield" goes with both its columns.
    let (t, m) = run((0, 0), A::MoveColumnRight);
    assert_eq!(t, "Yield\tPlot\n2025\t2026\n3\t4\tb\n1\t2\ta");
    assert_eq!(m, [area(0, 0, 1, 2), area(0, 2, 2, 1)]);
    // The header's rows, tied by "Plot", move together.
    let (t, m) = run((2, 0), A::MoveRowUp);
    assert_eq!(t, format!("b\t3\t4\n{header}a\t1\t2"));
    assert_eq!(m, [area(1, 0, 2, 1), area(1, 1, 1, 2)]);
}

#[test]
fn deleting_the_first_row_of_a_merged_cell_keeps_its_text() {
    let mut ed = with("h\ti\na\tb\nc\td\ne\tf", vec![], &[]);
    select(&mut ed, (1, 0), (2, 0));
    ed.table_action(A::MergeCells, 0.0);
    at(&mut ed, 1, 1);
    ed.table_action(A::DeleteRow, 0.0);
    assert_eq!(text(&ed), "h\ti\na\u{2028}c\td\ne\tf");
    assert!(props(&ed).merged.is_empty());
}

#[test]
fn enter_goes_down_through_merged_cells_in_the_same_column() {
    let mut ed = two_level();
    at(&mut ed, 0, 0);
    ed.newline(0.0);
    assert_eq!(cell(&ed), Some((2, 0)), "past both rows of Plot");
    at(&mut ed, 1, 1);
    assert_eq!(cell(&ed), Some((1, 2)));
    ed.newline(0.0);
    assert_eq!(cell(&ed), Some((2, 2)));
}

#[test]
fn cells_copied_from_merged_rows_stay_in_their_column() {
    let mut ed = two_level();
    select(&mut ed, (0, 1), (2, 2));
    let copied = ed.selected_fragment();
    assert_eq!(copied[0].text, "Yield\t\n\t2025\t2026\nb\t3\t4");
    assert_eq!(copied[0].spans, [Span::new(0, 5, Mark::Italic)]);
    // Pasted over merged cells, each has a place of its own.
    let mut to = two_level();
    at(&mut to, 0, 0);
    to.insert_text("1\t2\n3\t4", 0.0);
    assert_eq!(text(&to), "1\t2\t\n3\t4\t2026\nb\t3\t4\na\t1\t2");
}
