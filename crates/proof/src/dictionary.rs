//! Hunspell dictionaries: where they are, which one serves a language, and reading them.

use std::collections::HashSet;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use encoding_rs::Encoding;

use crate::words::normal;

/// The largest dictionary file read; the biggest ones in use are about 10 MB.
const MAX_BYTES: u64 = 64 << 20;

/// What French (and Occitan, Catalan…) puts before a vowel with an apostrophe.
const ELISIONS: [&str; 14] = [
    "l", "d", "j", "m", "t", "s", "n", "c", "qu", "jusqu", "lorsqu", "puisqu", "quoiqu", "quelqu",
];

/// A dictionary on disk: `fr_CA.aff` and `fr_CA.dic`, named `fr_CA`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Files {
    pub name: String,
    pub aff: PathBuf,
    pub dic: PathBuf,
}

/// The folders where the system keeps Hunspell dictionaries.
pub fn system_folders() -> Vec<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
    let home = env("HOME").map(PathBuf::from);
    let mut out = Vec::new();
    if cfg!(target_os = "macos") {
        out.extend(home.map(|h| h.join("Library/Spelling")));
        out.push("/Library/Spelling".into());
        out.push("/opt/homebrew/share/hunspell".into());
        out.push("/usr/local/share/hunspell".into());
    } else if cfg!(unix) {
        let data_home = env("XDG_DATA_HOME").map(PathBuf::from);
        let data_home = data_home.or_else(|| home.map(|h| h.join(".local/share")));
        let shared = env("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        let mut roots: Vec<PathBuf> = data_home.into_iter().collect();
        roots.extend(std::env::split_paths(&shared));
        roots.push("/usr/share".into());
        for root in roots.iter().filter(|r| r.is_absolute()) {
            for sub in ["hunspell", "myspell/dicts", "myspell"] {
                let folder = root.join(sub);
                if !out.contains(&folder) {
                    out.push(folder);
                }
            }
        }
    }
    out
}

/// The language of the user's session (`fr-FR`): what the environment says, else, on Windows and macOS, the
/// system's own setting (apps started from the desktop have no such variable there).
pub fn system_language() -> Option<String> {
    session_language().or_else(|| {
        let elsewhere = cfg!(any(windows, target_os = "macos"));
        elsewhere.then(sys_locale::get_locale).flatten()
    })
}

fn session_language() -> Option<String> {
    let set = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))?;
    let tag = set.split(['.', '@']).next()?.replace('_', "-");
    (!matches!(tag.as_str(), "" | "C" | "POSIX")).then_some(tag)
}

/// The dictionaries in `folders`, by name. The first folder that has a name wins, and a dictionary that is
/// another one under a second name (`fr_BE` is often a link to `fr`) is left out.
pub fn installed(folders: &[PathBuf]) -> Vec<Files> {
    let mut all = list(folders);
    // Shortest name first: `fr` stands for its links.
    all.sort_by(|a, b| (a.name.len(), &a.name).cmp(&(b.name.len(), &b.name)));
    let mut seen = HashSet::new();
    all.retain(|f| seen.insert(fs::canonicalize(&f.dic).unwrap_or_else(|_| f.dic.clone())));
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

fn list(folders: &[PathBuf]) -> Vec<Files> {
    let mut out: Vec<Files> = Vec::new();
    for entry in folders
        .iter()
        .filter_map(|f| fs::read_dir(f).ok())
        .flatten()
        .flatten()
    {
        let dic = entry.path();
        if dic.extension().is_none_or(|e| e != "dic") {
            continue;
        }
        let Some(name) = dic.file_stem().and_then(|n| n.to_str()) else {
            continue;
        };
        let aff = dic.with_extension("aff");
        // `hyph_fr.dic` holds hyphenation patterns.
        if name.starts_with("hyph_") || out.iter().any(|f| f.name == name) || !aff.is_file() {
            continue;
        }
        let name = name.to_owned();
        out.push(Files { name, aff, dic });
    }
    out
}

/// The dictionary for a language tag (`fr`, `en-GB`): the region's own, then the language's, then another
/// region's. English and Portuguese are spelled differently from region to region, so there a region
/// only gets a dictionary that spells the same way.
pub fn find(folders: &[PathBuf], tag: &str) -> Option<Files> {
    let tag = tag.trim().to_ascii_lowercase().replace('_', "-");
    let (language, region) = split(&tag);
    if language.is_empty() {
        return None;
    }
    let mut all = list(folders);
    all.retain(|f| split(&key(&f.name)).0 == language);
    let rank = |f: &Files| -> Option<u8> {
        let name = key(&f.name);
        let theirs = split(&name).1;
        if name == tag {
            return Some(0);
        }
        // Another script is another way of writing (`sr-Latn` and `sr`).
        if script(&name) != script(&tag) {
            return None;
        }
        let same = match (language, region) {
            ("en", None) => "us",
            ("en", Some(r)) if r != "us" => "gb",
            ("pt", Some(r)) if r != "br" => "pt",
            (l, None) => l,
            (_, Some(r)) => r,
        };
        match theirs {
            t if t.is_some() && t == region => Some(1),
            None => Some(2),
            Some(t) if t == same => Some(3),
            Some(_) if matches!(language, "en" | "pt") && region.is_some() => None,
            Some(_) => Some(4),
        }
    };
    all.into_iter()
        .filter_map(|f| Some((rank(&f)?, f)))
        .min_by(|(a, f), (b, g)| (a, &f.name).cmp(&(b, &g.name)))
        .map(|(_, f)| f)
}

fn key(name: &str) -> String {
    name.to_ascii_lowercase().replace('_', "-")
}

/// The language and the region of a lower-case tag.
fn split(tag: &str) -> (&str, Option<&str>) {
    let mut parts = tag.split('-');
    let language = parts.next().unwrap_or_default();
    let digits = |p: &str| p.len() == 3 && p.bytes().all(|b| b.is_ascii_digit());
    (language, parts.find(|p| p.len() == 2 || digits(p)))
}

fn script(tag: &str) -> Option<&str> {
    let four = |p: &&str| p.len() == 4 && p.bytes().all(|b| b.is_ascii_alphabetic());
    tag.split('-').skip(1).find(four)
}

/// Why a dictionary that is there can't be used.
#[derive(Debug)]
pub enum LoadError {
    Io(io::Error),
    TooLarge,
    /// Its `SET` line names an encoding we don't know.
    Encoding(String),
    Format(String),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Io(e) => e.fmt(f),
            LoadError::TooLarge => f.write_str("the file is too large"),
            LoadError::Encoding(e) => write!(f, "unknown encoding {e}"),
            LoadError::Format(e) => f.write_str(e),
        }
    }
}

impl std::error::Error for LoadError {}

impl From<io::Error> for LoadError {
    fn from(e: io::Error) -> Self {
        LoadError::Io(e)
    }
}

#[derive(Debug)]
pub struct Dictionary {
    inner: spellbook::Dictionary,
}

impl Dictionary {
    pub fn open(files: &Files) -> Result<Self, LoadError> {
        let aff = read(&files.aff)?;
        let dic = read(&files.dic)?;
        let encoding = encoding(&aff)?;
        // Bytes that don't fit are replaced: `hu_HU.aff` is UTF-8 with Latin-1 names in its comments.
        let (aff, dic) = (encoding.decode(&aff).0, encoding.decode(&dic).0);
        spellbook::Dictionary::new(&aff, &dic)
            .map(|inner| Self { inner })
            .map_err(|e| LoadError::Format(e.to_string()))
    }

    pub fn is_correct(&self, word: &str) -> bool {
        self.knows(&normal(word))
    }

    fn knows(&self, word: &str) -> bool {
        self.inner.check(word)
            || elided(word).is_some_and(|rest| self.knows(rest))
            || (word.contains('-') && word.split('-').all(|p| !p.is_empty() && self.knows(p)))
    }

    /// Corrections, best first, with the kind of apostrophe `word` has. Takes up to a second for a long
    /// word in a language with many forms.
    pub fn suggest(&self, word: &str, max: usize) -> Vec<String> {
        let mut out = Vec::new();
        self.inner.suggest(&normal(word), &mut out);
        out.truncate(max);
        if word.contains('\u{2019}') {
            out.iter_mut()
                .for_each(|s| *s = s.replace('\'', "\u{2019}"));
        }
        out
    }
}

/// What follows an elision (`Inria` in `l'Inria`): dictionaries know them for their own words only.
pub(crate) fn elided(word: &str) -> Option<&str> {
    let (head, rest) = word.split_once('\'')?;
    let vowel = |c: char| "aeiouyhàâäéèêëîïôöùûüœæ".contains(c);
    let starts = rest.chars().next()?.to_lowercase().any(vowel);
    (starts && ELISIONS.contains(&head.to_lowercase().as_str())).then_some(rest)
}

fn read(path: &Path) -> Result<Vec<u8>, LoadError> {
    if fs::metadata(path)?.len() > MAX_BYTES {
        return Err(LoadError::TooLarge);
    }
    Ok(fs::read(path)?)
}

/// The encoding an `.aff` file declares for the pair; Latin-1 when it doesn't, as in Hunspell.
fn encoding(aff: &[u8]) -> Result<&'static Encoding, LoadError> {
    let aff = aff.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(aff);
    let label = aff
        .split(|b| matches!(b, b'\n' | b'\r'))
        .find_map(|l| l.strip_prefix(b"SET "))
        .map(|l| String::from_utf8_lossy(l).trim().to_owned());
    let label = label.unwrap_or_else(|| "ISO8859-1".to_owned());
    let known = label.strip_prefix("microsoft-").unwrap_or(&label);
    Encoding::for_label(known.as_bytes()).ok_or(LoadError::Encoding(label))
}
