//! Blocks that hold other blocks (callouts, footnotes) or keep their text to themselves (tables, code,
//! math, pictures).

use feuillet_core::table::{self, Table};
use feuillet_core::{Attrs, BlockKind, Document, Editor, Mark, NewBlock, Pos, Selection};

fn callout(title: &str) -> NewBlock {
    NewBlock::new(
        BlockKind::Callout {
            kind: "note".into(),
            folded: None,
        },
        title,
    )
}

fn para(text: &str) -> NewBlock {
    NewBlock::new(BlockKind::Paragraph, text)
}

fn code(text: &str) -> NewBlock {
    NewBlock::new(
        BlockKind::Code {
            info: String::new(),
        },
        text,
    )
}

fn grid() -> NewBlock {
    NewBlock::new(
        BlockKind::Table(Table {
            aligns: vec![Default::default(); 2],
            ..Table::default()
        }),
        "a\tb\nc\td",
    )
}

fn editor(blocks: Vec<NewBlock>) -> Editor {
    Editor::new(Document::from_blocks(blocks))
}

fn at(ed: &Editor, block: usize, offset: usize) -> Pos {
    Pos::new(ed.doc().blocks()[block].id, offset)
}

fn select(ed: &mut Editor, a: (usize, usize), h: (usize, usize)) {
    let sel = Selection {
        anchor: at(ed, a.0, a.1),
        head: at(ed, h.0, h.1),
    };
    ed.set_selection(sel);
}

fn caret(ed: &mut Editor, b: usize, o: usize) {
    select(ed, (b, o), (b, o));
}

fn depths(ed: &Editor) -> Vec<(String, u8)> {
    ed.doc()
        .blocks()
        .iter()
        .map(|b| (b.text.clone(), b.depth))
        .collect()
}

#[test]
fn enter_goes_into_a_callout_and_an_empty_line_leaves_it() {
    let mut ed = editor(vec![callout("T")]);
    caret(&mut ed, 0, 1);
    ed.newline(0.0);
    ed.insert_text("inside", 1.0);
    ed.newline(2.0);
    assert_eq!(ed.doc().blocks()[2].depth, 1);
    ed.newline(3.0);
    ed.insert_text("after", 4.0);
    assert_eq!(
        depths(&ed),
        [("T".into(), 0), ("inside".into(), 1), ("after".into(), 0)]
    );
}

#[test]
fn turning_a_callout_into_text_frees_its_content() {
    let mut ed = editor(vec![
        callout("T"),
        para("in").depth(1),
        callout("U").depth(1),
        para("deep").depth(2),
    ]);
    caret(&mut ed, 0, 0);
    ed.delete_backward(false, 0.0);
    assert_eq!(
        depths(&ed),
        [
            ("T".into(), 0),
            ("in".into(), 0),
            ("U".into(), 0),
            ("deep".into(), 1)
        ]
    );
    ed.undo();
    assert_eq!(ed.doc().blocks()[3].depth, 2);
}

#[test]
fn deleting_a_callout_block_takes_its_content() {
    let mut ed = editor(vec![callout("T"), para("in").depth(1), para("out")]);
    caret(&mut ed, 0, 0);
    ed.delete_blocks(0.0);
    assert_eq!(depths(&ed), [("out".into(), 0)]);
}

#[test]
fn deleting_text_across_cells_keeps_the_grid() {
    let mut ed = editor(vec![grid()]);
    select(&mut ed, (0, 0), (0, 7));
    ed.delete_selection(0.0);
    assert_eq!(ed.doc().blocks()[0].text, table::empty_text(2, 2));
    // Backspace at the start of a cell doesn't reach the cell before.
    ed.undo();
    caret(&mut ed, 0, 4);
    ed.delete_backward(true, 1.0);
    assert_eq!(ed.doc().blocks()[0].text, "a\tb\nc\td");
}

#[test]
fn a_mark_over_cells_covers_each_cell_and_no_separator() {
    let mut ed = editor(vec![grid()]);
    select(&mut ed, (0, 0), (0, 3));
    ed.toggle_mark(Mark::Bold, 0.0);
    assert_eq!(ed.doc().blocks()[0].spans.len(), 2);
    ed.toggle_mark(Mark::Bold, 1.0);
    assert!(ed.doc().blocks()[0].spans.is_empty());
}

#[test]
fn a_selection_ending_in_code_never_joins_text_to_it() {
    let mut ed = editor(vec![para("before"), code("one\ntwo"), para("after")]);
    select(&mut ed, (0, 3), (1, 4));
    ed.delete_selection(0.0);
    assert_eq!(depths(&ed)[..2], [("bef".into(), 0), ("two".into(), 0)]);
    assert!(matches!(ed.doc().blocks()[1].kind, BlockKind::Code { .. }));
    // Selected to its end, the code goes away.
    ed.undo();
    select(&mut ed, (0, 3), (1, 7));
    ed.delete_selection(1.0);
    assert_eq!(depths(&ed), [("bef".into(), 0), ("after".into(), 0)]);
}

#[test]
fn a_copied_table_is_pasted_as_a_table() {
    let mut ed = editor(vec![grid(), para("xy")]);
    select(&mut ed, (0, 0), (0, 7));
    let frag = ed.selected_fragment();
    caret(&mut ed, 1, 1);
    ed.insert_fragment(&frag, 0.0);
    let texts: Vec<String> = depths(&ed).into_iter().map(|(t, _)| t).collect();
    assert_eq!(texts, ["a\tb\nc\td", "x", "a\tb\nc\td", "y"]);
    // Into a cell, only as text.
    caret(&mut ed, 0, 0);
    ed.insert_fragment(&frag, 1.0);
    assert_eq!(table::grid(&ed.doc().blocks()[0].text).len(), 2);
}

#[test]
fn typing_a_formula_or_a_note_marks_its_source() {
    let mut ed = editor(vec![para("")]);
    for c in "soit $x^2$ et[^1]".chars() {
        ed.type_text(&c.to_string(), 0.0);
    }
    let b = &ed.doc().blocks()[0];
    assert_eq!(b.text, "soit $x^2$ et[^1]");
    let found = feuillet_core::inline::tokens(b);
    assert_eq!(found.len(), 2, "{found:?}");
    // Undo gives the literal text back.
    ed.undo();
    assert_eq!(ed.doc().blocks()[0].spans.len(), 1);
}

#[test]
fn an_inserted_block_replaces_an_empty_line_and_leaves_one_after() {
    let mut ed = editor(vec![para("")]);
    let image = NewBlock::new(
        BlockKind::Image {
            url: "a.png".into(),
            attrs: Attrs::default(),
        },
        "",
    );
    ed.insert_block(image, 0.0);
    assert_eq!(ed.doc().len(), 2);
    assert!(matches!(ed.doc().blocks()[0].kind, BlockKind::Image { .. }));
    ed.undo();
    assert_eq!(ed.doc().len(), 1);
}
