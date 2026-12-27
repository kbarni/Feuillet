//! M1 files: autosave, opening without rewriting, changes made by other programs, the library sidebar.
//! Each harness step advances egui's clock by 0.25 s.

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use feuillet_gui::app::App;

type Res = Result<(), Box<dyn std::error::Error>>;

fn open(lib: &Path, file: Option<&str>) -> Harness<'static, App> {
    let app = App::with_library(Some(lib.to_path_buf()), file.map(|f| lib.join(f)), None);
    let mut h = Harness::builder()
        .with_size([1000.0, 600.0])
        // The library is read in the background, which may ask for more frames.
        .with_max_steps(40)
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    h.run();
    h
}

fn type_str(h: &mut Harness<'_, App>, s: &str) {
    for c in s.chars() {
        h.event(Event::Text(c.to_string()));
    }
    // One frame: the library is read in the background and may ask for more, which would move the clock
    // past the pause before a save.
    h.step();
}

/// Writes `text` as another program would, with a different modification time.
fn external_write(path: &Path, text: &str) -> Res {
    fs::write(path, text)?;
    let f = fs::File::options().write(true).open(path)?;
    f.set_modified(SystemTime::now() + Duration::from_secs(5))?;
    Ok(())
}

fn first_text(h: &Harness<'_, App>) -> String {
    h.state().view.editor.doc().first().text.clone()
}

#[test]
fn edits_are_saved_as_markdown_after_a_short_pause() -> Res {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("note.md");
    fs::write(&path, "# Titre\n")?;
    let mut h = open(dir.path(), Some("note.md"));
    type_str(&mut h, "Mon ");
    assert_eq!(
        fs::read_to_string(&path)?,
        "# Titre\n",
        "not saved while typing"
    );
    h.run_steps(4);
    assert_eq!(fs::read_to_string(&path)?, "# Mon Titre\n");
    Ok(())
}

#[test]
fn opening_a_file_never_rewrites_it() -> Res {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("note.md");
    let original = "Titre\n=====\n\n* un\n* deux\n";
    fs::write(&path, original)?;
    let mut h = open(dir.path(), Some("note.md"));
    h.run_steps(12);
    assert_eq!(fs::read_to_string(&path)?, original);
    Ok(())
}

#[test]
fn a_change_on_disk_is_loaded_when_there_are_no_local_edits() -> Res {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("note.md");
    fs::write(&path, "avant\n")?;
    let mut h = open(dir.path(), Some("note.md"));
    external_write(&path, "après la synchronisation\n")?;
    h.run_steps(6);
    assert_eq!(first_text(&h), "après la synchronisation");
    Ok(())
}

#[test]
fn a_change_on_disk_during_editing_is_never_overwritten_without_asking() -> Res {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("note.md");
    fs::write(&path, "début\n")?;
    let mut h = open(dir.path(), Some("note.md"));
    type_str(&mut h, "mon ");
    external_write(&path, "version d'un autre programme\n")?;
    h.run_steps(8);
    assert_eq!(fs::read_to_string(&path)?, "version d'un autre programme\n");
    assert_eq!(
        first_text(&h),
        "mon début",
        "the local edits are kept on screen"
    );

    h.get_by_label("Keep my version").click();
    h.run();
    assert_eq!(fs::read_to_string(&path)?, "mon début\n");
    // Typing goes back to the document afterwards.
    type_str(&mut h, "x");
    h.run_steps(4);
    assert!(fs::read_to_string(&path)?.contains('x'));
    Ok(())
}

#[test]
fn the_version_on_disk_can_replace_local_edits() -> Res {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("note.md");
    fs::write(&path, "début\n")?;
    let mut h = open(dir.path(), Some("note.md"));
    type_str(&mut h, "mon ");
    external_write(&path, "la leur\n")?;
    h.run_steps(8);
    h.get_by_label("Use the version on disk").click();
    h.run_steps(4);
    assert_eq!(first_text(&h), "la leur");
    assert_eq!(fs::read_to_string(&path)?, "la leur\n");
    Ok(())
}

#[test]
fn undo_reverts_a_change_loaded_from_disk_and_then_earlier_edits() -> Res {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("note.md");
    fs::write(&path, "début\n")?;
    let mut h = open(dir.path(), Some("note.md"));
    type_str(&mut h, "mon ");
    h.run_steps(4);
    assert_eq!(fs::read_to_string(&path)?, "mon début\n");
    external_write(&path, "réécrit ailleurs\n")?;
    h.run_steps(6);
    assert_eq!(first_text(&h), "réécrit ailleurs");

    let undo = |h: &mut Harness<'_, App>| {
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_steps(6);
    };
    undo(&mut h);
    assert_eq!(first_text(&h), "mon début");
    assert_eq!(
        fs::read_to_string(&path)?,
        "mon début\n",
        "the undo is saved"
    );
    undo(&mut h);
    assert_eq!(first_text(&h), "début");
    Ok(())
}

#[test]
fn undo_brings_back_local_edits_given_up_for_the_version_on_disk() -> Res {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("note.md");
    fs::write(&path, "début\n")?;
    let mut h = open(dir.path(), Some("note.md"));
    type_str(&mut h, "mon ");
    external_write(&path, "la leur\n")?;
    h.run_steps(8);
    h.get_by_label("Use the version on disk").click();
    h.run_steps(4);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(4);
    assert_eq!(first_text(&h), "mon début");
    Ok(())
}

#[test]
fn the_sidebar_opens_documents_and_creates_new_ones() -> Res {
    let dir = tempfile::tempdir()?;
    fs::write(dir.path().join("premier.md"), "un\n")?;
    fs::create_dir(dir.path().join("Projets"))?;
    fs::write(dir.path().join("Projets").join("vigne.md"), "la vigne\n")?;
    let mut h = open(dir.path(), None);
    assert!(h.query_by_label("Projets").is_some());

    h.get_by_label("vigne").click();
    h.run();
    assert_eq!(first_text(&h), "la vigne");

    // Ctrl+N makes a new document in the library and opens it.
    h.event(Event::Key {
        key: Key::N,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    });
    h.run();
    let created = dir.path().join("Untitled.md");
    assert_eq!(h.state().path(), Some(created.as_path()));
    type_str(&mut h, "Bonjour");
    h.run_steps(4);
    assert_eq!(fs::read_to_string(&created)?, "Bonjour\n");
    Ok(())
}

#[test]
fn a_big_library_draws_the_rows_in_view_and_the_keys_reach_the_others() -> Res {
    let dir = tempfile::tempdir()?;
    for i in 0..1000 {
        fs::write(dir.path().join(format!("n{i:04}.md")), "x\n")?;
    }
    let mut h = open(dir.path(), Some("n0500.md"));
    h.key_press_modifiers(
        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        egui::Key::E,
    );
    h.run();
    // The open document's row is brought into view and has the focus.
    let focused = |h: &Harness<'_, App>, name: &str| {
        h.query_by_label(name)
            .is_some_and(|n| n.accesskit_node().is_focused())
    };
    assert!(focused(&h, "n0500"));
    assert!(
        h.query_by_label("n0100").is_none(),
        "rows out of view are not drawn"
    );
    for _ in 0..60 {
        h.key_press(egui::Key::ArrowDown);
        // Scrolling is animated.
        h.run_steps(8);
    }
    assert!(focused(&h, "n0560"));
    h.key_press(egui::Key::Enter);
    h.run();
    let opened = h.state().document_path();
    assert_eq!(opened, Some(dir.path().join("n0560.md")));
    Ok(())
}

#[test]
fn changes_elsewhere_are_merged_while_typing() -> Res {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("note.md");
    fs::write(&path, "un\n\ndeux\n")?;
    let mut h = open(dir.path(), Some("note.md"));
    type_str(&mut h, "mon ");
    external_write(&path, "un\n\ndeux là\n")?;
    h.run_steps(8);
    assert!(h.query_by_label("Keep my version").is_none());
    assert!(
        h.query_by_label("Merged with the changes of another program")
            .is_some()
    );
    // The keyboard never left the text.
    type_str(&mut h, "cher ");
    h.run_steps(8);
    assert_eq!(fs::read_to_string(&path)?, "mon cher un\n\ndeux là\n");
    Ok(())
}

#[test]
fn a_conflict_shows_its_differences_first() -> Res {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("note.md");
    fs::write(&path, "début\n")?;
    let mut h = open(dir.path(), Some("note.md"));
    type_str(&mut h, "mon ");
    external_write(&path, "début ailleurs\n")?;
    h.run_steps(8);
    // Its first button has the focus: Enter, perhaps meant for the text, changes no version.
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert!(h.query_by_label("− only on disk").is_some());
    assert!(h.query_by_label_contains("ailleurs]").is_some());
    assert_eq!(fs::read_to_string(&path)?, "début ailleurs\n");
    h.get_by_label("Keep my version").click();
    h.run_steps(4);
    assert_eq!(fs::read_to_string(&path)?, "mon début\n");
    assert!(h.query_by_label("− only on disk").is_none());
    Ok(())
}

/// A document with edits that conflict with what another program wrote.
fn in_conflict(dir: &Path) -> Result<Harness<'static, App>, Box<dyn std::error::Error>> {
    let path = dir.join("a.md");
    fs::write(&path, "début\n")?;
    fs::write(dir.join("b.md"), "autre\n")?;
    let mut h = open(dir, Some("b.md"));
    h.state_mut().open(&path);
    h.run_steps(2);
    type_str(&mut h, "mon ");
    external_write(&path, "la leur\n")?;
    h.run_steps(8);
    Ok(h)
}

#[test]
fn a_document_that_cannot_be_saved_is_not_left() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = in_conflict(dir.path())?;
    let stays = |h: &Harness<'_, App>, after: &str| {
        assert_eq!(first_text(h), "mon début", "after {after}");
    };
    assert!(!h.state_mut().open(&dir.path().join("b.md")));
    stays(&h, "opening another document");
    h.key_press_modifiers(Modifiers::COMMAND, Key::N);
    h.run_steps(2);
    stays(&h, "asking for a new document");
    assert_eq!(fs::read_dir(dir.path())?.count(), 2, "no file is created");
    h.key_press_modifiers(Modifiers::ALT, Key::ArrowLeft);
    h.run_steps(2);
    stays(&h, "going back");

    // Once decided, everything works again, and "Go back" still knows where it was going.
    h.get_by_label("Keep my version").click();
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::ALT, Key::ArrowLeft);
    h.run_steps(2);
    assert_eq!(first_text(&h), "autre");
    assert_eq!(fs::read_to_string(dir.path().join("a.md"))?, "mon début\n");
    Ok(())
}

#[test]
fn a_deleted_file_with_unsaved_edits_is_not_left() -> Res {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("a.md");
    fs::write(&path, "début\n")?;
    fs::write(dir.path().join("b.md"), "autre\n")?;
    let mut h = open(dir.path(), Some("a.md"));
    type_str(&mut h, "mon ");
    fs::remove_file(&path)?;
    h.run_steps(8);
    assert!(!h.state_mut().open(&dir.path().join("b.md")));
    assert_eq!(first_text(&h), "mon début");
    Ok(())
}

/// Asks to close the window; returns what the app answered.
fn close_window(h: &mut Harness<'_, App>) -> Vec<egui::ViewportCommand> {
    let root = h.input_mut().viewports.entry(egui::ViewportId::ROOT);
    root.or_default().events.push(egui::ViewportEvent::Close);
    h.step();
    let answer = commands(h);
    if let Some(root) = h.input_mut().viewports.get_mut(&egui::ViewportId::ROOT) {
        root.events.clear();
    }
    answer
}

fn commands(h: &Harness<'_, App>) -> Vec<egui::ViewportCommand> {
    h.output()
        .viewport_output
        .values()
        .flat_map(|v| v.commands.clone())
        .collect()
}

#[test]
fn closing_the_window_asks_first_when_edits_cannot_be_saved() -> Res {
    use egui::ViewportCommand::{CancelClose, Close};
    let dir = tempfile::tempdir()?;
    let mut h = in_conflict(dir.path())?;
    assert!(close_window(&mut h).contains(&CancelClose));
    h.step();
    h.get_by_label("Stay").click();
    h.run_steps(2);
    assert!(h.query_by_label("Quit without saving").is_none());
    assert_eq!(first_text(&h), "mon début");

    close_window(&mut h);
    h.step();
    h.get_by_label("Quit without saving").click();
    let mut closes = false;
    for _ in 0..3 {
        h.step();
        closes |= commands(&h).contains(&Close);
    }
    assert!(closes);
    assert!(!close_window(&mut h).contains(&CancelClose));
    Ok(())
}

#[test]
fn closing_the_window_saves_without_asking_when_it_can() -> Res {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("a.md");
    fs::write(&path, "début\n")?;
    let mut h = open(dir.path(), Some("a.md"));
    type_str(&mut h, "mon ");
    assert!(!close_window(&mut h).contains(&egui::ViewportCommand::CancelClose));
    assert_eq!(fs::read_to_string(&path)?, "mon début\n");
    Ok(())
}
