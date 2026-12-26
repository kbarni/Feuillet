//! The words written today, for the daily goal: `today.txt` in the cache folder (PRIVACY.md). It holds one
//! day and one number, shared by the windows and the terminal version, and is only written while there is a
//! goal. The goal itself is a preference.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use chrono::NaiveDate;

/// The words written on one day.
#[derive(Debug, Default)]
pub struct Daily {
    /// Where the count is kept; `None` keeps it in memory only.
    path: Option<PathBuf>,
    count: Option<(NaiveDate, usize)>,
}

impl Daily {
    pub fn new(path: PathBuf) -> Self {
        let count = read(&path);
        Self {
            path: Some(path),
            count,
        }
    }

    pub fn default_path() -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", "Feuillet").map(|d| d.cache_dir().join("today.txt"))
    }

    /// The words written on `day`.
    pub fn words(&self, day: NaiveDate) -> usize {
        self.count.filter(|(d, _)| *d == day).map_or(0, |(_, n)| n)
    }

    /// Counts words added on `day`, or taken out when negative; there are never fewer than none. The file is
    /// read again first: another window may have counted some.
    pub fn add(&mut self, day: NaiveDate, words: isize) -> io::Result<()> {
        if words == 0 {
            return Ok(());
        }
        if let Some(kept) = self.path.as_deref().and_then(read) {
            self.count = Some(kept);
        }
        let n = self.words(day).saturating_add_signed(words);
        self.count = Some((day, n));
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        crate::save::write_atomic(path, format!("{day} {n}\n").as_bytes())
    }
}

/// The day and its count; `None` without a file that can be read.
fn read(path: &Path) -> Option<(NaiveDate, usize)> {
    let text = fs::read_to_string(path).ok()?;
    let (day, words) = text.trim().split_once(' ')?;
    Some((day.parse().ok()?, words.parse().ok()?))
}
