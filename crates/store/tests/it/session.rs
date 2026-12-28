//! The open document while other programs write its file.

use std::fs;
use std::path::PathBuf;

use feuillet_core::{Editor, Pos, Selection};
use feuillet_store::History;
use feuillet_store::session::{Session, Status};

type Res = Result<(), Box<dyn std::error::Error>>;

struct Desk {
    _dir: tempfile::TempDir,
    path: PathBuf,
    session: Session,
    editor: Editor,
    now: f64,
}

impl Desk {
    fn new(text: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("a.md");
        fs::write(&path, text)?;
        let (mut session, editor) = Session::open(&path)?;
        session.set_history(History::new(dir.path().join("history")), &editor);
        Ok(Self {
            _dir: dir,
            path,
            session,
            editor,
            now: 100.0,
        })
    }

    /// Types at the end of the `n`th block.
    fn type_in(&mut self, n: usize, text: &str) {
        let b = &self.editor.doc().blocks()[n];
        let end = Pos::new(b.id, b.char_len());
        self.editor.set_selection(Selection::caret(end));
        self.editor.type_text(text, self.now);
    }

    fn wait(&mut self, seconds: f64) {
        let end = self.now + seconds;
        while self.now < end {
            self.session.tick(&mut self.editor, self.now);
            self.now += 0.1;
        }
    }

    fn status(&self) -> Status {
        self.session.status(&self.editor)
    }

    fn text(&self) -> String {
        feuillet_md::write(self.editor.doc())
    }

    fn file(&self) -> String {
        fs::read_to_string(&self.path).unwrap_or_default()
    }
}

#[test]
fn a_file_that_is_not_text_any_more_is_never_saved_over() -> Res {
    let mut d = Desk::new("un\n")?;
    d.type_in(0, " deux");
    let bytes = [0xff, 0xfe, 0x00, 0x41];
    fs::write(&d.path, bytes)?;
    d.wait(10.0);
    d.session.close(&mut d.editor, d.now);
    assert_eq!(fs::read(&d.path)?, bytes);
    assert!(matches!(d.status(), Status::Failed(_)), "{:?}", d.status());
    // Saving goes on once the file is as it was.
    fs::write(&d.path, "un\n")?;
    d.wait(5.0);
    assert_eq!(d.file(), "un deux\n");
    assert_eq!(d.status(), Status::Saved);
    Ok(())
}

#[test]
fn edits_elsewhere_in_the_document_are_merged_and_saved() -> Res {
    let mut d = Desk::new("---\ntitle: a\n---\n\nun\n\ndeux\n\ntrois\n")?;
    d.type_in(0, " ici");
    let caret = d.editor.selection();
    fs::write(
        &d.path,
        "---\ntitle: b\n---\n\nun\n\ndeux\n\ntrois là\n\n- quatre\n",
    )?;
    d.wait(3.0);
    let both = "---\ntitle: b\n---\n\nun ici\n\ndeux\n\ntrois là\n\n- quatre\n";
    assert_eq!(d.file(), both);
    assert_eq!(d.status(), Status::Saved);
    assert!(d.session.just_merged());
    assert_eq!(d.editor.selection(), caret, "typing goes on where it was");
    // Said for a moment only.
    d.wait(15.0);
    assert!(!d.session.just_merged());

    // One undo step, and the other program's text is still in the history.
    d.editor.undo();
    assert!(
        d.text().starts_with("---\ntitle: a\n---\n\nun ici"),
        "{}",
        d.text()
    );
    d.wait(3.0);
    let history = d.session.history().ok_or("no history")?;
    let mut kept = Vec::new();
    for v in history.versions(&d.path)? {
        kept.push(history.read(&d.path, &v)?);
    }
    assert!(
        kept.iter()
            .any(|t| t.contains("quatre") && !t.contains("ici")),
        "{kept:?}"
    );
    Ok(())
}

#[test]
fn a_document_closed_just_after_a_change_elsewhere_has_both() -> Res {
    let mut d = Desk::new("un\n\ndeux\n")?;
    d.type_in(0, "X");
    fs::write(&d.path, "un\n\ndeux, plus long\n")?;
    d.session.close(&mut d.editor, d.now);
    assert_eq!(d.file(), "unX\n\ndeux, plus long\n");
    Ok(())
}

#[test]
fn a_conflict_waits_for_the_user_until_the_other_side_makes_room() -> Res {
    let mut d = Desk::new("un\n\ndeux\n")?;
    d.type_in(0, " ici");
    fs::write(&d.path, "un là\n\ndeux\n")?;
    d.wait(5.0);
    assert_eq!(d.status(), Status::Conflict);
    assert_eq!(d.file(), "un là\n\ndeux\n");
    assert_eq!(d.text(), "un ici\n\ndeux\n");
    assert_eq!(d.session.conflicting().as_deref(), Some("un là\n\ndeux\n"));
    // Written again, elsewhere this time: still measured from the text both started from.
    fs::write(&d.path, "un\n\ndeux là\n")?;
    d.wait(5.0);
    assert_eq!(d.status(), Status::Saved);
    assert_eq!(d.file(), "un ici\n\ndeux là\n");
    Ok(())
}

#[test]
fn a_file_found_empty_is_not_merged() -> Res {
    let mut d = Desk::new("un\n\ndeux\n")?;
    d.type_in(1, "\n");
    d.type_in(1, " fin");
    fs::write(&d.path, "")?;
    d.wait(5.0);
    assert_eq!(d.status(), Status::Conflict);
    assert_eq!(d.file(), "");
    Ok(())
}

#[test]
fn only_the_words_the_user_writes_are_counted() -> Res {
    let mut d = Desk::new("un deux\n\ntrois\n")?;
    d.wait(1.0);
    assert_eq!(d.session.take_written(), 0, "opening writes nothing");
    d.type_in(0, " quatre cinq");
    d.wait(1.0);
    assert_eq!(d.session.take_written(), 2);
    assert_eq!(d.session.take_written(), 0, "taken once");
    d.editor.undo();
    d.wait(1.0);
    assert_eq!(d.session.take_written(), -2);

    // Another program's words, loaded or merged with the user's, aren't the user's.
    fs::write(&d.path, "un deux\n\ntrois\n\nsix sept huit\n")?;
    d.wait(3.0);
    assert!(d.text().contains("huit"));
    assert_eq!(d.session.take_written(), 0);
    d.type_in(0, " neuf");
    fs::write(&d.path, "un deux\n\ntrois\n\nsix sept huit dix onze\n")?;
    d.wait(3.0);
    assert!(d.text().contains("neuf") && d.text().contains("onze"));
    assert_eq!(d.session.take_written(), 1);

    // Nor are those of an earlier version. What was just typed counts, even when the document closes.
    d.type_in(1, " douze");
    assert!(d.session.restore(&mut d.editor, "rien\n", d.now));
    assert_eq!(d.session.take_written(), 1);
    d.type_in(0, " treize");
    d.session.close(&mut d.editor, d.now);
    assert_eq!(d.session.take_written(), 1);
    Ok(())
}

#[test]
fn each_save_has_the_whole_document_as_it_is() -> Res {
    let mut d = Desk::new("# Un\n\nDeux\n\n1. trois\n2. quatre\n\n> cinq\n")?;
    for (n, text) in [(1, " *a*"), (3, " [x"), (1, " b"), (0, " #"), (4, " ==c==")] {
        d.type_in(n, text);
        d.wait(1.0);
        assert_eq!((d.status(), d.file()), (Status::Saved, d.text()));
    }
    // Undoing brings back blocks as they were several saves ago.
    while d.editor.can_undo() {
        d.editor.undo();
        d.wait(1.0);
        assert_eq!((d.status(), d.file()), (Status::Saved, d.text()));
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_read_only_document_says_so_and_is_saved_once_it_can_be() -> Res {
    use std::os::unix::fs::PermissionsExt;
    let mut d = Desk::new("un\n")?;
    fs::set_permissions(&d.path, fs::Permissions::from_mode(0o444))?;
    d.type_in(0, " deux");
    d.wait(1.0);
    assert!(matches!(d.status(), Status::Failed(e) if e.contains("read-only")));
    assert_eq!(d.file(), "un\n");
    fs::set_permissions(&d.path, fs::Permissions::from_mode(0o644))?;
    d.wait(5.0);
    assert_eq!((d.status(), d.file()), (Status::Saved, d.text()));
    Ok(())
}

/// Ticks in real time until the document is saved, 5 s at most.
fn until_saved(d: &mut Desk) {
    for _ in 0..500 {
        d.wait(0.1);
        if d.status() == Status::Saved {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn a_save_in_the_background_never_passes_for_one_of_later_edits() -> Res {
    let mut d = Desk::new("un\n")?;
    d.session.save_in_background(true);
    for i in 0..20 {
        d.type_in(0, " a");
        d.now += 1.0;
        d.session.tick(&mut d.editor, d.now); // sees the edit
        d.now += 0.6;
        d.session.tick(&mut d.editor, d.now); // starts the save
        assert_eq!(d.status(), Status::Pending);
        d.type_in(0, " b");
        if i % 2 == 0 {
            // Leaving waits for the disk.
            d.session.flush(&mut d.editor, d.now);
        } else {
            until_saved(&mut d);
        }
        assert_eq!((d.status(), d.file()), (Status::Saved, d.text()));
    }
    Ok(())
}

#[test]
fn a_save_in_the_background_sees_changes_of_other_programs() -> Res {
    let mut d = Desk::new("un\n\ndeux\n\ntrois\n")?;
    d.session.save_in_background(true);
    d.type_in(0, " ici");
    d.session.tick(&mut d.editor, d.now);
    fs::write(&d.path, "un\n\ndeux\n\ntrois ailleurs\n")?;
    d.now += 0.6;
    until_saved(&mut d);
    assert_eq!(d.file(), "un ici\n\ndeux\n\ntrois ailleurs\n");
    // Renamed while it is being saved: the edit goes to the file under its new name.
    d.type_in(1, " encore");
    d.now += 1.0;
    d.session.tick(&mut d.editor, d.now);
    d.now += 0.6;
    d.session.tick(&mut d.editor, d.now);
    d.session.flush(&mut d.editor, d.now);
    let new = d.path.with_file_name("b.md");
    fs::rename(&d.path, &new)?;
    d.session.moved_to(&new);
    d.type_in(1, " !");
    until_saved(&mut d);
    assert!(!d.path.exists());
    assert_eq!(fs::read_to_string(&new)?, d.text());
    Ok(())
}

#[test]
fn a_file_moved_just_before_a_save_is_not_made_again() -> Res {
    for background in [false, true] {
        let mut d = Desk::new("un\n")?;
        d.session.save_in_background(background);
        d.wait(0.2);
        d.type_in(0, " deux");
        d.session.tick(&mut d.editor, d.now);
        let elsewhere = d.path.with_file_name("b.md");
        fs::rename(&d.path, &elsewhere)?;
        // The save comes before the next look at the file.
        d.now += 0.6;
        d.session.tick(&mut d.editor, d.now);
        d.session.flush(&mut d.editor, d.now);
        assert_eq!(d.status(), Status::Missing);
        assert!(!d.path.exists());
        // The user's choice writes it.
        d.session.keep_mine(&d.editor);
        assert_eq!((d.status(), d.file()), (Status::Saved, "un deux\n".into()));
        assert_eq!(fs::read_to_string(&elsewhere)?, "un\n");
    }
    Ok(())
}
