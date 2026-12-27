//! The mind map: writing in it, its keys, the mouse, and the way back to the page.

use egui::{Event, ImeEvent, Key, Modifiers, PointerButton, Pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use feuillet_core::BlockKind;
use feuillet_gui::app::App;

type Res = Result<(), Box<dyn std::error::Error>>;

const ALT_SHIFT: Modifiers = Modifiers {
    alt: true,
    shift: true,
    ..Modifiers::NONE
};

/// The app on a file with this text, its map open.
fn open(dir: &std::path::Path, text: &str) -> std::io::Result<Harness<'static, App>> {
    let file = dir.join("a.md");
    std::fs::write(&file, text)?;
    let app = App::with_library(Some(dir.to_path_buf()), Some(file), None);
    let mut h = Harness::builder()
        .with_size([1200.0, 700.0])
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    h.run_steps(3);
    key(&mut h, Key::M, Modifiers::COMMAND);
    Ok(h)
}

fn event(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn key(h: &mut Harness<'_, App>, k: Key, modifiers: Modifiers) {
    h.event(event(k, modifiers));
    h.run_steps(3);
}

fn write(h: &mut Harness<'_, App>, text: &str) {
    for c in text.chars() {
        h.event(Event::Text(c.to_string()));
        h.run_steps(1);
    }
    h.run_steps(2);
}

fn markdown(h: &Harness<'_, App>) -> String {
    feuillet_md::write(h.state().view.editor.doc())
}

/// The text of the block with the caret.
fn caret(h: &Harness<'_, App>) -> String {
    let ed = &h.state().view.editor;
    let block = ed.doc().get(ed.selection().head.block);
    block.map(|b| b.text.clone()).unwrap_or_default()
}

#[test]
fn a_map_written_with_the_keyboard_is_the_outline_of_the_text() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = open(dir.path(), "")?;
    write(&mut h, "Jardin");
    key(&mut h, Key::Tab, Modifiers::NONE);
    write(&mut h, "Été");
    key(&mut h, Key::Enter, Modifiers::NONE);
    write(&mut h, "Hiver");
    key(&mut h, Key::Tab, Modifiers::NONE);
    key(&mut h, Key::Num9, Modifiers::COMMAND | Modifiers::SHIFT);
    write(&mut h, "bois");
    key(&mut h, Key::Enter, Modifiers::NONE);
    write(&mut h, "outils");
    // An empty idea goes under the one above it.
    key(&mut h, Key::Enter, Modifiers::NONE);
    key(&mut h, Key::Tab, Modifiers::NONE);
    write(&mut h, "scie");
    key(&mut h, Key::Enter, Modifiers::COMMAND);
    let want = "# Jardin\n\n## Été\n\n## Hiver\n\n- [ ] bois\n- [ ] outils\n  - [x] scie\n";
    assert_eq!(markdown(&h), want);
    // It is saved as the page is, and the page is at the same place.
    key(&mut h, Key::Escape, Modifiers::NONE);
    write(&mut h, " neuve");
    h.run_steps(60);
    let saved = std::fs::read_to_string(dir.path().join("a.md"))?;
    assert_eq!(saved, want.replace("scie", "scie neuve"));
    Ok(())
}

#[test]
fn opening_the_map_and_going_through_it_changes_nothing() -> Res {
    let dir = tempfile::tempdir()?;
    let text =
        "# T\n\nintro\n\n## A\n\n- x\n  - y\n\n| a |\n| - |\n| b |\n\n## B\n\n> [!note] N\n> in\n";
    let mut h = open(dir.path(), text)?;
    for (k, now) in [
        (Key::ArrowRight, "A"),
        (Key::ArrowDown, "B"),
        (Key::ArrowUp, "A"),
        (Key::ArrowRight, "x"),
        (Key::ArrowRight, "y"),
        (Key::Home, "y"),
        (Key::ArrowLeft, "x"),
        (Key::ArrowLeft, "A"),
        (Key::ArrowLeft, "T"),
    ] {
        key(&mut h, k, Modifiers::NONE);
        assert_eq!(caret(&h), now, "{k:?}");
    }
    assert!(!h.state().view.editor.can_undo());
    h.run_steps(60);
    assert_eq!(std::fs::read_to_string(dir.path().join("a.md"))?, text);
    Ok(())
}

#[test]
fn ideas_move_and_come_back_with_undo() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = open(dir.path(), "# T\n\n## A\n\n## B\n\n## C\n")?;
    let before = markdown(&h);
    key(&mut h, Key::ArrowRight, Modifiers::NONE);
    key(&mut h, Key::ArrowDown, Modifiers::ALT);
    assert_eq!(markdown(&h), "# T\n\n## B\n\n## A\n\n## C\n");
    key(&mut h, Key::ArrowRight, ALT_SHIFT);
    assert_eq!(markdown(&h), "# T\n\n## B\n\n### A\n\n## C\n");
    key(&mut h, Key::ArrowLeft, ALT_SHIFT);
    assert_eq!(markdown(&h), "# T\n\n## B\n\n## A\n\n## C\n");
    key(&mut h, Key::K, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(markdown(&h), "# T\n\n## B\n\n## C\n");
    for _ in 0..4 {
        key(&mut h, Key::Z, Modifiers::COMMAND);
    }
    assert_eq!(markdown(&h), before);
    // The keyboard is still in the map.
    write(&mut h, "é");
    assert!(markdown(&h).contains('é'));
    Ok(())
}

#[test]
fn accents_marks_and_keys_of_one_frame_go_to_the_right_idea() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = open(dir.path(), "# T\n\n- un **gras** et [[Note]]\n")?;
    key(&mut h, Key::ArrowRight, Modifiers::NONE);
    // A dead key, then its letter: nothing reaches the document before the end.
    h.event(Event::Ime(ImeEvent::Preedit {
        text: "^".into(),
        active_range_chars: None,
    }));
    h.run_steps(2);
    assert!(!markdown(&h).contains('^'));
    h.event(Event::Ime(ImeEvent::Commit("ê".into())));
    h.run_steps(3);
    assert!(markdown(&h).contains("[[Note]]ê"), "{}", markdown(&h));
    key(&mut h, Key::Backspace, Modifiers::NONE);
    write(&mut h, " **fin**");
    assert_eq!(markdown(&h), "# T\n\n- un **gras** et [[Note]] **fin**\n");
    // A slow frame can have the end of a word and Enter in it.
    h.event(Event::Text("s".into()));
    h.event(event(Key::Enter, Modifiers::NONE));
    h.event(Event::Text("a".into()));
    h.run_steps(4);
    assert_eq!(caret(&h), "a");
    assert!(
        markdown(&h).ends_with("**fin**s\n- a\n"),
        "{}",
        markdown(&h)
    );
    // Pasted lines stay one idea.
    h.event(Event::Paste("b\nc".into()));
    h.run_steps(3);
    assert_eq!(caret(&h), "ab c");
    Ok(())
}

fn press(h: &Harness<'_, App>, pos: Pos2, pressed: bool) {
    h.event(Event::PointerMoved(pos));
    h.event(Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
}

#[test]
fn the_mouse_chooses_ticks_and_moves_ideas() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = open(dir.path(), "# T\n\n## A\n\n- [ ] x\n\n## B\n")?;
    let at = |h: &Harness<'_, App>, name| {
        h.get_by_role_and_label(egui::accesskit::Role::TreeItem, name)
            .rect()
            .center()
    };
    let b = at(&h, "B");
    press(&h, b, true);
    press(&h, b, false);
    h.run_steps(4);
    assert_eq!(caret(&h), "B");
    let check = h
        .get_by_role_and_label(egui::accesskit::Role::CheckBox, "x")
        .rect()
        .center();
    press(&h, check, true);
    press(&h, check, false);
    h.run_steps(4);
    assert!(markdown(&h).contains("- [x] x"), "{}", markdown(&h));

    let (x, t) = (at(&h, "A"), at(&h, "T"));
    // Dropped on the background, nothing moves.
    for (to, moved) in [(egui::pos2(t.x, t.y + 250.0), false), (at(&h, "x"), false)] {
        press(&h, x, true);
        h.run_steps(1);
        h.event(Event::PointerMoved(x + (to - x) / 2.0));
        h.run_steps(1);
        press(&h, to, false);
        h.run_steps(3);
        assert_eq!(markdown(&h).starts_with("# T\n\n## A"), !moved);
    }
    let from = at(&h, "x");
    press(&h, from, true);
    h.run_steps(1);
    h.event(Event::PointerMoved(from + (t - from) / 2.0));
    h.run_steps(1);
    press(&h, t, false);
    h.run_steps(3);
    assert_eq!(markdown(&h), "# T\n\n- [x] x\n\n## A\n\n## B\n");
    Ok(())
}

#[test]
fn the_palette_has_the_maps_commands_and_the_pages_go_to_the_page() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = open(dir.path(), "# T\n\n## A\n\ntexte\n")?;
    key(&mut h, Key::ArrowRight, Modifiers::NONE);
    let run = |h: &mut Harness<'_, App>, name: &str| {
        key(h, Key::P, Modifiers::COMMAND);
        write(h, name);
        key(h, Key::Enter, Modifiers::NONE);
    };
    run(&mut h, "add an idea beside");
    write(&mut h, "B");
    assert!(
        markdown(&h).ends_with("texte\n\n## B\n"),
        "{}",
        markdown(&h)
    );
    // What can't be done says why, and leaves the keyboard to the map.
    key(&mut h, Key::ArrowUp, Modifiers::NONE);
    let before = markdown(&h);
    key(&mut h, Key::Num8, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(markdown(&h), before);
    assert!(h.query_by_label_contains("text of its own").is_some());
    key(&mut h, Key::Enter, Modifiers::NONE);
    write(&mut h, "1");
    assert_eq!(caret(&h), "A1");
    // Shift+Tab reaches the buttons: the keyboard isn't kept in the map.
    key(&mut h, Key::Tab, Modifiers::SHIFT);
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert!(h.query_by_label("Show the whole map").is_none());
    // On the page, these keys have their own meaning.
    key(&mut h, Key::Enter, Modifiers::NONE);
    let blocks = h.state().view.editor.doc().blocks();
    assert!(
        blocks
            .iter()
            .any(|b| b.kind == BlockKind::Paragraph && b.text.is_empty())
    );
    // A command only the map has opens it.
    run(&mut h, "add an idea under");
    assert!(h.query_by_label("Show the whole map").is_some());
    // Finding is the page's.
    key(&mut h, Key::F, Modifiers::COMMAND);
    assert!(h.query_by_label("Show the whole map").is_none());
    Ok(())
}

#[test]
fn the_chosen_idea_stays_in_view_in_a_large_map() -> Res {
    let dir = tempfile::tempdir()?;
    let text: String = (0..80).map(|i| format!("# Idée {i}\n\n")).collect();
    let mut h = open(dir.path(), &text)?;
    for _ in 0..60 {
        key(&mut h, Key::ArrowDown, Modifiers::NONE);
    }
    assert_eq!(caret(&h), "Idée 60");
    let r = h
        .get_by_role_and_label(egui::accesskit::Role::MultilineTextInput, "Idea")
        .rect();
    assert!(
        egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 700.0)).contains_rect(r),
        "{r}"
    );
    Ok(())
}

#[test]
fn the_status_bar_counts_the_words_written_in_the_map() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = open(dir.path(), "# Jardin\n\nDu texte ici.\n")?;
    assert!(h.query_by_label("4 words").is_some());
    write(&mut h, " en été");
    assert!(h.query_by_label("6 words").is_some());
    key(&mut h, Key::Z, Modifiers::COMMAND);
    assert!(h.query_by_label("4 words").is_some());
    // The page counts the same.
    key(&mut h, Key::Y, Modifiers::COMMAND);
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert!(h.query_by_label("6 words").is_some());
    Ok(())
}
