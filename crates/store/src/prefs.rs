//! Preferences, in the config folder (PRIVACY.md): the library folder and recently opened documents. A
//! plain `key=value` text file, so it can be read and edited by hand.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const RECENT_MAX: usize = 20;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prefs {
    pub library: Option<PathBuf>,
    /// Recently opened documents, most recent first.
    pub recent: Vec<PathBuf>,
}

impl Prefs {
    /// Where preferences are kept: `prefs.txt` in the config folder.
    pub fn default_path() -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", "Feuillet").map(|d| d.config_dir().join("prefs.txt"))
    }

    /// Reads preferences; a missing or unreadable file gives the defaults.
    pub fn load(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        let mut p = Self::default();
        for line in text.lines() {
            match line.split_once('=') {
                Some(("library", v)) if !v.is_empty() => p.library = Some(PathBuf::from(v)),
                Some(("recent", v)) if !v.is_empty() && p.recent.len() < RECENT_MAX => {
                    p.recent.push(PathBuf::from(v));
                }
                _ => {}
            }
        }
        p
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut text = String::from("# Feuillet preferences\n");
        let mut line = |key: &str, p: &Path| {
            let v = p.to_string_lossy();
            // A path with a line break can't be written in this format; it is left out.
            if !v.contains(['\n', '\r']) {
                text.push_str(&format!("{key}={v}\n"));
            }
        };
        if let Some(l) = &self.library {
            line("library", l);
        }
        for r in &self.recent {
            line("recent", r);
        }
        crate::save::write_atomic(path, text.as_bytes())
    }

    /// Records that a document was opened.
    pub fn opened(&mut self, doc: &Path) {
        self.recent.retain(|p| p != doc);
        self.recent.insert(0, doc.to_path_buf());
        self.recent.truncate(RECENT_MAX);
    }
}
