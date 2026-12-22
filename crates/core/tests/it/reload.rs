//! Replacing the document with a version another program wrote.

use feuillet_core::{BlockKind, Document, Editor, Pos, Selection};

fn doc(lines: &[&str]) -> Document {
    Document::from_blocks(
        lines
            .iter()
            .map(|l| (BlockKind::Paragraph, (*l).to_owned())),
    )
}

/// An editor with the caret in block `block`, at `offset`.
fn editor(lines: &[&str], block: usize, offset: usize) -> Editor {
    let mut ed = Editor::new(doc(lines));
    let id = ed.doc().blocks()[block].id;
    ed.set_selection(Selection::caret(Pos::new(id, offset)));
    ed
}

/// The caret as (text of its block, offset).
fn caret(ed: &Editor) -> (String, usize) {
    let head = ed.selection().head;
    let text = ed.doc().get(head.block).map(|b| b.text.clone());
    (text.unwrap_or_default(), head.offset)
}

#[test]
fn unchanged_blocks_keep_their_ids_and_the_caret() {
    let mut ed = editor(&["un", "deux", "trois", "quatre"], 2, 3);
    let id = ed.selection().head.block;
    // Edits on both sides of the caret's block, which moves down.
    ed.replace_document(&doc(&["nouveau", "un", "2", "trois", "4", "cinq"]), 0.0);
    assert_eq!(ed.selection().head.block, id);
    assert_eq!(caret(&ed), ("trois".to_owned(), 3));
}

#[test]
fn the_caret_stays_on_its_text_when_its_block_changes() {
    // Before "monde"; the text added earlier in the block pushes it along.
    let mut ed = editor(&["Bonjour monde"], 0, 8);
    ed.replace_document(&doc(&["Bonjour le monde"]), 0.0);
    assert_eq!(caret(&ed), ("Bonjour le monde".to_owned(), 11));
}

#[test]
fn the_caret_goes_to_the_next_block_when_its_block_is_gone() {
    let mut ed = editor(&["un", "deux", "trois"], 1, 2);
    ed.replace_document(&doc(&["un", "trois"]), 0.0);
    assert_eq!(caret(&ed), ("trois".to_owned(), 0));
}

#[test]
fn the_same_content_is_not_an_undo_step() {
    let mut ed = editor(&["un", "deux"], 1, 1);
    assert!(!ed.replace_document(&doc(&["un", "deux"]), 0.0));
    assert!(!ed.can_undo());
}
