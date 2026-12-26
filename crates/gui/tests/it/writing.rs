//! What helps while writing: focus and typewriter modes, the Markdown source, word goals.

use egui::{Color32, Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use feuillet_core::{Pos, Selection};
use feuillet_gui::app::App;
use feuillet_store::Prefs;

type Res = Result<(), Box<dyn std::error::Error>>;

fn open(dir: &std::path::Path, text: &str) -> std::io::Result<Harness<'static, App>> {
    std::fs::write(dir.join("a.md"), text)?;
    let prefs = dir.join("prefs.txt");
    let app = App::with_library(
        Some(dir.to_path_buf()),
        Some(dir.join("a.md")),
        Some((prefs.clone(), Prefs::load(&prefs))),
    );
    let mut h = Harness::builder()
        .with_size([1000.0, 600.0])
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    h.run_steps(3);
    Ok(h)
}

fn key(h: &mut Harness<'_, App>, key: Key, modifiers: Modifiers) {
    h.event(Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    });
    h.run_steps(3);
}

fn type_text(h: &mut Harness<'_, App>, text: &str) {
    h.event(Event::Text(text.to_owned()));
    h.run_steps(3);
}

/// Puts the caret at the start of a block, as a click there would.
fn go(h: &mut Harness<'_, App>, block: usize) {
    let ed = &mut h.state_mut().view.editor;
    let id = ed.doc().blocks()[block].id;
    ed.set_selection(Selection::caret(Pos::new(id, 0)));
    h.run_steps(3);
}

/// The colour that replaces all of a text's own, when there is one.
fn overridden(h: &Harness<'_, App>, what: &str) -> Option<Color32> {
    h.output().shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == what => t.override_text_color,
        _ => None,
    })
}

#[test]
fn focus_mode_quietens_the_blocks_not_being_written_and_is_kept() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = open(dir.path(), "un\n\ndeux\n\ntrois\n")?;
    assert_eq!(overridden(&h, "deux"), None);
    key(&mut h, Key::F8, Modifiers::NONE);
    let quiet = |h: &Harness<'_, App>| ["un", "deux", "trois"].map(|t| overridden(h, t).is_some());
    assert_eq!(quiet(&h), [false, true, true]);
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    assert_eq!(quiet(&h), [true, false, true]);
    // Every selected block is being worked on.
    key(&mut h, Key::ArrowDown, Modifiers::SHIFT);
    assert_eq!(quiet(&h), [true, false, false]);

    assert!(Prefs::load(&dir.path().join("prefs.txt")).focus_mode);
    key(&mut h, Key::F8, Modifiers::NONE);
    assert_eq!(quiet(&h), [false; 3]);
    assert!(!Prefs::load(&dir.path().join("prefs.txt")).focus_mode);
    Ok(())
}

#[test]
fn typewriter_mode_keeps_the_line_in_place_while_writing() -> Res {
    let dir = tempfile::tempdir()?;
    let text: String = (0..60).map(|i| format!("Ligne {i}\n\n")).collect();
    let mut h = open(dir.path(), &text)?;
    let caret_y = |h: &Harness<'_, App>| {
        let view = &h.state().view;
        let at = view.screen_pos(view.editor.selection().head);
        at.map_or(0.0, |p| p.y)
    };
    go(&mut h, 59);
    key(&mut h, Key::F8, Modifiers::SHIFT);
    key(&mut h, Key::End, Modifiers::NONE);
    h.run_steps(60);
    let before = caret_y(&h);
    assert!((200.0..400.0).contains(&before), "in the middle: {before}");
    // New lines at the very end of the document too.
    for _ in 0..3 {
        key(&mut h, Key::Enter, Modifiers::NONE);
        type_text(&mut h, "é");
    }
    h.run_steps(60);
    assert!((caret_y(&h) - before).abs() < 2.0, "{}", caret_y(&h));
    // Moving the caret without the keyboard leaves the page where it is.
    let top = |h: &Harness<'_, App>| {
        let view = &h.state().view;
        view.screen_pos(Pos::new(view.editor.doc().blocks()[59].id, 0))
    };
    let page = top(&h);
    go(&mut h, 55);
    h.run_steps(60);
    assert_eq!(top(&h), page);
    Ok(())
}

const MARKDOWN: &str = "---\nlang: fr\n---\n\n# Titre\n\nUn **mot** [lien](x)\n\n*  Autre\n";

#[test]
fn the_source_is_the_files_own_text_and_cannot_be_changed() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = open(dir.path(), MARKDOWN)?;
    // The keys a French keyboard sends, too.
    for (k, m) in [
        (Key::Slash, Modifiers::COMMAND),
        (Key::Slash, Modifiers::COMMAND | Modifiers::SHIFT),
        (Key::Colon, Modifiers::COMMAND),
    ] {
        key(&mut h, k, m);
        let shown = h.get_by_label("Markdown source").value();
        assert_eq!(shown.as_deref(), Some(MARKDOWN), "{k:?}");
        // The way back is shown with its key as it is on the keyboard.
        assert!(h.query_by_label_contains("+/)").is_some());
        type_text(&mut h, "x");
        key(&mut h, Key::Backspace, Modifiers::NONE);
        key(&mut h, k, m);
        assert!(h.query_by_label("Markdown source").is_none());
    }
    h.run_steps(60);
    assert_eq!(std::fs::read_to_string(dir.path().join("a.md"))?, MARKDOWN);

    // Escape goes back to the text, and an edit shows in the source.
    go(&mut h, 1);
    key(&mut h, Key::Slash, Modifiers::COMMAND);
    key(&mut h, Key::Escape, Modifiers::NONE);
    type_text(&mut h, "Voici ");
    key(&mut h, Key::Slash, Modifiers::COMMAND);
    let shown = h
        .get_by_label("Markdown source")
        .value()
        .unwrap_or_default();
    assert!(shown.contains("Voici Un **mot** [lien](x)"), "{shown}");
    Ok(())
}

#[test]
fn a_word_goal_is_a_property_of_the_document() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = open(dir.path(), "un deux trois\n")?;
    let ask = |h: &mut Harness<'_, App>, text: &str| {
        key(h, Key::P, Modifiers::COMMAND);
        type_text(h, "word goal");
        key(h, Key::Enter, Modifiers::NONE);
        type_text(h, text);
        key(h, Key::Enter, Modifiers::NONE);
    };
    ask(&mut h, "beaucoup");
    assert!(h.query_by_label_contains("is a number").is_some());
    key(&mut h, Key::A, Modifiers::COMMAND);
    type_text(&mut h, "12");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(h.state().view.editor.word_goal(), Some(12));
    assert!(h.query_by_label("25 % of 12").is_some());

    // The keyboard is back in the text, and the goal is in the file.
    type_text(&mut h, "zéro ");
    h.run_steps(60);
    let saved = std::fs::read_to_string(dir.path().join("a.md"))?;
    assert_eq!(saved, "---\nword-goal: 12\n---\n\nzéro un deux trois\n");

    // Empty takes it away.
    key(&mut h, Key::P, Modifiers::COMMAND);
    type_text(&mut h, "word goal");
    key(&mut h, Key::Enter, Modifiers::NONE);
    key(&mut h, Key::Backspace, Modifiers::NONE);
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(h.state().view.editor.word_goal(), None);
    Ok(())
}

#[test]
fn after_changing_a_mode_the_keyboard_is_back_in_the_text() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = open(dir.path(), "un\n")?;
    let text = |h: &Harness<'_, App>| h.state().view.editor.doc().blocks()[0].text.to_string();
    // From the palette.
    for name in ["focus mode", "typewriter mode"] {
        key(&mut h, Key::P, Modifiers::COMMAND);
        type_text(&mut h, name);
        key(&mut h, Key::Enter, Modifiers::NONE);
        type_text(&mut h, "é");
    }
    let prefs = Prefs::load(&dir.path().join("prefs.txt"));
    assert!(prefs.focus_mode && prefs.typewriter);
    assert_eq!(text(&h), "ééun");

    // From the settings, closed with Escape or with the window's button.
    for escape in [true, false] {
        key(&mut h, Key::Comma, Modifiers::COMMAND);
        h.get_by_label("Page").click();
        h.run_steps(3);
        h.get_by_label("Focus mode: only the current block stands out")
            .click();
        h.run_steps(3);
        if escape {
            key(&mut h, Key::Escape, Modifiers::NONE);
        } else {
            h.get_by_label("Close window").click();
            h.run_steps(3);
        }
        type_text(&mut h, "à");
    }
    assert_eq!(text(&h), "ééààun");

    // The shortcut leaves the keyboard to a window open over the page.
    key(&mut h, Key::P, Modifiers::COMMAND);
    key(&mut h, Key::F8, Modifiers::NONE);
    type_text(&mut h, "x");
    assert_eq!(text(&h), "ééààun");
    Ok(())
}

#[test]
fn a_daily_goal_counts_what_is_written_in_every_document() -> Res {
    let dir = tempfile::tempdir()?;
    std::fs::write(dir.path().join("b.md"), "quatre cinq\n")?;
    let mut h = open(dir.path(), "un deux trois\n")?;
    let daily = |h: &mut Harness<'_, App>, text: &str| {
        key(h, Key::P, Modifiers::COMMAND);
        type_text(h, "daily goal");
        key(h, Key::Enter, Modifiers::NONE);
        type_text(h, text);
        key(h, Key::Enter, Modifiers::NONE);
    };
    daily(&mut h, "10");
    let kept = || Prefs::load(&dir.path().join("prefs.txt")).daily_goal;
    assert_eq!(kept(), Some(10));
    assert!(h.query_by_label("Today: 0 of 10").is_some());
    type_text(&mut h, "zéro zéro ");
    h.run_steps(60);
    assert!(h.query_by_label("Today: 2 of 10").is_some());

    // Typed just before leaving for another document, whose own words don't count.
    type_text(&mut h, "encore ");
    let other = dir.path().join("b.md");
    assert!(h.state_mut().open(&other));
    h.run_steps(60);
    assert!(h.query_by_label("Today: 3 of 10").is_some());

    // The goal isn't in the documents, and empty takes it away.
    let saved = std::fs::read_to_string(dir.path().join("a.md"))?;
    assert_eq!(saved, "zéro zéro encore un deux trois\n");
    daily(&mut h, "beaucoup");
    assert!(h.query_by_label_contains("is a number").is_some());
    key(&mut h, Key::A, Modifiers::COMMAND);
    key(&mut h, Key::Backspace, Modifiers::NONE);
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(kept(), None);
    assert!(h.query_by_label_contains("Today:").is_none());
    Ok(())
}
