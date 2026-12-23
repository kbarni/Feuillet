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
