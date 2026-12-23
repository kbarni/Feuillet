//! Version history and the one-step reload. Histories are kept in temporary folders only.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use feuillet_core::{BlockId, Pos, Selection};
use feuillet_gui::app::App;
use feuillet_store::History;
use feuillet_store::session::{Session, VERSION_INTERVAL};

type Res = Result<(), Box<dyn std::error::Error>>;

const HISTORY: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::COMMAND
};

struct Folder {
    dir: tempfile::TempDir,
    doc: PathBuf,
    history: History,
}

impl Folder {
    /// A library with one document, `note.md`, and an empty history beside the library.
    fn new(text: &str) -> std::io::Result<Self> {
        let dir = tempfile::tempdir()?;
        fs::create_dir(dir.path().join("library"))?;
        let doc = dir.path().join("library/note.md");
        fs::write(&doc, text)?;
        let history = History::new(dir.path().join("history"));
        Ok(Self { dir, doc, history })
    }

    /// Puts an earlier version in the history, as if it had been taken `ago` seconds ago.
    fn earlier(&self, text: &str, ago: u64) -> std::io::Result<()> {
        let then = SystemTime::now() - Duration::from_secs(ago);
        self.history.take(&self.doc, text, then).map(drop)
    }

    fn open(&self) -> Harness<'static, App> {
        let library = self.doc.parent().map(Path::to_path_buf);
        let mut app = App::with_library(library, Some(self.doc.clone()), None);
        app.set_history(self.dir.path().join("history"));
        let mut h = Harness::builder()
            .with_size([1100.0, 700.0])
            // The library is read in the background, which may ask for more frames.
            .with_max_steps(40)
            .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
        h.run();
        h
    }

    /// The texts in the history, newest first.
    fn versions(&self) -> Result<Vec<String>, Box<dyn std::error::Error>> {
        let versions = self.history.versions(&self.doc)?;
        let texts = versions.iter().map(|v| self.history.read(&self.doc, v));
        Ok(texts.collect::<Result<_, _>>()?)
    }
}

fn key(h: &mut Harness<'_, App>, key: Key, modifiers: Modifiers) {
    h.event(Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    });
    h.run_steps(2);
}

/// Runs frames until `done`: the versions are listed and compared on other threads.
fn wait(h: &mut Harness<'_, App>, what: &str, done: impl Fn(&Harness<'_, App>) -> bool) {
    for _ in 0..500 {
        h.step();
        if done(h) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    unreachable!("never happened: {what}");
}

fn wait_for(h: &mut Harness<'_, App>, label: &str) {
    wait(h, label, |h| h.query_by_label_contains(label).is_some());
}

/// Waits for a line of the comparison, by what a screen reader says of it.
fn wait_for_line(h: &mut Harness<'_, App>, spoken: &str) {
    wait(h, spoken, |h| {
        h.query_all_by(|n| n.value().is_some_and(|v| v == spoken))
            .next()
            .is_some()
    });
}

fn texts(h: &Harness<'_, App>) -> Vec<String> {
    let doc = h.state().view.editor.doc();
    doc.blocks().iter().map(|b| b.text.clone()).collect()
}

fn ids(h: &Harness<'_, App>) -> Vec<BlockId> {
    let doc = h.state().view.editor.doc();
    doc.blocks().iter().map(|b| b.id).collect()
}

fn type_str(h: &mut Harness<'_, App>, s: &str) {
    for c in s.chars() {
        h.event(Event::Text(c.to_string()));
    }
    // One frame: more would move the clock past the pause before a save.
    h.step();
}

/// Writes `text` as another program would, with a different modification time.
fn external_write(path: &Path, text: &str) -> Res {
    fs::write(path, text)?;
    let f = fs::File::options().write(true).open(path)?;
    f.set_modified(SystemTime::now() + Duration::from_secs(5))?;
    Ok(())
}

#[test]
fn a_reload_is_one_undo_step_that_leaves_the_file_alone() -> Res {
    let f = Folder::new("un\n\ndeux\n\ntrois\n")?;
    let mut h = f.open();
    let before = ids(&h);
    let caret = Pos::new(before[2], 3);
    h.state_mut()
        .view
        .editor
        .set_selection(Selection::caret(caret));

    // Not the form Feuillet would write: the reload must not rewrite it.
    let theirs = "Titre\n=====\n\nun\n\ndeux et demi\n\ntrois\n";
    external_write(&f.doc, theirs)?;
    h.run_steps(12);
    assert_eq!(texts(&h), ["Titre", "un", "deux et demi", "trois"]);
    assert_eq!(ids(&h)[1..], before[..], "the blocks kept their ids");
    assert_eq!(h.state().view.editor.selection().head, caret);
    assert_eq!(fs::read_to_string(&f.doc)?, theirs, "nothing was saved");

    // Undoing the reload is an edit like another: it is saved.
    key(&mut h, Key::Z, Modifiers::COMMAND);
    h.run_steps(8);
    assert_eq!(texts(&h), ["un", "deux", "trois"]);
    assert_eq!(fs::read_to_string(&f.doc)?, "un\n\ndeux\n\ntrois\n");
    Ok(())
}

#[test]
fn versions_are_kept_on_opening_and_on_leaving_after_edits() -> Res {
    let f = Folder::new("un\n")?;
    let other = f.doc.with_file_name("autre.md");
    fs::write(&other, "autre\n")?;
    let mut h = f.open();
    assert_eq!(f.versions()?, ["un\n"]);
    type_str(&mut h, "x");
    h.run_steps(6);
    assert_eq!(f.versions()?.len(), 1, "not at every save");
    h.state_mut().open(&other);
    assert_eq!(f.versions()?, ["xun\n", "un\n"]);
    // Leaving without an edit adds nothing.
    h.state_mut().open(&f.doc);
    h.state_mut().open(&other);
    assert_eq!(f.versions()?.len(), 2);
    Ok(())
}

#[test]
fn a_version_is_kept_after_some_minutes_of_editing_not_of_reading() -> Res {
    let f = Folder::new("un\n")?;
    let (mut s, mut editor) = Session::open(&f.doc)?;
    s.set_history(f.history.clone(), &editor);
    let mut now = 1000.0;
    while now < 1000.0 + 3.0 * VERSION_INTERVAL {
        now += 10.0;
        s.tick(&mut editor, now);
    }
    assert_eq!(f.versions()?.len(), 1, "no edit, no version");
    let start = now;
    while f.versions()?.len() == 1 && now < start + 10.0 * VERSION_INTERVAL {
        editor.type_text("a", now);
        s.tick(&mut editor, now);
        s.tick(&mut editor, now + 1.0);
        now += 10.0;
    }
    let edited = now - start;
    assert!(edited > VERSION_INTERVAL * 0.7 && edited < VERSION_INTERVAL * 1.3);
    Ok(())
}

#[test]
fn a_conflict_keeps_the_version_that_loses() -> Res {
    for (button, lost) in [
        ("Use the version on disk", "mon un\n"),
        ("Keep my version", "la leur\n"),
    ] {
        let f = Folder::new("un\n")?;
        let mut h = f.open();
        type_str(&mut h, "mon ");
        external_write(&f.doc, "la leur\n")?;
        h.run_steps(8);
        h.get_by_label(button).click();
        h.run_steps(4);
        assert!(f.versions()?.iter().any(|v| v == lost), "after {button}");
        if lost == "mon un\n" {
            key(&mut h, Key::Z, Modifiers::COMMAND);
            assert_eq!(texts(&h), ["mon un"], "undo has the local edits too");
        }
    }
    Ok(())
}

#[test]
fn a_version_is_found_compared_and_restored_from_the_keyboard() -> Res {
    let f = Folder::new("La vigne pousse mal.\n\nLa fin.\n")?;
    f.earlier(
        "La vigne pousse bien.\n\nUn passage.\n\nLa fin.\n",
        3 * 86_400,
    )?;
    f.earlier("La vigne pousse.\n\nLa fin.\n", 7200)?;
    let mut h = f.open();
    key(&mut h, Key::Y, HISTORY);
    wait_for(&mut h, "first version, 8 words");
    wait_for(&mut h, "This version is the same as the document now.");
    assert!(h.query_by_label("Today").is_some());

    // Down twice: the oldest version, with a passage that is gone since.
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    wait_for_line(&mut h, "Removed: Un passage.");
    wait_for_line(
        &mut h,
        "Changed: La vigne pousse [removed: bien][added: mal].",
    );

    // Type something first? The page is not shown, so keys must not reach it.
    type_str(&mut h, "z");
    assert_eq!(texts(&h).len(), 2);

    let ids_before = ids(&h);
    h.get_by_label("Restore this version").click();
    h.run_steps(8);
    let restored = ["La vigne pousse bien.", "Un passage.", "La fin."];
    assert_eq!(texts(&h), restored);
    assert_eq!(ids(&h)[2], ids_before[1], "unchanged blocks kept their ids");
    assert!(h.query_by_label("Version history").is_none(), "closed");
    assert_eq!(
        fs::read_to_string(&f.doc)?,
        "La vigne pousse bien.\n\nUn passage.\n\nLa fin.\n"
    );
    // Focus is back in the page, and one undo takes the restore back.
    key(&mut h, Key::Z, Modifiers::COMMAND);
    assert_eq!(texts(&h), ["La vigne pousse mal.", "La fin."]);
    Ok(())
}

#[test]
fn restoring_keeps_the_present_text_first() -> Res {
    let f = Folder::new("un\n")?;
    let mut h = f.open();
    type_str(&mut h, "mon ");
    key(&mut h, Key::Y, HISTORY);
    wait_for_line(&mut h, "Changed: [added: mon ]un");
    h.get_by_label("Restore this version").click();
    h.run_steps(4);
    assert_eq!(texts(&h), ["un"]);
    assert_eq!(f.versions()?, ["mon un\n", "un\n"]);
    Ok(())
}

#[test]
fn escape_closes_and_the_history_is_deleted_only_when_confirmed() -> Res {
    let f = Folder::new("un\n")?;
    f.earlier("avant\n", 600)?;
    let mut h = f.open();
    key(&mut h, Key::Y, HISTORY);
    wait_for(&mut h, "first version");
    h.get_by_label("Delete the history…").click();
    h.run_steps(3);
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert!(h.query_by_label("Delete the history").is_none());
    assert_eq!(f.versions()?.len(), 2, "Escape keeps it");

    h.get_by_label("Delete the history…").click();
    h.run_steps(3);
    h.get_by_label("Delete the history").click();
    h.run_steps(2);
    wait_for(&mut h, "No earlier versions yet");
    assert!(f.versions()?.is_empty());
    assert_eq!(fs::read_to_string(&f.doc)?, "un\n");

    key(&mut h, Key::Escape, Modifiers::NONE);
    assert!(h.query_by_label("Version history").is_none());
    type_str(&mut h, "x");
    assert_eq!(texts(&h), ["xun"], "typing goes to the page again");
    Ok(())
}

#[test]
fn a_document_without_a_file_has_no_history() {
    let app = App::new(feuillet_gui::sample::document(20));
    let mut h = Harness::builder().build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    h.run();
    key(&mut h, Key::Y, HISTORY);
    assert!(
        h.query_by_label("No history is kept for this document.")
            .is_some()
    );
}

#[test]
fn days_are_named_relative_to_today() -> Res {
    use chrono::NaiveDate;
    use feuillet_gui::history::day_name;
    let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).ok_or("bad date");
    let today = day(2026, 1, 1)?;
    assert_eq!(day_name(today, today), "Today");
    assert_eq!(day_name(day(2025, 12, 31)?, today), "Yesterday");
    assert_eq!(
        day_name(day(2025, 12, 22)?, today),
        "Monday 22 December 2025"
    );
    assert_eq!(
        day_name(day(2026, 1, 1)?, day(2026, 1, 9)?),
        "Thursday 1 January"
    );
    Ok(())
}
