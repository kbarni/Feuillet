//! Version history: earlier versions of the user's documents, kept as plain Markdown files in Feuillet's
//! data folder (PRIVACY.md), never next to the documents. Each document has a folder there, named after a
//! hash of its path; `path.txt` in it says which document it is. A version is a file named after the time
//! it was taken, in milliseconds since 1970. Anything else in the folder is left alone.
//!
//! The caller says when to take a version and passes the time in, so thinning can be tested. Only the user
//! can read the folder and the files (Unix permissions 0700 and 0600).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sha2::{Digest as _, Sha256};

use crate::save::write_private;

const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;
const WEEK: u64 = 7 * DAY;
/// Everything is kept this long, then one version an hour, a day and a week.
const KEEP_ALL: u64 = DAY;
const KEEP_HOURLY: u64 = WEEK;
const KEEP_DAILY: u64 = 91 * DAY;
/// The most one document's versions can take, in bytes; the oldest go first.
const MAX_SIZE: u64 = 50 * 1024 * 1024;

/// The end of the year 9999, in milliseconds: a larger number isn't a time.
const LATEST: u64 = 253_402_300_799_999;

const PATH_FILE: &str = "path.txt";
const EXTENSION: &str = "md";

/// An earlier version of a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Version {
    /// When it was taken, in milliseconds since 1970: also its file name.
    millis: u64,
    size: u64,
}

impl Version {
    pub fn time(&self) -> SystemTime {
        UNIX_EPOCH + Duration::from_millis(self.millis)
    }

    /// The same, in milliseconds since 1970.
    pub fn millis(&self) -> i64 {
        i64::try_from(self.millis).unwrap_or(i64::MAX)
    }

    fn file(&self) -> String {
        format!("{}.{EXTENSION}", self.millis)
    }

    fn of(entry: &fs::DirEntry) -> Option<Self> {
        let name = entry.file_name();
        let digits = name.to_str()?.strip_suffix(".md")?;
        // Only names Feuillet writes: "007.md" or "+7.md" are not ours.
        let millis: u64 = digits.parse().ok()?;
        let meta = entry.metadata().ok()?;
        let v = Self {
            millis,
            size: meta.len(),
        };
        (meta.is_file() && millis <= LATEST && name.to_str() == Some(&v.file())).then_some(v)
    }
}

/// The version history of every document, in one folder.
#[derive(Clone, Debug)]
pub struct History {
    root: PathBuf,
}

impl History {
    /// Where the history is kept: `history` in the data folder.
    pub fn default_dir() -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", "Feuillet").map(|d| d.data_dir().join("history"))
    }

    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// The folder of a document's versions. The document is known by its real path, so a symbolic link and
    /// the file it points to share one history. It doesn't have to exist (any more).
    pub fn folder(&self, doc: &Path) -> PathBuf {
        let hash = Sha256::digest(real_path(doc).as_os_str().as_encoded_bytes());
        // Half the hash is plenty, and keeps paths short for Windows.
        let name: String = hash.iter().take(16).map(|b| format!("{b:02x}")).collect();
        self.root.join(name)
    }

    /// The versions of a document, newest first. No folder means no versions.
    pub fn versions(&self, doc: &Path) -> io::Result<Vec<Version>> {
        list(&self.folder(doc))
    }

    /// The text of a version.
    pub fn read(&self, doc: &Path, version: &Version) -> Result<String, crate::ReadError> {
        crate::file::read_text(&self.folder(doc).join(version.file()))
    }

    /// Keeps `text` as the version of `now`, unless the last version is the same or there is nothing to
    /// keep (an empty document with no history). Then removes the versions that thinning says.
    pub fn take(&self, doc: &Path, text: &str, now: SystemTime) -> io::Result<Option<Version>> {
        let dir = self.folder(doc);
        let versions = list(&dir)?;
        match versions.first() {
            // A last version that can't be read counts as different.
            Some(v) => {
                if v.size == text.len() as u64
                    && fs::read(dir.join(v.file())).is_ok_and(|b| b == text.as_bytes())
                {
                    return Ok(None);
                }
            }
            None if text.is_empty() => return Ok(None),
            None => {}
        }
        create_private_dir(&self.root)?;
        create_private_dir(&dir)?;
        let named = dir.join(PATH_FILE);
        if !named.exists() {
            let path = real_path(doc);
            write_private(&named, format!("{}\n", path.to_string_lossy()).as_bytes())?;
        }
        let mut version = Version {
            millis: millis(now),
            size: text.len() as u64,
        };
        while dir.join(version.file()).exists() {
            version.millis += 1;
        }
        write_private(&dir.join(version.file()), text.as_bytes())?;
        self.thin(&dir, version, now);
        Ok(Some(version))
    }

    /// Brings the versions kept in `from` (the document's [`folder`](Self::folder) before it was renamed) to
    /// the document under its new name `doc`, next to those of an earlier document of that name.
    pub fn moved(&self, from: &Path, doc: &Path) -> io::Result<()> {
        let to = self.folder(doc);
        if to == from || !from.exists() {
            return Ok(());
        }
        if to.exists() {
            for v in list(from)? {
                let target = to.join(v.file());
                if !target.exists() {
                    fs::rename(from.join(v.file()), target)?;
                }
            }
            return fs::remove_dir_all(from);
        }
        fs::rename(from, &to)?;
        let path = real_path(doc);
        write_private(
            &to.join(PATH_FILE),
            format!("{}\n", path.to_string_lossy()).as_bytes(),
        )
    }

    /// Deletes every version of a document.
    pub fn delete(&self, doc: &Path) -> io::Result<()> {
        match fs::remove_dir_all(self.folder(doc)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Removes the versions that are no longer worth keeping, never `last`. What can't be removed now is
    /// tried again next time.
    fn thin(&self, dir: &Path, last: Version, now: SystemTime) {
        let Ok(versions) = list(dir) else { return };
        for v in unneeded(&versions, now, MAX_SIZE) {
            if v != last {
                let _ = fs::remove_file(dir.join(v.file()));
            }
        }
        remove_leftovers(dir, now);
    }
}

/// The versions to remove, out of `versions` (newest first): everything is kept for a day, then the last one
/// of each hour for a week, of each day for three months, and of each week after. If what is left is larger
/// than `max_size`, the oldest go too; the newest always stays.
pub fn unneeded(versions: &[Version], now: SystemTime, max_size: u64) -> Vec<Version> {
    let now = millis(now) / 1000;
    let mut out = Vec::new();
    let mut size = 0;
    let mut slot = None;
    for (i, v) in versions.iter().enumerate() {
        let time = v.millis / 1000;
        // Hours, days and weeks of the UTC clock: any fixed grid will do.
        let step = match now.saturating_sub(time) {
            age if age < KEEP_ALL => None,
            age if age < KEEP_HOURLY => Some(HOUR),
            age if age < KEEP_DAILY => Some(DAY),
            _ => Some(WEEK),
        };
        let this = step.map(|s| (s, time / s));
        let crowded = this.is_some() && this == slot;
        if i > 0 && crowded {
            out.push(*v);
            continue;
        }
        slot = this;
        size += v.size;
        if i > 0 && size > max_size {
            out.push(*v);
        }
    }
    out
}

fn millis(time: SystemTime) -> u64 {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}

/// The document's path without symbolic links; for a file that is gone, its folder's.
fn real_path(doc: &Path) -> PathBuf {
    if let Ok(p) = fs::canonicalize(doc) {
        return p;
    }
    let folder = doc.parent().and_then(|d| fs::canonicalize(d).ok());
    match (folder, doc.file_name()) {
        (Some(d), Some(name)) => d.join(name),
        _ => doc.to_path_buf(),
    }
}

fn list(dir: &Path) -> io::Result<Vec<Version>> {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut out: Vec<Version> = entries.flatten().filter_map(|e| Version::of(&e)).collect();
    out.sort_by(|a, b| b.cmp(a));
    Ok(out)
}

/// Creates a folder (and those above it) that only the user can open, or makes an existing one so.
pub(crate) fn create_private_dir(dir: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
        builder.mode(0o700).create(dir)?;
        if fs::metadata(dir)?.permissions().mode() & 0o077 != 0 {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
        }
        Ok(())
    }
    #[cfg(not(unix))]
    builder.create(dir)
}

/// Removes temporary files a crash left behind. A recent one may be another window's write in progress.
fn remove_leftovers(dir: &Path, now: SystemTime) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name();
        let name = name.to_string_lossy();
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| now.duration_since(t).is_ok_and(|age| age.as_secs() > HOUR));
        if old && name.starts_with('.') && name.contains(".feuillet-") && name.ends_with(".tmp") {
            let _ = fs::remove_file(e.path());
        }
    }
}
