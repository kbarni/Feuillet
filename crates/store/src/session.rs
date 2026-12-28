//! The open document's file: autosave 500 ms after the last edit, and a check for changes by other
//! programs about once a second (design §2.4). With no local edits a change on disk is loaded silently;
//! with local edits the two are merged when they don't overlap ([`feuillet_core::merge`]), and otherwise
//! nothing is written until the user chooses which version to keep. The session also says when to keep a
//! version of the document in its history.

use std::path::Path;
use std::thread::JoinHandle;
use std::time::SystemTime;

use feuillet_core::count::Counter;
use feuillet_core::merge::{merge, says_the_same};
use feuillet_core::{Document, Editor, NewBlock};
use feuillet_md::Writer;

use crate::{DiskState, History, OpenFile, ReadError, Saved};

/// What shows the open document: an [`Editor`], or a view around one that has to know when the whole
/// document is replaced.
pub trait Page {
    fn editor(&self) -> &Editor;

    /// Shows another version of the document as one undo step.
    fn replace_document(&mut self, blocks: Vec<NewBlock>, front_matter: Option<String>, now: f64);
}

impl Page for Editor {
    fn editor(&self) -> &Editor {
        self
    }

    fn replace_document(&mut self, blocks: Vec<NewBlock>, front_matter: Option<String>, now: f64) {
        Editor::replace_document(self, blocks, front_matter, now);
    }
}

/// Seconds after the last edit before saving.
pub const AUTOSAVE_DELAY: f64 = 0.5;
/// Seconds between checks of the file on disk.
pub const CHECK_INTERVAL: f64 = 1.0;
/// Seconds during which a merge is worth telling the user.
const MERGE_SHOWN: f64 = 10.0;
/// Seconds before trying again after a failed save.
const RETRY_DELAY: f64 = 3.0;
/// Seconds of editing between two versions in the history.
pub const VERSION_INTERVAL: f64 = 300.0;
/// A pause longer than this, in seconds, counts as this much editing.
const EDITING_PAUSE: f64 = 60.0;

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
    /// When changes of another program were last merged with local edits, and the last tick.
    merged_at: Option<f64>,
    now: f64,
    missing: bool,
    error: Option<String>,
    /// The error is that the file can't be read.
    unreadable: bool,
    /// Where earlier versions are kept; `None` keeps none.
    history: Option<History>,
    /// The document revision the last version in the history was taken at.
    kept_rev: u64,
    /// Seconds of editing since then.
    edited_for: f64,
    history_error: Option<String>,
    /// The words of the document, and the revision they were counted at.
    counted: (u64, usize),
    counter: Counter,
    /// The words the user added since they were last asked for, less those taken out.
    written: isize,
    writer: Writer,
    /// The writer that a thread gets ready for the first save.
    preparing: Option<JoinHandle<Writer>>,
}

impl Session {
    fn new(file: OpenFile, view: &impl Page) -> Self {
        let rev = view.editor().doc().revision();
        let doc = view.editor().doc().clone();
        let mut counter = Counter::default();
        let words = counter.count(&doc).words;
        let preparing = std::thread::Builder::new().name("writer".to_owned());
        let preparing = preparing.spawn(move || {
            let mut writer = Writer::default();
            writer.write(&doc);
            writer
        });
        Self {
            file,
            saved_rev: rev,
            seen_rev: rev,
            last_edit: 0.0,
            last_check: 0.0,
            retry_at: 0.0,
            conflict: None,
            merged_at: None,
            now: 0.0,
            missing: false,
            error: None,
            unreadable: false,
            history: None,
            kept_rev: rev,
            edited_for: 0.0,
            history_error: None,
            counted: (rev, words),
            counter,
            written: 0,
            writer: Writer::default(),
            // Without a thread, the first save only takes longer.
            preparing: preparing.ok(),
        }
    }

    /// The document as Markdown.
    fn text(&mut self, view: &impl Page) -> String {
        if let Some(ready) = self.preparing.take_if(|p| p.is_finished())
            && let Ok(writer) = ready.join()
        {
            self.writer = writer;
        }
        // Not waited for: what this writes is kept as well.
        self.preparing = None;
        self.writer.write(view.editor().doc())
    }

    /// Opens a document: the session and the editor for it. Opening never writes the file.
    pub fn open(path: &Path) -> Result<(Self, Editor), ReadError> {
        let (file, text) = OpenFile::open(path)?;
        let view = Editor::new(feuillet_md::read(&text));
        Ok((Self::new(file, &view), view))
    }

    /// Creates a new, empty document.
    pub fn create(path: &Path) -> std::io::Result<(Self, Editor)> {
        let file = OpenFile::create(path)?;
        let view = Editor::new(Document::new());
        Ok((Self::new(file, &view), view))
    }

    pub fn path(&self) -> &Path {
        self.file.path()
    }

    /// The file has another name now.
    pub fn moved_to(&mut self, path: &Path) {
        self.file.moved_to(path.to_path_buf());
    }

    /// Keeps the document's history from now on, starting with its present text if the last version is
    /// different.
    pub fn set_history(&mut self, history: History, view: &impl Page) {
        self.history = Some(history);
        let text = match self.file.known_text() {
            // As the file has it, before Feuillet puts it in its own form.
            Some(t) if view.editor().doc().revision() == self.saved_rev => t.to_owned(),
            _ => self.text(view),
        };
        self.keep_text(&text);
        self.kept_rev = view.editor().doc().revision();
    }

    pub fn history(&self) -> Option<&History> {
        self.history.as_ref()
    }

    /// Why the last version couldn't be kept.
    pub fn history_error(&self) -> Option<&str> {
        self.history_error.as_deref()
    }

    /// Puts `text` in the history. False when it couldn't be written.
    fn keep_text(&mut self, text: &str) -> bool {
        let Some(h) = &self.history else { return true };
        self.history_error = h
            .take(self.file.path(), text, SystemTime::now())
            .err()
            .map(|e| e.to_string());
        self.history_error.is_none()
    }

    /// Puts the document in its history if it changed since the last version. False when it couldn't be
    /// written.
    pub fn keep_version(&mut self, view: &impl Page) -> bool {
        let rev = view.editor().doc().revision();
        if self.history.is_none() || rev == self.kept_rev {
            return true;
        }
        self.edited_for = 0.0;
        let text = self.text(view);
        let kept = self.keep_text(&text);
        if kept {
            self.kept_rev = rev;
        }
        kept
    }

    /// Goes back to `text`, an earlier version, as one undo step. The present state is put in the history
    /// first; if that fails, nothing changes and the result is false.
    pub fn restore(&mut self, view: &mut impl Page, text: &str, now: f64) -> bool {
        if !self.keep_version(view) {
            return false;
        }
        self.count_written(view);
        replace_document(view, text, now);
        self.count_again(view);
        true
    }

    /// The words the user added to the document since the last call, less those taken out. Changes made by
    /// other programs and restored versions are not the user's writing.
    pub fn take_written(&mut self) -> isize {
        std::mem::take(&mut self.written)
    }

    /// Counts the words of the edits since the last count as the user's.
    fn count_written(&mut self, view: &impl Page) {
        let before = self.counted;
        if view.editor().doc().revision() != before.0 {
            self.count_again(view);
            self.written += self.counted.1 as isize - before.1 as isize;
        }
    }

    /// Counts the words again after a change that isn't the user's writing.
    fn count_again(&mut self, view: &impl Page) {
        let doc = view.editor().doc();
        self.counted = (doc.revision(), self.counter.count(doc).words);
    }

    /// The document revision the file holds.
    pub fn saved_rev(&self) -> u64 {
        self.saved_rev
    }

    /// The text of the file, when the document has no edits it doesn't hold.
    pub fn saved_text(&self, view: &impl Page) -> Option<&str> {
        let saved = view.editor().doc().revision() == self.saved_rev;
        self.file.known_text().filter(|_| saved)
    }

    /// The document's name: its file name without `.md`.
    pub fn name(&self) -> String {
        self.path()
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
    }

    pub fn status(&self, view: &impl Page) -> Status {
        if self.conflict.is_some() {
            Status::Conflict
        } else if self.missing {
            Status::Missing
        } else if let Some(e) = &self.error {
            Status::Failed(e.clone())
        } else if view.editor().doc().revision() != self.saved_rev {
            Status::Pending
        } else {
            Status::Saved
        }
    }

    /// Whether changes of another program were merged with local edits a moment ago.
    pub fn just_merged(&self) -> bool {
        self.merged_at.is_some_and(|t| self.now - t < MERGE_SHOWN)
    }

    /// The text on disk, in Feuillet's own form, while it conflicts with local edits.
    pub fn conflicting(&self) -> Option<String> {
        let text = self.conflict.as_deref()?;
        Some(feuillet_md::write(&feuillet_md::read(text)))
    }

    /// Runs once a frame: saves after the autosave delay and checks the file. Returns how many seconds
    /// until it needs to run again.
    pub fn tick(&mut self, view: &mut impl Page, now: f64) -> f64 {
        self.now = now;
        let rev = view.editor().doc().revision();
        if rev != self.seen_rev {
            self.seen_rev = rev;
            self.edited_for += (now - self.last_edit).clamp(0.0, EDITING_PAUSE);
            self.last_edit = now;
        }
        if now - self.last_check >= CHECK_INTERVAL {
            self.last_check = now;
            self.check(view, now);
        }
        // Not at each key: it reads the whole document.
        if now - self.last_edit >= AUTOSAVE_DELAY {
            self.count_written(view);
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
        if self.edited_for >= VERSION_INTERVAL && now - self.last_edit >= AUTOSAVE_DELAY {
            self.keep_version(view);
        }
        next.max(0.01)
    }

    /// Leaves the document (closing the window, opening another one): saves it and keeps this version.
    pub fn close(&mut self, view: &mut impl Page, now: f64) {
        self.flush(view, now);
        self.count_written(view);
        self.keep_version(view);
    }

    fn wants_save(&self, view: &impl Page) -> bool {
        view.editor().doc().revision() != self.saved_rev && self.conflict.is_none() && !self.missing
    }

    /// Saves now if there are unsaved edits (before closing the window or opening another document).
    pub fn flush(&mut self, view: &mut impl Page, now: f64) {
        // A second time when the first one found changes to merge.
        for _ in 0..2 {
            if self.wants_save(view) {
                self.save(view, now);
            }
        }
    }

    fn save(&mut self, view: &mut impl Page, now: f64) {
        let text = self.text(view);
        match self.file.save(&text) {
            Ok(Saved::Written | Saved::Unchanged) => {
                self.saved_rev = view.editor().doc().revision();
                self.error = None;
            }
            Ok(Saved::Conflict) => {
                self.check(view, now);
                if self.error.is_some() {
                    self.retry_at = now + RETRY_DELAY;
                }
            }
            Err(e) => {
                self.error = Some(e.to_string());
                self.retry_at = now + RETRY_DELAY;
            }
        }
    }

    fn check(&mut self, view: &mut impl Page, now: f64) {
        if self.missing && self.path().exists() {
            self.missing = false;
        }
        let found = self.file.check();
        if self.unreadable && !matches!(found, Some(DiskState::Unreadable(_))) {
            self.unreadable = false;
            self.error = None;
            self.retry_at = now;
        }
        match found {
            None => {}
            Some(DiskState::Changed(text)) => {
                if view.editor().doc().revision() == self.saved_rev {
                    self.reload(view, &text, now);
                } else if !self.merge(view, &text, now) {
                    self.conflict = Some(text);
                }
            }
            Some(DiskState::Missing) => self.missing = true,
            Some(DiskState::Unreadable(e)) => {
                self.error = Some(e);
                self.unreadable = true;
            }
        }
    }

    /// Puts the changes another program made (`theirs` is the file now) together with the local edits, as
    /// one undo step. False, and nothing done, when they overlap.
    fn merge(&mut self, view: &mut impl Page, theirs: &str, now: f64) -> bool {
        // An empty file is more likely one being written than a text somebody deleted.
        let Some(base) = self.file.known_text().filter(|_| !theirs.trim().is_empty()) else {
            return false;
        };
        let (base, disk) = (feuillet_md::read(base), feuillet_md::read(theirs));
        let Some((blocks, front_matter)) = merge(&base, view.editor().doc(), &disk) else {
            return false;
        };
        let mut merged = Document::from_blocks(blocks.iter().cloned());
        merged.front_matter.clone_from(&front_matter);
        let read = feuillet_md::read(&feuillet_md::write(&merged));
        if !says_the_same(&blocks, &read) || read.front_matter != front_matter {
            return false;
        }
        // Both versions stay in the history: undoing the merge writes the local one over the other.
        self.keep_version(view);
        self.keep_text(theirs);
        self.count_written(view);
        view.replace_document(blocks, front_matter, now);
        self.count_again(view);
        self.file.accept(theirs);
        self.conflict = None;
        self.error = None;
        self.merged_at = Some(now);
        true
    }

    /// Replaces the document with `text` from disk, as one undo step. The file holds this version, so
    /// nothing is saved until the next edit (which can be undoing the reload).
    fn reload(&mut self, view: &mut impl Page, text: &str, now: f64) {
        self.keep_version(view);
        self.count_written(view);
        replace_document(view, text, now);
        self.count_again(view);
        self.file.accept(text);
        self.saved_rev = view.editor().doc().revision();
        self.seen_rev = self.saved_rev;
        self.conflict = None;
        self.error = None;
    }

    /// Resolves a conflict by writing the local version over the file.
    pub fn keep_mine(&mut self, view: &impl Page) {
        // The other program's version is about to be gone from the disk.
        if let Some(theirs) = self.conflict.clone() {
            self.keep_text(&theirs);
        }
        let text = self.text(view);
        match self.file.overwrite(&text) {
            Ok(()) => {
                self.saved_rev = view.editor().doc().revision();
                self.conflict = None;
                self.missing = false;
                self.error = None;
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    /// Resolves a conflict by loading the version on disk; undo and the history still have the local edits.
    pub fn use_disk(&mut self, view: &mut impl Page, now: f64) {
        if let Some(text) = self.conflict.take() {
            self.reload(view, &text, now);
        }
    }
}

fn replace_document(view: &mut impl Page, text: &str, now: f64) {
    let doc = feuillet_md::read(text);
    let blocks = doc.blocks().iter().map(NewBlock::from).collect();
    view.replace_document(blocks, doc.front_matter, now);
}
