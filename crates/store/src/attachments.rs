//! Pictures brought into a document are copied into `attachments/` next to it, and the document refers to
//! them by a relative path. Copies are crash-safe like saves (written aside, then put in place whole), never
//! replace a file, and never leave the document's folder.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::save::{create_temp, sync_dir, write_atomic};

/// The folder pictures go to, next to the document.
pub const FOLDER: &str = "attachments";

/// Picture files a document takes. Not all of them can be shown.
pub const PICTURES: [&str; 11] = [
    "png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "tif", "tiff", "avif", "heic",
];

/// The largest file copied.
const MAX_FILE: u64 = 512 * 1024 * 1024;

/// Whether a file name is a picture's.
pub fn is_picture(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| PICTURES.iter().any(|p| e.eq_ignore_ascii_case(p)))
}

/// Copies the picture `source` into the attachments of a document in `dir`, and returns the path to write
/// in the document. A file already in the document's folder stays where it is.
pub fn attach_file(dir: &Path, source: &Path) -> io::Result<String> {
    if !is_picture(source) {
        return Err(invalid("not a picture file"));
    }
    let real = fs::canonicalize(source)?;
    let info = fs::metadata(&real)?;
    if !info.is_file() {
        return Err(invalid("not a file"));
    }
    if let Ok(inside) = real.strip_prefix(fs::canonicalize(dir)?)
        && let Some(path) = relative(inside)
    {
        return Ok(path);
    }
    if info.len() > MAX_FILE {
        return Err(invalid("the file is too large"));
    }
    let name = source.file_name().map(|n| n.to_string_lossy());
    attach_bytes(dir, name.as_deref().unwrap_or_default(), &fs::read(&real)?)
}

/// Writes `bytes` into the attachments of a document in `dir`, named `name` when that is free and
/// `name 2`… otherwise, and returns the path to write in the document. An attachment of the same type
/// that already holds exactly these bytes is used instead.
pub fn attach_bytes(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<String> {
    let folder = dir.join(FOLDER);
    fs::create_dir_all(&folder)?;
    // A link in place of the folder could lead anywhere.
    if fs::canonicalize(&folder)? != fs::canonicalize(dir)?.join(FOLDER) {
        return Err(invalid(
            "the attachments folder leads out of the document's folder",
        ));
    }
    let (stem, ext) = clean_name(name);
    if let Some(same) = same_content(&folder, &ext, bytes)? {
        return Ok(format!("{FOLDER}/{same}"));
    }
    let (tmp_path, tmp) = create_temp(&folder, &format!("{stem}{ext}"), false)?;
    drop(tmp);
    let placed = write_atomic(&tmp_path, bytes).and_then(|()| {
        for n in 1..100_000u32 {
            let name = match n {
                1 => format!("{stem}{ext}"),
                n => format!("{stem} {n}{ext}"),
            };
            if put(&tmp_path, &folder.join(&name))? {
                sync_dir(&folder)?;
                return Ok(format!("{FOLDER}/{name}"));
            }
        }
        Err(io::Error::new(io::ErrorKind::AlreadyExists, "no free name"))
    });
    // Still there when it was linked into place, or after an error.
    let _ = fs::remove_file(&tmp_path);
    placed
}

/// Gives the finished file `tmp` the name `target`, unless something has it: then `false`. The check and
/// the naming are one step, so a file another program writes at that moment is not replaced.
fn put(tmp: &Path, target: &Path) -> io::Result<bool> {
    match fs::hard_link(tmp, target) {
        Ok(()) => return Ok(true),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
        // No hard links here (FAT, some network folders): claim the name with an empty file, which the
        // rename replaces.
        Err(_) => {}
    }
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)
    {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
        Err(e) => return Err(e),
    }
    match fs::rename(tmp, target) {
        Ok(()) => Ok(true),
        Err(e) => {
            let _ = fs::remove_file(target);
            Err(e)
        }
    }
}

/// The attachment with this extension holding exactly `bytes`.
fn same_content(folder: &Path, ext: &str, bytes: &[u8]) -> io::Result<Option<String>> {
    let mut found: Vec<String> = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        // Of the entry itself: links are not followed.
        let Ok(info) = entry.metadata() else { continue };
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if info.is_file()
            && info.len() == bytes.len() as u64
            && !name.starts_with('.')
            && name.to_lowercase().ends_with(&ext.to_lowercase())
            && fs::read(entry.path()).is_ok_and(|b| b == bytes)
        {
            found.push(name);
        }
    }
    found.sort();
    Ok(found.into_iter().next())
}

/// A file name's stem and extension (with its dot), without what some system or Markdown reader can't take
/// in a name. Folders in it are dropped.
fn clean_name(name: &str) -> (String, String) {
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let path = Path::new(name);
    let clean = |s: &str| -> String {
        let s: String = s
            .chars()
            .map(|c| match c {
                '<' | '>' | ':' | '"' | '|' | '?' | '*' | '%' | '#' => '-',
                c if c.is_control() => '-',
                c => c,
            })
            .collect();
        let s = s.trim_matches([' ', '.']);
        // In bytes too: most systems limit names to 255.
        let end = s.char_indices().take(100).map(|(i, c)| i + c.len_utf8());
        s[..end.take_while(|e| *e <= 200).last().unwrap_or(0)].to_owned()
    };
    let part = |s: Option<&std::ffi::OsStr>| clean(&s.unwrap_or_default().to_string_lossy());
    let (stem, ext) = (part(path.file_stem()), part(path.extension()));
    (
        if stem.is_empty() {
            "image".to_owned()
        } else {
            stem
        },
        if ext.is_empty() {
            String::new()
        } else {
            format!(".{ext}")
        },
    )
}

/// A relative path with `/` between its parts, whatever the system; `None` when it isn't text.
fn relative(path: &Path) -> Option<String> {
    let mut parts = Vec::new();
    for c in path.components() {
        let Component::Normal(p) = c else {
            return None;
        };
        // A `%` in a path in a document starts an escape.
        parts.push(p.to_str()?.replace('%', "%25"));
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// The file a document in `dir` means by `dest`: a path relative to its folder, or an absolute one. `None`
/// when it leads out of both the document's folder and `library` (see [`outside`]). Nothing is read.
pub fn locate(dir: &Path, library: Option<&Path>, dest: &str) -> Option<PathBuf> {
    let path = outside(dir, dest)?;
    let inside = |root: &Path| path.starts_with(root) && path != root;
    (inside(dir) || library.is_some_and(inside)).then_some(path)
}

/// Like [`locate`], wherever the path leads: for a file the user asks to see all the same.
pub fn outside(dir: &Path, dest: &str) -> Option<PathBuf> {
    if dest.is_empty() {
        return None;
    }
    let mut out = PathBuf::new();
    for c in dir.join(decoded(dest)).components() {
        match c {
            Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            Component::CurDir => {}
            c => out.push(c),
        }
    }
    Some(out)
}

/// A path as written in a document, with its `%20`s read.
fn decoded(dest: &str) -> String {
    let hex = |b: Option<&u8>| b.and_then(|b| char::from(*b).to_digit(16));
    let bytes = dest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'%'
            && let (Some(h), Some(l)) = (hex(bytes.get(i + 1)), hex(bytes.get(i + 2)))
            && let Ok(c) = u8::try_from(h * 16 + l)
        {
            out.push(c);
            i += 3;
        } else {
            out.push(b);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| dest.to_owned())
}

fn invalid(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why)
}
