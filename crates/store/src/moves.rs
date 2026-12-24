//! Renaming and moving documents and folders of the library, with the versions of the documents and what
//! links to them.

use std::io;
use std::path::{Path, PathBuf};

use feuillet_core::i18n::tr;

use crate::history::History;
use crate::index::Index;
use crate::library::{contents, move_into, rename, scan};
use crate::relink::{Names, affected, users};

/// What becomes of a document or a folder.
#[derive(Clone, Copy, Debug)]
pub enum To<'a> {
    /// Another name, in the same place.
    Name(&'a str),
    /// The same name in another folder, made if it doesn't exist.
    Folder(&'a Path),
}

/// Something that was renamed or moved, and what is left to do.
#[derive(Debug)]
pub struct Moved {
    /// Where it is now.
    pub path: PathBuf,
    /// Changes in the documents that moved: without them, their own pictures and links would be lost. To
    /// apply once the open document knows its new path ([`crate::relink::apply`]).
    pub own: Vec<(PathBuf, Names)>,
    /// Changes in the other documents, for which the user is asked.
    pub others: Vec<(PathBuf, Names)>,
    /// The earlier versions of a document didn't follow.
    pub history_error: Option<io::Error>,
}

/// Where the path `p` is once `old`, which can be a folder above it, has become `new`.
pub fn moved_path(p: &Path, old: &Path, new: &Path) -> PathBuf {
    match p.strip_prefix(old) {
        Ok(rest) if rest.as_os_str().is_empty() => new.to_path_buf(),
        Ok(rest) => new.join(rest),
        Err(_) => p.to_path_buf(),
    }
}

/// Renames or moves a document, or a folder with all it holds. Nothing is ever replaced.
pub fn relocate(
    old: &Path,
    to: To<'_>,
    index: Option<&Index>,
    history: Option<&History>,
) -> io::Result<Moved> {
    let docs: Vec<PathBuf> = if old.is_dir() {
        let entries = scan(old).into_iter().filter(|e| !e.is_dir);
        entries.map(|e| e.path).collect()
    } else {
        vec![old.to_path_buf()]
    };
    // Versions are found by the real path, which has to exist to be known.
    let versions: Vec<PathBuf> = history
        .map(|h| docs.iter().map(|d| h.folder(d)).collect())
        .unwrap_or_default();
    let new = match to {
        To::Name(name) => rename(old, name)?,
        To::Folder(dir) => move_into(old, dir)?,
    };
    let mut moved = Moved {
        own: Vec::new(),
        others: Vec::new(),
        history_error: None,
        path: new,
    };
    let new = moved.path.as_path();
    if new == old {
        return Ok(moved);
    }
    for (doc, from) in docs.iter().zip(&versions) {
        if let Some(h) = history
            && let Err(e) = h.moved(from, &moved_path(doc, old, new))
        {
            moved.history_error = Some(e);
        }
    }
    let changes = match index {
        Some(i) => affected(i, old, new),
        None => affected(&Index::default(), old, new),
    };
    (moved.own, moved.others) = changes.into_iter().partition(|(p, _)| p.starts_with(new));
    Ok(moved)
}

/// What the user is asked before a folder goes to the trash with all it holds.
pub fn trash_question(folder: &Path, index: Option<&Index>) -> String {
    let name = folder.file_name().unwrap_or(folder.as_os_str());
    let (documents, others) = contents(folder);
    let mut text = format!(
        "{} “{}”? {} {documents}, {} {others}.",
        tr("Move to the trash the folder"),
        name.to_string_lossy(),
        tr("Documents in it:"),
        tr("other files:"),
    );
    let users = index.map_or(0, |i| users(i, folder));
    if users > 0 {
        let what = tr("Documents elsewhere that link to it or use its files:");
        text.push_str(&format!(" {what} {users}."));
    }
    text
}

/// Why `old` wasn't renamed or moved, for the user.
pub fn trouble(e: &io::Error, old: &Path, to: To<'_>) -> String {
    match (e.kind(), to) {
        (io::ErrorKind::AlreadyExists, To::Name(_)) if old.is_dir() => {
            tr("Something here has this name already.")
        }
        (io::ErrorKind::AlreadyExists, To::Name(_)) => tr("Another document has this name."),
        (io::ErrorKind::AlreadyExists, To::Folder(_)) => {
            tr("Something with this name is already in that folder.")
        }
        (io::ErrorKind::InvalidFilename, _) if old.is_dir() => tr("A folder can't have this name."),
        (io::ErrorKind::InvalidFilename, _) => tr("A document can't have this name."),
        (io::ErrorKind::InvalidInput, To::Folder(_)) => tr("A folder can't go into itself."),
        _ => return e.to_string(),
    }
    .to_owned()
}
