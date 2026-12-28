//! An open document and its file. The app polls [`OpenFile::check`] about once a second: a cheap
//! fingerprint (modification time and size) says whether to look, and the content decides whether
//! anything changed, so a write of our own or a touch without edits is not reported. This follows
//! Opensidian's watcher (`watcher.rs`: fingerprints, then reconcile by content), for one file at a time.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::save::write_atomic;

type Fingerprint = (SystemTime, u64);

#[derive(Debug)]
pub enum ReadError {
    Io(io::Error),
    /// The file isn't UTF-8 text; it is left alone.
    NotText,
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReadError::Io(e) => e.fmt(f),
            ReadError::NotText => f.write_str("not a UTF-8 text file"),
        }
    }
}

impl std::error::Error for ReadError {}

/// What [`OpenFile::check`] found on disk since the last check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiskState {
    /// Another program changed the file: its new text.
    Changed(String),
    /// The file was moved or deleted.
    Missing,
    /// The file can't be read now (permissions, not text).
    Unreadable(String),
}

/// What [`OpenFile::save`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saved {
    Written,
    /// The file already held this text.
    Unchanged,
    /// Another program changed, moved or deleted the file; nothing was written.
    Conflict,
}

#[derive(Clone, Debug)]
pub struct OpenFile {
    path: PathBuf,
    /// The bytes as last read or written by us.
    known: Vec<u8>,
    /// The fingerprint at the last check (`None`: the file was missing).
    seen: Option<Fingerprint>,
}

fn fingerprint(path: &Path) -> Option<Fingerprint> {
    let m = fs::metadata(path).ok()?;
    Some((m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()))
}

pub(crate) fn read_text(path: &Path) -> Result<String, ReadError> {
    let bytes = fs::read(path).map_err(ReadError::Io)?;
    String::from_utf8(bytes).map_err(|_| ReadError::NotText)
}

impl OpenFile {
    /// Opens a document: returns the file and its text.
    pub fn open(path: &Path) -> Result<(Self, String), ReadError> {
        let seen = fingerprint(path);
        let text = read_text(path)?;
        let file = Self {
            path: path.to_path_buf(),
            known: text.clone().into_bytes(),
            seen,
        };
        Ok((file, text))
    }

    /// Creates a new, empty document. Fails if the file exists.
    pub fn create(path: &Path) -> io::Result<Self> {
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
        Ok(Self {
            path: path.to_path_buf(),
            known: Vec::new(),
            seen: fingerprint(path),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The file was renamed (by Feuillet): `path` is where it is now.
    pub fn moved_to(&mut self, path: PathBuf) {
        self.path = path;
        // Renaming can change the modification time on some systems, not the content.
        self.seen = fingerprint(&self.path);
    }

    /// Whether `text` is what the file held when we last read or wrote it.
    pub fn is_known(&self, text: &str) -> bool {
        self.known == text.as_bytes()
    }

    /// The text the file held when we last read or wrote it.
    pub fn known_text(&self) -> Option<&str> {
        std::str::from_utf8(&self.known).ok()
    }

    /// Looks for changes made by other programs since the last check. `None` when there is nothing new.
    pub fn check(&mut self) -> Option<DiskState> {
        let now = fingerprint(&self.path);
        if now == self.seen {
            return None;
        }
        if now.is_none() {
            self.seen = now;
            return Some(DiskState::Missing);
        }
        match read_text(&self.path) {
            Ok(text) => {
                self.seen = now;
                (!self.is_known(&text)).then_some(DiskState::Changed(text))
            }
            // Not marked as seen: it is reported until it can be read, and never saved over.
            Err(e) => Some(DiskState::Unreadable(e.to_string())),
        }
    }

    /// Records that the document now matches `text` from disk (after reloading it).
    pub fn accept(&mut self, text: &str) {
        self.known = text.as_bytes().to_vec();
    }

    /// Saves `text`, unless the file already holds it. Refuses ([`Saved::Conflict`]) when another program
    /// changed the file since we last read or wrote it: that change must be looked at first. So must its
    /// absence: written again, a file that was renamed would be there twice.
    pub fn save(&mut self, text: &str) -> io::Result<Saved> {
        let now = fingerprint(&self.path);
        if now.is_none() && self.seen.is_some() {
            return Ok(Saved::Conflict);
        }
        if now != self.seen && now.is_some() {
            match read_text(&self.path) {
                Ok(disk) if self.is_known(&disk) => self.seen = now,
                _ => return Ok(Saved::Conflict),
            }
        }
        if now.is_some() && self.is_known(text) {
            return Ok(Saved::Unchanged);
        }
        self.write(text)?;
        Ok(Saved::Written)
    }

    /// Saves `text` whatever is on disk (the user chose to keep their version).
    pub fn overwrite(&mut self, text: &str) -> io::Result<()> {
        self.write(text)
    }

    fn write(&mut self, text: &str) -> io::Result<()> {
        write_atomic(&self.path, text.as_bytes())?;
        self.known = text.as_bytes().to_vec();
        self.seen = fingerprint(&self.path);
        Ok(())
    }
}
