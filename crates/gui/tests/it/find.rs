//! Find and replace in the document, from the keyboard.

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use feuillet_core::{BlockKind, Document};
use feuillet_gui::app::App;

fn harness(lines: &[&str]) -> Harness<'static, App> {
    let doc = Document::from_blocks(
        lines
            .iter()
            .map(|l| (BlockKind::Paragraph, (*l).to_owned())),
    );
    let mut h = Harness::builder()
        .with_size([900.0, 600.0])
        .build_ui_state(|ui, app: &mut App| app.ui(ui), App::new(doc));
    h.run();
    h
}

fn key(h: &mut Harness<'_, App>, key: Key, modifiers: Modifiers) {
    h.event(Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    });
    h.run();
}

fn type_str(h: &mut Harness<'_, App>, s: &str) {
    for c in s.chars() {
        h.event(Event::Text(c.to_string()));
    }
    h.run();
}

fn texts(h: &Harness<'_, App>) -> Vec<String> {
    h.state()
        .view
        .editor
        .doc()
        .blocks()
        .iter()
        .map(|b| b.text.clone())
        .collect()
}

/// (block index, start, end) of the selection.
fn selected(h: &Harness<'_, App>) -> (usize, usize, usize) {
    let ed = &h.state().view.editor;
    let sel = ed.selection();
    let i = ed.doc().index_of(sel.anchor.block).unwrap_or(usize::MAX);
    (i, sel.anchor.offset, sel.head.offset)
}

#[test]
fn typing_a_query_selects_matches_and_enter_moves_through_them() {
    let mut h = harness(&["Le chat dort.", "Un autre Chat, un châton."]);
    key(&mut h, Key::F, Modifiers::COMMAND);
    type_str(&mut h, "chat");
    assert_eq!(
        selected(&h),
        (0, 3, 7),
        "the first match from the caret is selected"
    );
    assert!(
        h.query_by_label("1 / 3").is_some(),
        "the count says which match"
    );
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(selected(&h), (1, 9, 13));
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(selected(&h), (1, 18, 22), "accents don't matter by default");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(selected(&h), (0, 3, 7), "it wraps around");
    key(&mut h, Key::Enter, Modifiers::SHIFT);
    assert_eq!(selected(&h), (1, 18, 22), "Shift+Enter goes back");

    // Escape closes the bar; the caret is on the match and typing replaces it.
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert!(h.query_by_label("Find").is_none());
    type_str(&mut h, "chat");
    assert_eq!(texts(&h)[1], "Un autre Chat, un chaton.");
}

#[test]
fn replace_one_then_all_and_undo_restores() {
    let mut h = harness(&["rouge, rouge et rouge"]);
    key(&mut h, Key::H, Modifiers::COMMAND);
    // Nothing to find yet: the query has focus, and Tab goes to the replacement.
    type_str(&mut h, "rouge");
    key(&mut h, Key::Tab, Modifiers::NONE);
    type_str(&mut h, "vert");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(texts(&h), ["vert, rouge et rouge"]);
    assert_eq!(selected(&h), (0, 6, 11), "the next match is selected");

    h.get_by_label("Replace all").click();
    h.run();
    assert_eq!(texts(&h), ["vert, vert et vert"]);
    assert!(h.query_by_label("No match").is_some());

    key(&mut h, Key::Escape, Modifiers::NONE);
    key(&mut h, Key::Z, Modifiers::COMMAND);
    assert_eq!(
        texts(&h),
        ["vert, rouge et rouge"],
        "replace all is one undo step"
    );
}

#[test]
fn whole_words_and_exact_case_narrow_the_search() {
    let mut h = harness(&["Art, art et partie"]);
    key(&mut h, Key::F, Modifiers::COMMAND);
    type_str(&mut h, "art");
    assert!(h.query_by_label("1 / 3").is_some());
    h.get_by_label("Whole words").click();
    h.run();
    assert!(h.query_by_label("1 / 2").is_some());
    h.get_by_label("Match case and accents").click();
    h.run();
    assert_eq!(selected(&h), (0, 5, 8));
    assert!(h.query_by_label("1 / 1").is_some());
}
