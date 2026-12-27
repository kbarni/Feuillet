//! The library: a folder of Markdown documents, shown as a tree in the sidebar.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use feuillet_core::find::{FindOptions, Query};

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
        && !is_device(name)
}

/// Names Windows keeps for itself, whatever follows their first dot.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end();
    let numbered = |p: &str| {
        let head = stem.get(..3).filter(|h| h.eq_ignore_ascii_case(p));
        head.is_some() && matches!(stem.as_bytes()[3..], [b'1'..=b'9'])
    };
    ["con", "prn", "aux", "nul"]
        .iter()
        .any(|d| stem.eq_ignore_ascii_case(d))
        || numbered("com")
        || numbered("lpt")
}

/// Gives a document or a folder another name, in the same place, and returns its new path. Never replaces
/// anything: that is an `AlreadyExists` error.
pub fn rename(path: &Path, name: &str) -> io::Result<PathBuf> {
    if !is_valid_name(name) {
        return Err(io::ErrorKind::InvalidFilename.into());
    }
    let new = if path.is_dir() {
        path.with_file_name(name)
    } else {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("md");
        path.with_file_name(format!("{name}.{ext}"))
    };
    shift(path, &new)?;
    Ok(new)
}

/// Moves a document or a folder into the folder `dir`, made if it doesn't exist, and returns its new path.
/// Never replaces anything, and a folder can't go into itself.
pub fn move_into(path: &Path, dir: &Path) -> io::Result<PathBuf> {
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    if dir.starts_with(path) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let new = dir.join(name);
    fs::symlink_metadata(path)?;
    if new != path && fs::symlink_metadata(&new).is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::create_dir_all(dir)?;
    shift(path, &new)?;
    Ok(new)
}

/// Gives a file or a folder the path `new`, unless something is there.
fn shift(path: &Path, new: &Path) -> io::Result<()> {
    if new == path {
        return Ok(());
    }
    let meta = fs::symlink_metadata(path)?;
    // "note" to "Note" where the system doesn't tell them apart: it is the same file.
    let same = new.to_string_lossy().to_lowercase() == path.to_string_lossy().to_lowercase()
        && fs::canonicalize(new).is_ok_and(|n| fs::canonicalize(path).is_ok_and(|p| p == n))
        && !is_link(new);
    if !same {
        if fs::symlink_metadata(new).is_ok() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        // A second name for the file, then the first one goes: unlike a plain rename, this fails if a file
        // of that name has just appeared. Not every file system can.
        if meta.is_file() {
            match fs::hard_link(path, new) {
                Ok(()) => {
                    if let Err(e) = fs::remove_file(path) {
                        let _ = fs::remove_file(new);
                        return Err(e);
                    }
                    return Ok(());
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(e),
                Err(_) => {}
            }
        }
    }
    #[cfg(unix)]
    if meta.is_symlink() && path.parent() != new.parent() {
        // Its target is relative to the folder it was in.
        let target = fs::read_link(path)?;
        if target.is_relative() {
            let from = path.parent().unwrap_or(Path::new("."));
            std::os::unix::fs::symlink(std::path::absolute(from)?.join(target), new)?;
            return fs::remove_file(path);
        }
    }
    fs::rename(path, new)
}

/// The folders of the library, its top first, also those without documents. Hidden ones, symbolic links
/// and the folders of attachments are left out.
pub fn folders(root: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        out.push(dir.to_path_buf());
        let Ok(read) = fs::read_dir(dir) else { return };
        if depth > MAX_DEPTH || out.len() >= MAX_ENTRIES {
            return;
        }
        let mut dirs: Vec<(String, PathBuf)> = read
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
            .filter(|(name, _)| !name.starts_with('.') && name != crate::attachments::FOLDER)
            .collect();
        dirs.sort_by_key(|(name, _)| name.to_lowercase());
        for (_, path) in dirs {
            walk(&path, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    walk(root, 0, &mut out);
    out
}

/// A folder something can be moved to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Destination {
    pub path: PathBuf,
    /// Its path in the library; the library's own name for its top.
    pub label: String,
    /// It would be made.
    pub new: bool,
}

/// Where `moving` can go among `folders` (see [`folders`]), for what the user typed. Last comes the folder
/// of that name, if there is none yet.
pub fn destinations(
    root: &Path,
    folders: &[PathBuf],
    moving: &Path,
    typed: &str,
) -> Vec<Destination> {
    let typed = typed.trim();
    let query = Query::new(typed, FindOptions::default());
    let label = |p: &Path| {
        let parts = p.strip_prefix(root).unwrap_or(p).components();
        let parts: Vec<_> = parts.map(|c| c.as_os_str().to_string_lossy()).collect();
        if parts.is_empty() {
            root.file_name()
                .unwrap_or(root.as_os_str())
                .to_string_lossy()
                .into_owned()
        } else {
            parts.join("/")
        }
    };
    let mut out: Vec<Destination> = folders
        .iter()
        .filter(|f| !f.starts_with(moving) && Some(f.as_path()) != moving.parent())
        .map(|f| Destination {
            path: f.clone(),
            label: label(f),
            new: false,
        })
        .filter(|d| typed.is_empty() || !query.find_in(&d.label).is_empty())
        .collect();
    let same = |f: &PathBuf| label(f).to_lowercase() == typed.to_lowercase();
    let names: Vec<&str> = typed.split('/').map(str::trim).collect();
    let path = names.iter().fold(root.to_path_buf(), |p, n| p.join(n));
    if names.iter().all(|n| is_valid_name(n))
        && !path.exists()
        && !folders.iter().any(same)
        && !path.starts_with(moving)
        && is_inside(root, &path)
    {
        out.push(Destination {
            label: names.join("/"),
            path,
            new: true,
        });
    }
    out
}

/// Whether what exists of `path` is in `root` for real: a folder can be a link that leads elsewhere.
fn is_inside(root: &Path, path: &Path) -> bool {
    let existing = path.ancestors().find(|p| p.exists());
    let real = existing.and_then(|p| fs::canonicalize(p).ok());
    real.is_some_and(|p| fs::canonicalize(root).is_ok_and(|r| p.starts_with(r)))
}

/// How many documents and other files a folder holds, hidden ones included.
pub fn contents(dir: &Path) -> (usize, usize) {
    let (mut documents, mut others) = (0, 0);
    let mut left = vec![dir.to_path_buf()];
    while let Some(d) = left.pop() {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                left.push(e.path());
            } else if is_document(&e.path()) {
                documents += 1;
            } else {
                others += 1;
            }
        }
    }
    (documents, others)
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_symlink())
}

/// The suggested library folder for a first start: `Feuillet` in the user's documents folder. Nothing is
/// created until the user accepts it.
pub fn suggested_root() -> Option<PathBuf> {
    directories::UserDirs::new().and_then(|d| d.document_dir().map(|p| p.join("Feuillet")))
}
