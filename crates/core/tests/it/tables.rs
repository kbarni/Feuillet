//! Table commands: what happens to the cells, their marks and the caret.

use feuillet_core::table::{self, Table};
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
