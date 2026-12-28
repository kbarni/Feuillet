//! Crash-safe writes (CLAUDE.md, rule 9): the new content goes to a temporary file in the same folder,
//! which is flushed to disk and then renamed over the document. A crash leaves either the old file or the
//! new one, never half of one. The idea follows Opensidian's `vaultfs::write_atomic`; this version uses
//! the standard library only.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use feuillet_core::i18n::tr;

/// Writes `bytes` to `path` atomically. A symbolic link is followed, so the file it points to is
/// replaced and the link kept. The document keeps its permissions; a new one gets the default ones. A
/// document that is read-only is left as it is, though replacing it could be allowed: that depends on its
/// folder only.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write(path, bytes, false)
}

/// As [`write_atomic`], for a new file only the user can read (Unix; on Windows the user's own folders
/// already are).
pub(crate) fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write(path, bytes, true)
}

fn write(path: &Path, bytes: &[u8], private: bool) -> io::Result<()> {
    let target = match fs::canonicalize(path) {
        Ok(real) => real,
        Err(e) if e.kind() == io::ErrorKind::NotFound => path.to_path_buf(),
        Err(e) => return Err(e),
    };
    let dir = target
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = target
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a file path"))?;
    let permissions = fs::metadata(&target).ok().map(|m| m.permissions());
    if permissions.is_some() {
        // Opened as a program that writes in place would, which changes nothing.
        OpenOptions::new()
            .write(true)
            .open(&target)
            .map_err(|e| match e.kind() {
                io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
                    io::Error::new(e.kind(), tr("the file is read-only"))
                }
                _ => e,
            })?;
    }

    let (tmp_path, mut tmp) = create_temp(dir, &name.to_string_lossy(), private)?;
    let result = (|| {
        tmp.write_all(bytes)?;
        if let Some(p) = permissions {
            tmp.set_permissions(p)?;
        }
        tmp.sync_all()?;
        drop(tmp);
        fs::rename(&tmp_path, &target)?;
        sync_dir(dir)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    result
}

/// A new, hidden temporary file next to the document (`.name.feuillet-N.tmp`).
pub(crate) fn create_temp(dir: &Path, name: &str, private: bool) -> io::Result<(PathBuf, File)> {
    let pid = std::process::id();
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if private {
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    }
    #[cfg(not(unix))]
    let _ = private;
    // The longest name most systems take is 255 bytes: with what is added, a long one wouldn't fit.
    let end = (0..=name.len().min(150)).rfind(|&i| name.is_char_boundary(i));
    let name = &name[..end.unwrap_or(0)];
    for n in 0..1000u32 {
        let path = dir.join(format!(".{name}.feuillet-{pid}-{n}.tmp"));
        match options.open(&path) {
            Ok(f) => return Ok((path, f)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free temporary file name",
    ))
}

/// Flushes the folder entry, so the rename itself survives a crash (Unix; Windows has no such call).
pub(crate) fn sync_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}
