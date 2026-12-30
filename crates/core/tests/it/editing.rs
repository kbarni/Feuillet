use feuillet_core::{BlockKind, Document, Editor, Motion, Pos, Selection};

fn doc(lines: &[&str]) -> Document {
    Document::from_blocks(
        lines
            .iter()
            .map(|l| (BlockKind::Paragraph, (*l).to_owned())),
    )
}

fn texts(ed: &Editor) -> Vec<String> {
    ed.doc().blocks().iter().map(|b| b.text.clone()).collect()
}

fn pos(ed: &Editor, block: usize, offset: usize) -> Pos {
    Pos::new(ed.doc().blocks()[block].id, offset)
}

#[test]
fn deleting_a_selection_across_three_blocks_joins_the_ends() {
    let mut ed = Editor::new(doc(&["Première ligne", "deuxième", "troisième ligne"]));
    let sel = Selection {
        anchor: pos(&ed, 0, 8),
        head: pos(&ed, 2, 9),
    };
    ed.set_selection(sel);
    assert_eq!(ed.selected_text(), " ligne\ndeuxième\ntroisième");
    ed.delete_backward(false, 0.0);
    assert_eq!(texts(&ed), ["Première ligne"]);
    assert_eq!(ed.selection(), Selection::caret(pos(&ed, 0, 8)));
}

#[test]
fn typing_over_a_backwards_selection_replaces_it() {
    let mut ed = Editor::new(doc(&["abc", "def"]));
    ed.set_selection(Selection {
        anchor: pos(&ed, 1, 1),
        head: pos(&ed, 0, 2),
    });
    ed.insert_text("é", 0.0);
    assert_eq!(texts(&ed), ["abéef"]);
}

#[test]
fn pasting_lines_creates_blocks_and_undo_is_one_step() {
    let mut ed = Editor::new(doc(&["début fin"]));
    ed.set_selection(Selection::caret(pos(&ed, 0, 6)));
    ed.insert_text("un\r\ndeux\ntrois ", 0.0);
    assert_eq!(texts(&ed), ["début un", "deux", "trois fin"]);
    ed.undo();
    assert_eq!(texts(&ed), ["début fin"]);
}

#[test]
fn a_typing_burst_undoes_together_but_a_pause_splits_it() {
    let mut ed = Editor::new(doc(&[""]));
    for (i, c) in "ab".chars().enumerate() {
        ed.insert_text(&c.to_string(), i as f64 * 0.1);
    }
    ed.insert_text("c", 5.0);
    ed.undo();
    assert_eq!(texts(&ed), ["ab"]);
    ed.undo();
    assert_eq!(texts(&ed), [""]);
}

#[test]
fn moving_the_caret_ends_a_typing_burst() {
    let mut ed = Editor::new(doc(&[""]));
    ed.insert_text("a", 0.0);
    ed.move_caret(Motion::Left, false);
    ed.move_caret(Motion::Right, false);
    ed.insert_text("b", 0.1);
    ed.undo();
    assert_eq!(texts(&ed), ["a"]);
}

#[test]
fn backspace_at_block_start_unlists_then_joins() {
    let item = BlockKind::ListItem {
        ordered: false,
        checked: None,
    };
    let mut ed = Editor::new(Document::from_blocks([
        (BlockKind::Paragraph, "avant".to_owned()),
        (item, "point".to_owned()),
    ]));
    ed.set_selection(Selection::caret(pos(&ed, 1, 0)));
    ed.delete_backward(false, 0.0);
    assert_eq!(ed.doc().blocks()[1].kind, BlockKind::Paragraph);
    ed.delete_backward(false, 1.0);
    assert_eq!(texts(&ed), ["avantpoint"]);
}

#[test]
fn enter_in_an_empty_list_item_leaves_the_list() {
    let item = BlockKind::ListItem {
        ordered: false,
        checked: Some(true),
    };
    let mut ed = Editor::new(Document::from_blocks([(item, "fait".to_owned())]));
    ed.move_caret(Motion::BlockEnd, false);
    ed.newline(0.0);
    let new = &ed.doc().blocks()[1];
    assert_eq!(
        new.kind,
        BlockKind::ListItem {
            ordered: false,
            checked: Some(false)
        }
    );
    ed.newline(1.0);
    assert_eq!(ed.doc().blocks()[1].kind, BlockKind::Paragraph);
    assert_eq!(ed.doc().len(), 2);
}

#[test]
fn caret_steps_over_a_combining_accent_and_across_blocks() {
    let mut ed = Editor::new(doc(&["e\u{301}", "x"]));
    ed.move_caret(Motion::Right, false);
    assert_eq!(ed.selection().head, pos(&ed, 0, 2));
    ed.move_caret(Motion::Right, false);
    assert_eq!(ed.selection().head, pos(&ed, 1, 0));
    ed.delete_backward(false, 0.0);
    assert_eq!(texts(&ed), ["e\u{301}x"]);
    ed.delete_backward(false, 0.1);
    assert_eq!(texts(&ed), ["x"]);
}

#[test]
fn a_note_is_written_in_place_and_enter_ends_it() {
    use feuillet_core::keymap::Command;
    let mut e = Editor::new(Document::from_blocks([(
        BlockKind::Paragraph,
        "un deux".to_owned(),
    )]));
    e.set_selection(Selection::caret(Pos::new(e.doc().first().id, 2)));
    assert!(Command::Comment.run(&mut e, 0.0));
    e.type_text("à", 0.0);
    e.type_text("!", 0.0);
    e.newline(0.0);
    e.type_text("x", 0.0);
    let b = e.doc().first();
    assert_eq!((e.doc().len(), b.text.as_str()), (1, "un<!-- à! -->x deux"));
    let count = feuillet_core::count::count_document(e.doc());
    assert_eq!(count.words, 2, "the note isn't counted");
    assert_eq!(feuillet_core::comments::without(b), "unx deux");
    while e.doc().first().text != "un deux" {
        assert!(e.can_undo());
        e.undo();
    }
}

#[test]
fn the_book_layout_is_turned_on_and_off_in_one_step_and_leaves_the_other_properties()
-> Result<(), feuillet_core::props::PropError> {
    let mut doc = Document::from_blocks([(BlockKind::Paragraph, "Texte.".to_owned())]);
    let before = Some("---\nlang: fr\n---\n\n".to_owned());
    doc.front_matter = before.clone();
    let mut e = Editor::new(doc);
    let layout = |e: &Editor| feuillet_core::props::layout(e.doc().front_matter.as_deref());
    assert!(e.toggle_layout("book", 0.0)?);
    assert_eq!(layout(&e).as_deref(), Some(feuillet_core::props::BOOK));
    e.undo();
    assert_eq!(e.doc().front_matter, before);
    e.redo();
    assert!(!e.toggle_layout("book", 1.0)?);
    assert_eq!(e.doc().front_matter, before);
    Ok(())
}

#[test]
fn a_book_and_a_manuscript_replace_each_other_and_keep_the_contents()
-> Result<(), feuillet_core::props::PropError> {
    use feuillet_core::keymap::Command;
    use feuillet_core::props::{CONTENTS, layout, says};
    let mut e = Editor::new(Document::from_blocks([(
        BlockKind::Paragraph,
        "Texte.".to_owned(),
    )]));
    let mut run = |cmd| match e.run_layout(cmd, 0.0) {
        Some(said) => said.map(|_| {
            let fm = e.doc().front_matter.as_deref();
            (layout(fm), says(fm, CONTENTS) == Some(true))
        }),
        None => Ok((None, false)),
    };
    assert_eq!(run(Command::BookContents)?, (None, true));
    assert_eq!(run(Command::BookLayout)?, (Some("book".into()), true));
    let manuscript = Some("manuscript".to_owned());
    assert_eq!(run(Command::ManuscriptLayout)?, (manuscript, true));
    assert_eq!(run(Command::ManuscriptLayout)?, (None, true));
    assert_eq!(run(Command::BookContents)?, (None, false));
    Ok(())
}
