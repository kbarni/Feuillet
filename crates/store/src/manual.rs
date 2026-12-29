//! The user manual: a wiki of Markdown documents that is part of the program (`docs/sample/Manual`). It is copied
//! to the data folder when the user asks for it, and opened there as a library like any other, so its links and
//! its search work and its pages can be used to practise.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sha2::{Digest as _, Sha256};

use crate::{History, write_atomic};

/// The page to start with.
const START: &str = "Feuillet manual.md";
/// Which manual the copy was made from. Hidden, so the library doesn't show it.
const STAMP: &str = ".version";

macro_rules! files {
    ($($name:literal,)*) => {
        &[$(($name, include_bytes!(concat!("../../../docs/sample/Manual/", $name)))),*]
    };
}

/// Every file of the manual, by its path in it.
pub const FILES: &[(&str, &[u8])] = files![
    "Callouts and toggles.md",
    "Concentration and goals.md",
    "Document properties.md",
    "Feuillet manual.md",
    "Finding things.md",
    "First steps.md",
    "Formatting text.md",
    "Formulas, code and citations.md",
    "Glossary.md",
    "Import and export.md",
    "Keyboard shortcuts.md",
    "Links and wiki pages.md",
    "Mind map.md",
    "Organising the library.md",
    "Practice page.md",
    "Saving and earlier versions.md",
    "Spelling and typography.md",
    "Tables and pictures.md",
    "Terminal and command line.md",
    "Writing assistant.md",
    "Writing in blocks.md",
    "attachments/backlinks.png",
    "attachments/focus-mode.png",
    "attachments/growth.png",
    "attachments/history.png",
    "attachments/library.png",
    "attachments/link-completion.png",
    "attachments/manual-home.png",
    "attachments/palette.png",
    "attachments/properties.png",
    "attachments/search.png",
    "attachments/settings.png",
    "attachments/slash-menu.png",
    "attachments/source.png",
    "attachments/terminal.png",
    "attachments/toolbar.png",
    "references.bib",
];

/// Where the manual is copied: `Feuillet manual` in the data folder.
pub fn default_dir() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "Feuillet").map(|d| d.data_dir().join("Feuillet manual"))
}

fn stamp() -> String {
    let mut hash = Sha256::new();
    for (name, bytes) in FILES {
        hash.update((name.len() as u64).to_le_bytes());
        hash.update(name);
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    }
    let hash = hash.finalize();
    hash.iter().take(16).map(|b| format!("{b:02x}")).collect()
}

/// Copies to `dir` what isn't there, and returns the page to start with. The user's changes to the pages stay, until
/// the program comes with another manual: a changed page is then kept in the version history, if there is one,
/// before it is replaced; without a history it is left as it is.
pub fn install(dir: &Path, history: Option<&History>) -> io::Result<PathBuf> {
    let stamp = stamp();
    let kept = dir.join(STAMP);
    let is_current = fs::read_to_string(&kept).is_ok_and(|s| s.trim() == stamp);
    for (name, bytes) in FILES {
        let path = dir.join(name);
        match fs::read(&path) {
            Ok(there) if is_current || there == *bytes => continue,
            Ok(there) if crate::is_document(&path) => {
                // One that isn't text can't be kept there, so it stays.
                let (Some(h), Ok(text)) = (history, std::str::from_utf8(&there)) else {
                    continue;
                };
                h.take(&path, text, SystemTime::now())?;
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if let Some(folder) = path.parent() {
                    fs::create_dir_all(folder)?;
                }
            }
            Err(e) => return Err(e),
        }
        write_atomic(&path, bytes)?;
    }
    if !is_current {
        write_atomic(&kept, stamp.as_bytes())?;
    }
    Ok(dir.join(START))
}
