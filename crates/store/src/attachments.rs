//! A document's attachments: pictures pasted into it, saved in an `attachments/` folder next to it and
//! referenced by a relative path (design §4.3). This folder is the only thing Feuillet writes next to a
//! document besides the document itself (CLAUDE.md, rule 23).

use std::fs;
use std::io;
use std::path::Path;

use crate::save::write_atomic;

/// The folder, next to the document, that holds its attachments.
pub const FOLDER: &str = "attachments";

/// Saves `bytes` as an attachment of the document at `doc`, with the extension `ext` (`png`), and
/// returns the path to write in the document (`attachments/image-….png`). The name comes from the
/// content, so pasting the same picture twice uses one file; an attachment with the same name and
/// other content is never overwritten. The write is crash-safe, like a save.
pub fn save(doc: &Path, bytes: &[u8], ext: &str) -> io::Result<String> {
    let dir = doc
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .join(FOLDER);
    fs::create_dir_all(&dir)?;
    let stem = format!("image-{:012x}", fnv1a(bytes) & 0xffff_ffff_ffff);
    for n in 1..1000 {
        let name = if n == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem}-{n}.{ext}")
        };
        let path = dir.join(&name);
        match fs::read(&path) {
            Ok(existing) if existing == bytes => return Ok(format!("{FOLDER}/{name}")),
            Ok(_) => continue,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                write_atomic(&path, bytes)?;
                return Ok(format!("{FOLDER}/{name}"));
            }
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free attachment name",
    ))
}

/// FNV-1a: a hash that stays the same across Rust versions and platforms, so a picture keeps its name.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}
