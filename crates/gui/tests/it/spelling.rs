//! Spelling in the page, from the keyboard and with the mouse, with a small dictionary written here.

use std::path::Path;
use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, PointerButton};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use feuillet_core::props::Value;
use feuillet_core::{Pos, Selection};
use feuillet_gui::app::App;
use feuillet_gui::spelling::Places;
use feuillet_store::{Prefs, words};

type Res = Result<(), Box<dyn std::error::Error>>;
type H = Harness<'static, App>;

fn key(h: &mut H, key: Key, modifiers: Modifiers) {
    h.event(Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    });
    h.run_steps(3);
}

/// Steps until `done`: the dictionary is read and used on another thread.
fn wait(h: &mut H, what: &str, done: impl Fn(&H) -> bool) -> Res {
    let start = Instant::now();
    while !done(h) {
        if start.elapsed() > Duration::from_secs(20) {
            return Err(format!("waited too long: {what}").into());
        }
        std::thread::sleep(Duration::from_millis(2));
        h.step();
    }
    Ok(())
}

/// The misspelled words marked in block `i`.
fn marked(h: &H, i: usize) -> Vec<String> {
    let view = &h.state().view;
    let b = &view.editor.doc().blocks()[i];
    let chars: Vec<char> = b.text.chars().collect();
    let words = view.misspelled(b.id).iter();
    words
        .map(|&(from, to)| chars[from..to].iter().collect())
        .collect()
}

fn text(h: &H) -> String {
    h.state().view.editor.doc().plain_text()
}

fn open(dir: &Path, md: &str) -> std::io::Result<H> {
    std::fs::write(dir.join("a.md"), md)?;
    let rules = "SET UTF-8\nTRY esianrtolcdugmphbyfvkw\n";
    for (name, list) in [
        ("fr", "6\nle\nchat\nchats\ndort\nici\net\n"),
        ("en_US", "3\nthe\ncat\nsleeps\n"),
    ] {
        std::fs::write(dir.join(format!("{name}.aff")), rules)?;
        std::fs::write(dir.join(format!("{name}.dic")), list)?;
    }
    let prefs = dir.join("prefs.txt");
    let mut app = App::with_library(
        Some(dir.to_path_buf()),
        Some(dir.join("a.md")),
        Some((prefs.clone(), Prefs::load(&prefs))),
    );
    app.set_spelling(Places {
        dictionaries: vec![dir.to_path_buf()],
        words: Some(dir.join("dictionary.txt")),
    });
    let mut h = Harness::builder()
        .with_size([1000.0, 600.0])
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    h.run_steps(3);
    Ok(h)
}

const FR: &str = "---\nlang: fr\n---\n\n";

#[test]
fn the_next_mistake_is_corrected_from_the_keyboard_as_one_undo_step() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = open(
        dir.path(),
        &format!("{FR}Le chat dort.\n\nLe **chta** dort.\n"),
    )?;
    wait(&mut h, "the mark", |h| marked(h, 1) == ["chta"])?;
    assert!(marked(&h, 0).is_empty());

    key(&mut h, Key::F7, Modifiers::NONE);
    assert_eq!(h.state().view.editor.selected_text(), "chta");
    key(&mut h, Key::Period, Modifiers::COMMAND);
    wait(&mut h, "a correction", |h| {
        h.query_by_label("chat").is_some()
    })?;
    h.run_steps(3);
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(text(&h), "Le chat dort.\nLe chat dort.");
    assert!(
        h.query_by_label("Add to the dictionary").is_none(),
        "closed"
    );
    let bold = &h.state().view.editor.doc().blocks()[1].spans;
    assert_eq!((bold.len(), bold[0].start, bold[0].end), (1, 3, 7));

    // The text has the keyboard again.
    h.event(Event::Text("s".to_owned()));
    h.run_steps(3);
    assert_eq!(text(&h), "Le chat dort.\nLe chats dort.");
    key(&mut h, Key::Z, Modifiers::COMMAND);
    key(&mut h, Key::Z, Modifiers::COMMAND);
    assert_eq!(text(&h), "Le chat dort.\nLe chta dort.");
    Ok(())
}

#[test]
fn a_word_added_is_kept_and_can_be_taken_out() -> Res {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("dictionary.txt");
    let mut h = open(dir.path(), &format!("{FR}Le Zorglub dort.\n"))?;
    wait(&mut h, "the mark", |h| marked(h, 0) == ["Zorglub"])?;
    let id = h.state().view.editor.doc().first().id;
    let caret = Selection::caret(Pos::new(id, 5));
    h.state_mut().view.editor.set_selection(caret);
    // The same key on a French keyboard.
    key(&mut h, Key::Semicolon, Modifiers::COMMAND);
    wait(&mut h, "no correction", |h| {
        h.query_by_label("No correction found").is_some()
    })?;
    h.run_steps(3);
    // Enter on the note does nothing: the word isn't added by accident.
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert!(words::load(&file)?.is_empty());
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(words::load(&file)?, ["Zorglub"]);
    assert!(marked(&h, 0).is_empty());
    assert_eq!(text(&h), "Le Zorglub dort.");

    key(&mut h, Key::Comma, Modifiers::COMMAND);
    h.get_by_label("Spelling").click();
    h.run_steps(3);
    h.get_by_label("Remove Zorglub").click();
    h.run_steps(3);
    assert!(words::load(&file)?.is_empty());
    wait(&mut h, "the mark again", |h| marked(h, 0) == ["Zorglub"])
}

#[test]
fn a_right_click_on_a_mistake_opens_its_corrections() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = open(dir.path(), &format!("{FR}Le chta dort.\n"))?;
    wait(&mut h, "the mark", |h| marked(h, 0) == ["chta"])?;
    let id = h.state().view.editor.doc().first().id;
    let click = |h: &mut H, offset| -> Res {
        let at = h.state().view.screen_pos(Pos::new(id, offset));
        let pos = at.ok_or("not on screen")?;
        h.event(Event::PointerMoved(pos));
        for pressed in [true, false] {
            h.event(Event::PointerButton {
                pos,
                button: PointerButton::Secondary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        h.run_steps(3);
        Ok(())
    };
    click(&mut h, 10)?;
    assert!(
        h.query_by_label("Add to the dictionary").is_none(),
        "a right word"
    );
    click(&mut h, 5)?;
    wait(&mut h, "a correction", |h| {
        h.query_by_label("chat").is_some()
    })?;
    // Escape changes nothing and gives the text the keyboard back.
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert!(h.query_by_label("chat").is_none());
    assert_eq!(text(&h), "Le chta dort.");
    h.event(Event::Text("é".to_owned()));
    h.run_steps(3);
    assert_ne!(text(&h), "Le chta dort.");
    Ok(())
}

#[test]
fn the_language_is_the_documents_then_the_one_set_and_a_missing_one_is_said() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = open(dir.path(), "The chat sleeps.\n")?;
    key(&mut h, Key::Comma, Modifiers::COMMAND);
    h.get_by_label("Spelling").click();
    h.run_steps(3);
    h.get_by_label("en_US").click();
    h.run_steps(3);
    wait(&mut h, "English", |h| marked(h, 0) == ["chat"])?;
    let prefs = dir.path().join("prefs.txt");
    assert_eq!(Prefs::load(&prefs).language.as_deref(), Some("en_US"));

    let set = |h: &mut H, lang: &str| {
        let fm = format!("---\nlang: {lang}\n---\n\n");
        let ed = &mut h.state_mut().view.editor;
        ed.set_front_matter(Some(fm), 0.0);
        h.run_steps(3);
    };
    set(&mut h, "fr");
    wait(&mut h, "French", |h| marked(h, 0) == ["The", "sleeps"])?;
    set(&mut h, "de");
    wait(&mut h, "no German", |h| {
        h.query_by_label("No spelling dictionary for de").is_some()
    })?;
    assert!(marked(&h, 0).is_empty());

    set(&mut h, "fr");
    wait(&mut h, "French again", |h| !marked(h, 0).is_empty())?;
    h.get_by_label("Check spelling").click();
    h.run_steps(3);
    assert!(marked(&h, 0).is_empty());
    assert!(Prefs::load(&prefs).spelling_off);
    Ok(())
}

/// The text of the mistakes of grammar marked in block `i`.
fn remarked(h: &H, i: usize) -> Vec<String> {
    let view = &h.state().view;
    let b = &view.editor.doc().blocks()[i];
    let text = |a: usize, z: usize| b.text.chars().skip(a).take(z - a).collect();
    let remarks = view.remarks(b.id).iter();
    remarks.map(|r| text(r.start, r.end)).collect()
}

#[test]
fn grammar_in_english_is_corrected_from_the_keyboard_without_a_dictionary() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = open(dir.path(), "---\nlang: en\n---\n\nThe cat sleeps.\n")?;
    h.state_mut().set_spelling(Places::default());
    let end = Pos::new(h.state().view.editor.doc().first().id, 15);
    h.state_mut()
        .view
        .editor
        .set_selection(Selection::caret(end));
    h.state_mut()
        .view
        .editor
        .insert_text(" He go to the the sea, then home.", 0.0);
    wait(&mut h, "the marks", |h| remarked(h, 0) == ["go", "the the"])?;

    key(&mut h, Key::F7, Modifiers::NONE);
    wait(&mut h, "the mistake", |h| {
        h.state().view.editor.selected_text() == "go"
    })?;
    key(&mut h, Key::Period, Modifiers::COMMAND);
    assert!(h.query_by_label("goes").is_some(), "the correction");
    assert!(
        h.query_by_label("Add to the dictionary").is_none(),
        "it isn't about a word"
    );
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert!(text(&h).contains("He goes to the the sea"), "{}", text(&h));

    // Ignored, the other one is no mistake any more.
    wait(&mut h, "the other mark", |h| remarked(h, 0) == ["the the"])?;
    key(&mut h, Key::F7, Modifiers::NONE);
    wait(&mut h, "the other mistake", |h| {
        h.state().view.editor.selected_text() == "the the"
    })?;
    key(&mut h, Key::Period, Modifiers::COMMAND);
    h.get_by_label("Ignore until Feuillet closes").click();
    h.run_steps(3);
    wait(&mut h, "no mark", |h| remarked(h, 0).is_empty())?;
    assert!(text(&h).contains("to the the sea"));
    Ok(())
}

#[test]
fn grammar_is_checked_only_in_english_and_can_be_turned_off() -> Res {
    let dir = tempfile::tempdir()?;
    let prefs = dir.path().join("prefs.txt");
    std::fs::write(&prefs, "grammar=off\n")?;
    let mut h = open(dir.path(), "---\nlang: en\n---\n\nthe the catt\n")?;
    wait(&mut h, "the spelling", |h| marked(h, 0) == ["catt"])?;
    key(&mut h, Key::F7, Modifiers::NONE);
    assert_eq!(h.state().view.editor.selected_text(), "catt");
    assert!(remarked(&h, 0).is_empty());

    std::fs::write(&prefs, "")?;
    let mut h = open(dir.path(), &format!("{FR}le chat the the chta\n"))?;
    wait(&mut h, "the spelling", |h| {
        marked(h, 0).contains(&"chta".to_owned())
    })?;
    assert!(remarked(&h, 0).is_empty());
    Ok(())
}

#[test]
fn the_status_bar_names_the_language_of_the_document() -> Res {
    let dir = tempfile::tempdir()?;
    // The language of the settings, which the document's own replaces.
    std::fs::write(dir.path().join("prefs.txt"), "language=en_GB\n")?;
    let mut h = open(dir.path(), "the cat\n")?;
    assert!(h.query_by_label("English (en_GB)").is_some());
    let editor = &mut h.state_mut().view.editor;
    let lang = Value::Text("fr".to_owned());
    editor.add_property("lang", &lang, 0.0)?;
    h.run_steps(3);
    assert!(h.query_by_label("English (en_GB)").is_none());
    assert!(h.query_by_label("Français").is_some());
    Ok(())
}
