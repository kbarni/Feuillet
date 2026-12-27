//! Moving, deleting and duplicating whole blocks and sections, and the front matter.

use feuillet_core::{Attrs, BlockKind, Document, Editor, NewBlock, Pos, Selection};

const ITEM: BlockKind = BlockKind::ListItem {
    ordered: false,
    checked: None,
};

fn ed(blocks: Vec<NewBlock>) -> Editor {
    Editor::new(Document::from_blocks(blocks))
}

fn texts(e: &Editor) -> Vec<&str> {
    e.doc().blocks().iter().map(|b| b.text.as_str()).collect()
}

fn caret(e: &mut Editor, i: usize) {
    let id = e.doc().blocks()[i].id;
    e.set_selection(Selection::caret(Pos::new(id, 0)));
}

fn h(level: u8, t: &str) -> NewBlock {
    NewBlock::new(BlockKind::Heading(level), t)
}

fn p(t: &str) -> NewBlock {
    NewBlock::new(BlockKind::Paragraph, t)
}

#[test]
fn moving_blocks_keeps_the_caret_and_fixes_nesting() {
    let mut e = ed(vec![
        p("intro"),
        NewBlock::new(ITEM, "a"),
        NewBlock::new(ITEM, "b").indent(1),
        p("fin"),
    ]);
    // Moving the nested item above its parent: it can't stay nested under the paragraph.
    caret(&mut e, 2);
    let caret_before = e.selection();
    e.move_blocks(true, 0.0);
    assert_eq!(texts(&e), ["intro", "b", "a", "fin"]);
    assert_eq!(e.doc().blocks()[1].indent, 0);
    assert_eq!(
        e.selection(),
        caret_before,
        "the caret moves with its block"
    );
    e.move_blocks(true, 0.0);
    e.move_blocks(true, 0.0); // already first: nothing happens
    assert_eq!(texts(&e), ["b", "intro", "a", "fin"]);
    e.undo();
    e.undo();
    assert_eq!(texts(&e), ["intro", "a", "b", "fin"]);
    assert_eq!(
        e.doc().blocks()[2].indent,
        1,
        "undo restores the nesting too"
    );
}

#[test]
fn sections_move_past_their_siblings_but_not_out_of_their_parent() {
    let doc = vec![
        h(1, "Titre"),
        h(2, "A"),
        p("a1"),
        h(3, "A.1"),
        p("a11"),
        h(2, "B"),
        p("b1"),
        h(1, "Annexe"),
    ];
    let mut e = ed(doc);
    caret(&mut e, 6); // in B
    e.move_section(None, true, 0.0);
    assert_eq!(
        texts(&e),
        ["Titre", "B", "b1", "A", "a1", "A.1", "a11", "Annexe"]
    );
    e.move_section(None, true, 0.0); // B is now the first H2 under Titre
    assert_eq!(texts(&e)[1], "B");
    let a = e.doc().blocks()[3].id;
    e.move_section(Some(a), false, 0.0); // A is the last H2 before Annexe (an H1)
    assert_eq!(texts(&e)[3], "A");

    // Dragging in the outline: any place, but not inside itself.
    let annexe = e.doc().blocks()[7].id;
    let titre = e.doc().blocks()[0].id;
    e.move_section_to(annexe, Some(titre), 0.0);
    assert_eq!(texts(&e)[..2], ["Annexe", "Titre"]);
    let b = e.doc().blocks()[2].id;
    let b1 = e.doc().blocks()[3].id;
    let before = texts(&e).join("|");
    e.move_section_to(b, Some(b1), 0.0);
    assert_eq!(texts(&e).join("|"), before);
}

#[test]
fn deleting_and_duplicating_blocks_undo_in_one_step() {
    let mut e = ed(vec![
        p("un"),
        NewBlock::new(ITEM, "deux").indent(0),
        p("trois"),
    ]);
    let (a, b) = (e.doc().blocks()[0].id, e.doc().blocks()[1].id);
    e.set_selection(Selection {
        anchor: Pos::new(a, 1),
        head: Pos::new(b, 2),
    });
    e.duplicate_blocks(0.0);
    assert_eq!(texts(&e), ["un", "deux", "un", "deux", "trois"]);
    e.delete_blocks(0.0);
    assert_eq!(texts(&e), ["un", "deux", "trois"]);
    e.undo();
    e.undo();
    assert_eq!(texts(&e), ["un", "deux", "trois"]);

    // Deleting everything leaves an empty paragraph.
    e.select_all();
    e.delete_blocks(0.0);
    assert_eq!(texts(&e), [""]);
    e.undo();
    assert_eq!(texts(&e), ["un", "deux", "trois"]);
}

#[test]
fn a_copy_does_not_take_the_name_of_the_original() {
    let id = |l: &str| Attrs {
        id: Some(l.to_owned()),
        kv: vec![("width".to_owned(), "50%".to_owned())],
        ..Attrs::default()
    };
    let note = |l: &str| BlockKind::FootnoteDef {
        label: l.to_owned(),
    };
    let image = BlockKind::Image {
        url: "x.png".to_owned(),
        attrs: id("fig:x"),
    };
    let mut e = ed(vec![
        h(1, "Titre {#sec:t}"),
        p("Texte ^abcd"),
        NewBlock::new(image, "Vigne"),
        NewBlock::new(note("1"), "note"),
        NewBlock::new(note("2"), "autre"),
    ]);
    e.select_all();
    e.duplicate_blocks(0.0);
    let copy = &e.doc().blocks()[5..];
    assert_eq!(copy[0].text, "Titre");
    assert_eq!(copy[1].text, "Texte");
    assert!(matches!(&copy[2].kind, BlockKind::Image { attrs, .. }
        if attrs.id.is_none() && attrs.kv.len() == 1));
    assert_eq!([&copy[3].kind, &copy[4].kind], [&note("3"), &note("4")]);
    e.undo();
    assert_eq!(e.doc().len(), 5);
}

#[test]
fn items_under_one_that_moves_out_follow_it() {
    let item = |t: &str, i| NewBlock::new(ITEM, t).indent(i);
    let indents = |e: &Editor| -> Vec<u8> { e.doc().blocks().iter().map(|b| b.indent).collect() };
    let mut e = ed(vec![item("a", 0), item("b", 1), item("c", 2), item("d", 1)]);
    caret(&mut e, 1);
    e.indent(-1, 0.0);
    assert_eq!(indents(&e), [0, 0, 1, 1]);
    e.undo();
    caret(&mut e, 0);
    e.set_kind(BlockKind::Paragraph, 1.0);
    assert_eq!(indents(&e), [0, 0, 1, 0]);
    e.undo();
    assert_eq!(indents(&e), [0, 1, 2, 1]);
}

#[test]
fn front_matter_changes_are_undoable() {
    let mut e = ed(vec![p("texte")]);
    e.set_front_matter(Some("title: Essai".to_owned()), 0.0);
    assert_eq!(e.doc().front_matter.as_deref(), Some("title: Essai"));
    e.undo();
    assert_eq!(e.doc().front_matter, None);
}

#[test]
fn dragged_blocks_land_before_the_target() {
    let mut e = ed(vec![p("a"), p("b"), p("c"), p("d")]);
    let ids: Vec<_> = e.doc().blocks().iter().map(|b| b.id).collect();
    e.move_blocks_to(ids[0], ids[1], Some(ids[3]), 0.0);
    assert_eq!(texts(&e), ["c", "a", "b", "d"]);
    e.move_blocks_to(ids[3], ids[3], Some(ids[2]), 0.0);
    assert_eq!(texts(&e), ["d", "c", "a", "b"]);
    e.move_blocks_to(ids[2], ids[2], None, 0.0);
    assert_eq!(texts(&e), ["d", "a", "b", "c"]);
    e.move_blocks_to(ids[0], ids[0], Some(ids[1]), 0.0); // right before the next one: no move
    assert_eq!(texts(&e), ["d", "a", "b", "c"]);
}

#[test]
fn a_pasted_run_of_blocks_lands_in_order_and_undoes_in_one_step() {
    let mut e = ed(vec![p("avant"), p("après")]);
    caret(&mut e, 1);
    let run: Vec<NewBlock> = (0..5).map(|i| h(2, &format!("t{i}"))).collect();
    e.insert_fragment(&run, 0.0);
    let after = ["avant", "t0", "t1", "t2", "t3", "t4après"];
    assert_eq!(texts(&e), after);
    for b in e.doc().blocks() {
        assert_eq!(e.doc().get(b.id).map(|f| &f.text), Some(&b.text));
    }
    e.undo();
    assert_eq!(texts(&e), ["avant", "après"]);
    e.redo();
    assert_eq!(texts(&e), after);
}
