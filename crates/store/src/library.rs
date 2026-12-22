//! The library: a folder of Markdown documents, shown as a tree in the sidebar.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// One line of the library tree, in display order (folders first, then documents, by name).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    /// Shown name: the folder name, or the document's file name without `.md`.
    pub name: String,
    /// Nesting depth below the library root (0 for its direct children).
    pub depth: usize,
    pub is_dir: bool,
}

const MAX_DEPTH: usize = 12;
const MAX_ENTRIES: usize = 20_000;

/// Whether a path is a Markdown document.
pub fn is_document(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
}

/// Lists the documents under `root`, and the folders holding any. Hidden files and folders (starting
/// with `.`) and symbolic links to folders are skipped; unreadable folders are left out.
pub fn scan(root: &Path) -> Vec<Entry> {
    let mut out = Vec::new();
    walk(root, 0, &mut out);
    out
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<Entry>) {
    if depth > MAX_DEPTH || out.len() >= MAX_ENTRIES {
        return;
    }
    let Ok(read) = fs::read_dir(dir) else {
        return;
    };
    let mut dirs = Vec::new();
    let mut docs = Vec::new();
    for entry in read.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            dirs.push((name, path));
        } else if is_document(&path) && (kind.is_file() || path.is_file()) {
            let shown = path
                .file_stem()
                .map_or(name.clone(), |s| s.to_string_lossy().into_owned());
            docs.push((shown, path));
        }
    }
    let key = |s: &String| s.to_lowercase();
    dirs.sort_by_key(|(n, _)| key(n));
    docs.sort_by_key(|(n, _)| key(n));
    for (name, path) in dirs {
        let at = out.len();
        out.push(Entry {
            path: path.clone(),
            name,
            depth,
            is_dir: true,
        });
        walk(&path, depth + 1, out);
        if out.len() == at + 1 {
            out.pop(); // no documents inside
        }
    }
    for (name, path) in docs {
        if out.len() >= MAX_ENTRIES {
            return;
        }
        out.push(Entry {
            path,
            name,
            depth,
            is_dir: false,
        });
    }
}

/// A file name for a new document in `dir` that isn't taken: `base.md`, then `base 2.md`, `base 3.md`…
pub fn free_name(dir: &Path, base: &str) -> PathBuf {
    let mut n = 1;
    loop {
        let name = if n == 1 {
            format!("{base}.md")
        } else {
            format!("{base} {n}.md")
        };
        let path = dir.join(name);
        if !path.exists() {
            return path;
        }
        n += 1;
    }
}

/// Whether a document can have this name (without `.md`) on every system Feuillet runs on.
pub fn is_valid_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.trim() == name
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !name.contains(char::is_control)
}

/// Gives a document another name, in the same folder, and returns its new path. Never replaces another
/// file: that is an `AlreadyExists` error.
pub fn rename(path: &Path, name: &str) -> io::Result<PathBuf> {
    if !is_valid_name(name) {
        return Err(io::ErrorKind::InvalidFilename.into());
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("md");
    let new = path.with_file_name(format!("{name}.{ext}"));
    if new == path {
        return Ok(new);
    }
    let meta = fs::symlink_metadata(path)?;
    // "note" to "Note" where the system doesn't tell them apart: it is the same file.
    let same = new.to_string_lossy().to_lowercase() == path.to_string_lossy().to_lowercase()
        && fs::canonicalize(&new).is_ok_and(|n| fs::canonicalize(path).is_ok_and(|p| p == n))
        && !is_link(&new);
    if !same {
        if fs::symlink_metadata(&new).is_ok() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        // A second name for the file, then the first one goes: unlike a plain rename, this fails if a file
        // of that name has just appeared. Not every file system can.
        if meta.is_file() {
            match fs::hard_link(path, &new) {
                Ok(()) => {
                    if let Err(e) = fs::remove_file(path) {
                        let _ = fs::remove_file(&new);
                        return Err(e);
                    }
                    return Ok(new);
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(e),
                Err(_) => {}
            }
        }
    }
    fs::rename(path, &new)?;
    Ok(new)
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_symlink())
}

/// The suggested library folder for a first start: `Feuillet` in the user's documents folder. Nothing is
/// created until the user accepts it.
pub fn suggested_root() -> Option<PathBuf> {
    directories::UserDirs::new().and_then(|d| d.document_dir().map(|p| p.join("Feuillet")))
}
