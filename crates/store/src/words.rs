//! The user's own words for the spell checker: `dictionary.txt` in the config folder (PRIVACY.md), one word
//! per line, so it can be read and edited by hand.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Longer lines aren't words.
const MAX_CHARS: usize = 100;

/// Where the words are kept.
pub fn default_path() -> Option<PathBuf> {
    config().map(|d| d.join("dictionary.txt"))
}

/// Where users put Hunspell dictionaries the system doesn't have; Feuillet only reads it.
pub fn dictionaries_folder() -> Option<PathBuf> {
    config().map(|d| d.join("dictionaries"))
}

fn config() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "Feuillet").map(|d| d.config_dir().to_path_buf())
}

/// The words, in alphabetical order. A file that isn't there has none.
pub fn load(path: &Path) -> io::Result<Vec<String>> {
    let bytes = match fs::read(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        other => other?,
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut words: Vec<String> = text
        .trim_start_matches('\u{FEFF}')
        .lines()
        .map(str::trim)
        .filter(|w| !w.is_empty() && w.chars().count() <= MAX_CHARS)
        .map(str::to_owned)
        .collect();
    words.sort();
    words.dedup();
    Ok(words)
}

/// Adds a word, and returns them all. The file is read again first: another window may have added some.
pub fn add(path: &Path, word: &str) -> io::Result<Vec<String>> {
    change(path, |words| words.push(word.trim().to_owned()))
}

/// Takes a word out, and returns the others.
pub fn remove(path: &Path, word: &str) -> io::Result<Vec<String>> {
    change(path, |words| words.retain(|w| w != word))
}

fn change(path: &Path, change: impl FnOnce(&mut Vec<String>)) -> io::Result<Vec<String>> {
    // A file that can't be read is left alone: writing would lose its words.
    let mut words = load(path)?;
    change(&mut words);
    words.sort();
    words.dedup();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let text: String = words.iter().map(|w| format!("{w}\n")).collect();
    crate::save::write_atomic(path, text.as_bytes())?;
    Ok(words)
}
