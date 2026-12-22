//! The open document's file: autosave 500 ms after the last edit, and a check for changes by other
//! programs about once a second (design §2.4). With no local edits a change on disk is loaded silently;
//! with local edits nothing is written until the user chooses which version to keep.

use std::path::Path;

use feuillet_core::{Document, Editor, Pos, Selection};
use feuillet_store::{DiskState, OpenFile, ReadError, Saved};

use crate::editor::EditorView;

/// Seconds after the last edit before saving.
pub const AUTOSAVE_DELAY: f64 = 0.5;
/// Seconds between checks of the file on disk.
pub const CHECK_INTERVAL: f64 = 1.0;
/// Seconds before trying again after a failed save.
const RETRY_DELAY: f64 = 3.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Saved,
    /// Edits waiting for the autosave delay.
    Pending,
    /// Another program changed the file while there were local edits.
    Conflict,
    /// The file was moved or deleted.
    Missing,
    /// The last save or check failed: the message.
    Failed(String),
}

#[derive(Debug)]
pub struct Session {
    file: OpenFile,
    /// The document revision the file holds.
    saved_rev: u64,
    seen_rev: u64,
    last_edit: f64,
    last_check: f64,
    retry_at: f64,
    /// The text on disk, while it conflicts with local edits.
    conflict: Option<String>,
    missing: bool,
    error: Option<String>,
}

impl Session {
    fn new(file: OpenFile, view: &EditorView) -> Self {
        let rev = view.editor.doc().revision();
        Self {
            file,
            saved_rev: rev,
            seen_rev: rev,
            last_edit: 0.0,
            last_check: 0.0,
            retry_at: 0.0,
            conflict: None,
            missing: false,
            error: None,
        }
    }

    /// Opens a document: the session and the editor for it. Opening never writes the file.
    pub fn open(path: &Path) -> Result<(Self, EditorView), ReadError> {
        let (file, text) = OpenFile::open(path)?;
        let view = EditorView::new(Editor::new(feuillet_md::read(&text)));
        Ok((Self::new(file, &view), view))
    }

    /// Creates a new, empty document.
    pub fn create(path: &Path) -> std::io::Result<(Self, EditorView)> {
        let file = OpenFile::create(path)?;
        let view = EditorView::new(Editor::new(Document::from_blocks([(
            feuillet_core::BlockKind::Paragraph,
            String::new(),
        )])));
        Ok((Self::new(file, &view), view))
    }

    pub fn path(&self) -> &Path {
        self.file.path()
    }

    /// The document's name: its file name without `.md`.
    pub fn name(&self) -> String {
        self.path()
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
    }

    pub fn status(&self, view: &EditorView) -> Status {
        if self.conflict.is_some() {
            Status::Conflict
        } else if self.missing {
            Status::Missing
        } else if let Some(e) = &self.error {
            Status::Failed(e.clone())
        } else if view.editor.doc().revision() != self.saved_rev {
            Status::Pending
        } else {
            Status::Saved
        }
    }

    /// Runs once a frame: saves after the autosave delay and checks the file. Returns how many seconds
    /// until it needs to run again.
    pub fn tick(&mut self, view: &mut EditorView, now: f64) -> f64 {
        let rev = view.editor.doc().revision();
        if rev != self.seen_rev {
            self.seen_rev = rev;
            self.last_edit = now;
        }
        if now - self.last_check >= CHECK_INTERVAL {
            self.last_check = now;
            self.check(view);
        }
        let mut next = CHECK_INTERVAL - (now - self.last_check);
        if self.wants_save(view) {
            let at = (self.last_edit + AUTOSAVE_DELAY).max(self.retry_at);
            if now >= at {
                self.save(view, now);
            } else {
                next = next.min(at - now);
            }
        }
        next.max(0.01)
    }

    fn wants_save(&self, view: &EditorView) -> bool {
        view.editor.doc().revision() != self.saved_rev && self.conflict.is_none() && !self.missing
    }

    /// Saves now if there are unsaved edits (before closing the window or opening another document).
    pub fn flush(&mut self, view: &mut EditorView, now: f64) {
        if self.wants_save(view) {
            self.save(view, now);
        }
    }

    fn save(&mut self, view: &EditorView, now: f64) {
        let text = feuillet_md::write(view.editor.doc());
        match self.file.save(&text) {
            Ok(Saved::Written | Saved::Unchanged) => {
                self.saved_rev = view.editor.doc().revision();
                self.error = None;
            }
            Ok(Saved::Conflict) => {
                let disk = match self.file.check() {
                    Some(DiskState::Changed(t)) => t,
                    _ => std::fs::read_to_string(self.path()).unwrap_or_default(),
                };
                self.conflict = Some(disk);
            }
            Err(e) => {
                self.error = Some(e.to_string());
                self.retry_at = now + RETRY_DELAY;
            }
        }
    }

    fn check(&mut self, view: &mut EditorView) {
        if self.missing && self.path().exists() {
            self.missing = false;
        }
        match self.file.check() {
            None => {}
            Some(DiskState::Changed(text)) => {
                if view.editor.doc().revision() == self.saved_rev {
                    self.reload(view, &text);
                } else {
                    self.conflict = Some(text);
                }
            }
            Some(DiskState::Missing) => self.missing = true,
            Some(DiskState::Unreadable(e)) => self.error = Some(e),
        }
    }

    /// Replaces the document with `text` from disk, keeping the caret near where it was.
    fn reload(&mut self, view: &mut EditorView, text: &str) {
        let old = view.editor.selection().head;
        let at = view.editor.doc().index_of(old.block).unwrap_or(0);
        let mut fresh = EditorView::new(Editor::new(feuillet_md::read(text)));
        let doc = fresh.editor.doc();
        if let Some(b) = doc.blocks().get(at.min(doc.len().saturating_sub(1))) {
            let pos = Pos::new(b.id, old.offset.min(b.char_len()));
            fresh.editor.set_selection(Selection::caret(pos));
        }
        // The pictures already read stay: their files haven't changed.
        fresh.pictures = std::mem::take(&mut view.pictures);
        *view = fresh;
        self.file.accept(text);
        self.saved_rev = view.editor.doc().revision();
        self.seen_rev = self.saved_rev;
        self.conflict = None;
        self.error = None;
    }

    /// Resolves a conflict by writing the local version over the file.
    pub fn keep_mine(&mut self, view: &EditorView) {
        let text = feuillet_md::write(view.editor.doc());
        match self.file.overwrite(&text) {
            Ok(()) => {
                self.saved_rev = view.editor.doc().revision();
                self.conflict = None;
                self.missing = false;
                self.error = None;
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    /// Resolves a conflict by loading the version on disk; local edits are dropped.
    pub fn use_disk(&mut self, view: &mut EditorView) {
        if let Some(text) = self.conflict.take() {
            self.reload(view, &text);
        }
    }
}
