use feuillet_core::typography::{Options, Typography};
use feuillet_core::{BlockKind, Document, Editor, Mark, Pos, Selection, Span};

fn ed(lines: &[&str]) -> Editor {
    Editor::new(Document::from_blocks(
        lines
            .iter()
            .map(|l| (BlockKind::Paragraph, (*l).to_owned())),
    ))
}

fn pos(ed: &Editor, block: usize, offset: usize) -> Pos {
    Pos::new(ed.doc().blocks()[block].id, offset)
}

fn select(ed: &mut Editor, a: (usize, usize), h: (usize, usize)) {
    let sel = Selection {
        anchor: pos(ed, a.0, a.1),
        head: pos(ed, h.0, h.1),
    };
    ed.set_selection(sel);
}

fn typ(ed: &mut Editor, s: &str) {
    for (i, c) in s.chars().enumerate() {
        ed.type_text(&c.to_string(), i as f64 * 0.01);
    }
}

#[test]
fn bold_across_two_blocks_then_toggled_off() {
    let mut e = ed(&["alpha", "beta"]);
    select(&mut e, (0, 2), (1, 2));
    e.toggle_mark(Mark::Bold, 0.0);
    assert_eq!(e.doc().blocks()[0].spans, [Span::new(2, 5, Mark::Bold)]);
    assert_eq!(e.doc().blocks()[1].spans, [Span::new(0, 2, Mark::Bold)]);
    assert_eq!(e.active_marks(), [Mark::Bold]);
    e.toggle_mark(Mark::Bold, 1.0);
    assert!(e.doc().blocks().iter().all(|b| b.spans.is_empty()));
}

#[test]
fn typing_continues_bold_but_ctrl_b_at_the_caret_stops_it() {
    let mut e = ed(&[""]);
    e.toggle_mark(Mark::Bold, 0.0);
    typ(&mut e, "gras");
    e.toggle_mark(Mark::Bold, 1.0);
    typ(&mut e, " fin");
    let b = &e.doc().blocks()[0];
    assert_eq!(b.text, "gras fin");
    assert_eq!(b.spans, [Span::new(0, 4, Mark::Bold)]);
}

#[test]
fn markdown_shortcuts_make_blocks_and_marks_and_undo_gives_the_literal_text() {
    let mut e = ed(&[""]);
    typ(&mut e, "## Titre");
    assert_eq!(e.doc().blocks()[0].kind, BlockKind::Heading(2));
    assert_eq!(e.doc().blocks()[0].text, "Titre");

    let mut e = ed(&[""]);
    typ(&mut e, "- [ ] tâche");
    assert_eq!(
        e.doc().blocks()[0].kind,
        BlockKind::ListItem {
            ordered: false,
            checked: Some(false)
        }
    );

    let mut e = ed(&[""]);
    typ(&mut e, "un **mot** ici");
    let b = &e.doc().blocks()[0];
    assert_eq!(b.text, "un mot ici");
    assert_eq!(b.spans, [Span::new(3, 6, Mark::Bold)]);

    let mut e = ed(&[""]);
    typ(&mut e, "a **b**");
    e.undo();
    assert_eq!(e.doc().blocks()[0].text, "a **b**");
}

#[test]
fn a_typed_link_becomes_one_and_the_text_after_it_does_not() {
    for (typed, url) in [
        ("https://www.google.com", "https://www.google.com"),
        ("https://x.org/_a_/*b*?q=$1$", "https://x.org/_a_/*b*?q=$1$"),
        ("https://x.org/Rust_(jeu)", "https://x.org/Rust_(jeu)"),
        ("<notes.md>", "notes.md"),
    ] {
        for french in [false, true] {
            let mut e = ed(&[""]);
            if french {
                e.set_typography(Typography::new("fr", Options::default()));
            }
            typ(&mut e, &format!("Va [**click** here]({typed}) ici"));
            let b = &e.doc().blocks()[0];
            assert_eq!(b.text, "Va click here ici", "{typed}");
            let link = Span::new(3, 13, Mark::Link(url.to_owned()));
            assert!(b.spans.contains(&link), "{:?}", b.spans);
            assert!(b.spans.contains(&Span::new(3, 8, Mark::Bold)));
        }
    }
    // One undo gives back what was typed.
    let mut e = ed(&[""]);
    typ(&mut e, "[a](b.md)");
    e.undo();
    assert_eq!(e.doc().blocks()[0].text, "[a](b.md)");
    assert!(e.doc().blocks()[0].spans.is_empty());
}

#[test]
fn inline_shortcuts_leave_ordinary_text_alone() {
    for s in [
        "t[i](x)",
        "[a]()",
        "[a](b c)",
        "a](b)",
        "2*3*4 = 24",
        "snake_case_name",
        "a ** b **",
        "prix : 5 * 3",
    ] {
        let mut e = ed(&[""]);
        typ(&mut e, s);
        let b = &e.doc().blocks()[0];
        assert_eq!(b.text, s, "{s:?} should stay literal");
        assert!(b.spans.is_empty(), "{s:?} got marks {:?}", b.spans);
    }
}

#[test]
fn three_dashes_make_a_divider_with_a_paragraph_after() {
    let mut e = ed(&[""]);
    typ(&mut e, "---");
    let kinds: Vec<_> = e.doc().blocks().iter().map(|b| b.kind.clone()).collect();
    assert_eq!(kinds, [BlockKind::Divider, BlockKind::Paragraph]);
    assert_eq!(e.selection().head, pos(&e, 1, 0));
    // Backspace at the start of the paragraph removes the divider.
    e.delete_backward(false, 5.0);
    assert_eq!(e.doc().len(), 1);
    assert_eq!(e.doc().blocks()[0].kind, BlockKind::Paragraph);
}

#[test]
fn tab_nests_a_list_item_at_most_one_level_below_the_previous() {
    let item = BlockKind::ListItem {
        ordered: false,
        checked: None,
    };
    let mut e = Editor::new(Document::from_blocks([
        (item.clone(), "un".to_owned()),
        (item.clone(), "deux".to_owned()),
    ]));
    e.set_selection(Selection::caret(pos(&e, 1, 0)));
    e.indent(1, 0.0);
    e.indent(1, 1.0);
    assert_eq!(e.doc().blocks()[1].indent, 1);
    e.set_selection(Selection::caret(pos(&e, 0, 0)));
    e.indent(1, 2.0);
    assert_eq!(
        e.doc().blocks()[0].indent,
        0,
        "the first item has no parent"
    );
    // Enter keeps the level; Enter again on the empty item outdents it.
    e.set_selection(Selection::caret(pos(&e, 1, 4)));
    e.newline(3.0);
    assert_eq!(e.doc().blocks()[2].indent, 1);
    e.newline(4.0);
    assert_eq!(e.doc().blocks()[2].indent, 0);
}

#[test]
fn a_link_is_set_on_a_selection_and_removed_at_the_caret() {
    let mut e = ed(&["voir le site"]);
    select(&mut e, (0, 8), (0, 12));
    e.set_link(Some("https://example.org".into()), 0.0);
    assert_eq!(
        e.link_at(pos(&e, 0, 10)),
        Some((8, 12, "https://example.org".into()))
    );
    e.set_selection(Selection::caret(pos(&e, 0, 10)));
    e.set_link(None, 1.0);
    assert!(e.doc().blocks()[0].spans.is_empty());
}

#[test]
fn shift_enter_breaks_the_line_inside_the_block() {
    let mut e = ed(&["ab"]);
    e.set_selection(Selection::caret(pos(&e, 0, 1)));
    e.line_break(0.0);
    assert_eq!(e.doc().len(), 1);
    assert_eq!(e.doc().blocks()[0].text, "a\nb");
}

#[test]
fn copying_and_pasting_blocks_keeps_kinds_and_marks() {
    let item = BlockKind::ListItem {
        ordered: false,
        checked: None,
    };
    let mut e = Editor::new(Document::from_blocks([
        feuillet_core::NewBlock::new(BlockKind::Heading(2), "Titre"),
        feuillet_core::NewBlock::new(item.clone(), "gras ici").spans(vec![Span::new(
            0,
            4,
            Mark::Bold,
        )]),
        feuillet_core::NewBlock::new(BlockKind::Paragraph, "fin"),
    ]));
    select(&mut e, (0, 2), (1, 4));
    let frag = e.selected_fragment();
    assert_eq!(frag.len(), 2);
    assert_eq!(frag[1].spans, [Span::new(0, 4, Mark::Bold)]);
    e.set_selection(Selection::caret(pos(&e, 2, 3)));
    e.insert_fragment(&frag, 0.0);
    let texts: Vec<_> = e.doc().blocks().iter().map(|b| b.text.as_str()).collect();
    assert_eq!(texts, ["Titre", "gras ici", "fintre", "gras"]);
    assert_eq!(e.doc().blocks()[3].kind, item);
    assert_eq!(e.doc().blocks()[3].spans, [Span::new(0, 4, Mark::Bold)]);
    e.undo();
    assert_eq!(e.doc().len(), 3);
}

#[test]
fn a_slash_command_replaces_the_typed_query_in_one_undo_step() {
    let mut e = ed(&["note /tit"]);
    let (from, to) = (pos(&e, 0, 5), pos(&e, 0, 9));
    e.convert_typed(
        from,
        to,
        feuillet_core::BlockAction::Kind(BlockKind::Heading(1)),
        0.0,
    );
    assert_eq!(e.doc().blocks()[0].kind, BlockKind::Heading(1));
    assert_eq!(e.doc().blocks()[0].text, "note ");
    e.undo();
    assert_eq!(e.doc().blocks()[0].text, "note /tit");
}

#[test]
fn replacing_keeps_marks_and_undoes_in_one_step() {
    use feuillet_core::find::{FindOptions, find_all};
    let mut e = Editor::new(Document::from_blocks([
        feuillet_core::NewBlock::new(BlockKind::Paragraph, "un chat, le Chat")
            .spans(vec![Span::new(3, 7, Mark::Bold)]),
        feuillet_core::NewBlock::new(BlockKind::Paragraph, "chats"),
    ]));
    let found = find_all(e.doc(), "chat", FindOptions::default());
    assert_eq!(found.len(), 3);
    e.replace(&found, "chien", 0.0);
    let texts: Vec<_> = e.doc().blocks().iter().map(|b| b.text.clone()).collect();
    assert_eq!(texts, ["un chien, le chien", "chiens"]);
    assert_eq!(
        e.doc().blocks()[0].spans,
        [Span::new(3, 8, Mark::Bold)],
        "the bold word stays bold"
    );
    e.undo();
    assert_eq!(e.doc().blocks()[0].text, "un chat, le Chat");
    assert_eq!(e.doc().blocks()[1].text, "chats");
}
