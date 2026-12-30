//! Templates: ordinary documents in the folder *Templates* at the top of the library. A document made from
//! one is a copy, in which `{{title}}`, `{{date}}` and `{{time}}` are filled in, and whose pictures and links
//! still lead to the same files. Nothing says afterwards that it came from a template.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use chrono::NaiveDateTime;
use feuillet_core::i18n::{Language, tr};
use feuillet_core::{BlockKind, Document, props};

use crate::file::{OpenFile, Saved};
use crate::library::{free_name, is_valid_name, scan};
use crate::relink;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    pub path: PathBuf,
    /// Its name, after the folders it is in inside the templates' one: `Letters/Formal`.
    pub label: String,
}

/// A document made from another.
#[derive(Debug, PartialEq, Eq)]
pub struct Made {
    pub path: PathBuf,
    /// Its pictures and links still have the addresses of the original: they couldn't be changed safely.
    pub links_left: bool,
}

/// The library's folder of templates. It may have been named in any language of the interface.
pub fn folder(root: &Path) -> Option<PathBuf> {
    let is_one = |name: &str| {
        let name = name.to_lowercase();
        let names = Language::ALL.map(|l| l.translation("Templates").unwrap_or("Templates"));
        // macOS may give an accent as a character of its own.
        let plain = name.replace("e\u{300}", "è");
        names.iter().any(|n| n.to_lowercase() == plain)
    };
    let mut found: Vec<PathBuf> = fs::read_dir(root)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| is_one(&e.file_name().to_string_lossy()))
        .map(|e| e.path())
        .collect();
    // The one in the interface's language, if there are several.
    found.sort_by_key(|p| (!p.ends_with(tr("Templates")), p.clone()));
    found.into_iter().next()
}

/// The templates of the library, in the order of its tree.
pub fn templates(root: &Path) -> Vec<Template> {
    let Some(dir) = folder(root) else {
        return Vec::new();
    };
    let docs = scan(&dir).into_iter().filter(|e| !e.is_dir);
    docs.map(|e| {
        let inside = e.path.parent().and_then(|p| p.strip_prefix(&dir).ok());
        let folders = inside.into_iter().flat_map(Path::components);
        let mut label: String = folders
            .map(|c| format!("{}/", c.as_os_str().to_string_lossy()))
            .collect();
        label.push_str(&e.name);
        Template {
            path: e.path,
            label,
        }
    })
    .collect()
}

/// Makes the document `name` at the top of the library from a template. Never replaces a file: that is an
/// `AlreadyExists` error.
pub fn create(root: &Path, template: &Path, name: &str, now: NaiveDateTime) -> io::Result<Made> {
    if !is_valid_name(name) {
        return Err(io::ErrorKind::InvalidFilename.into());
    }
    let (_, text) = OpenFile::open(template).map_err(io::Error::other)?;
    let (text, links_left) = carried(text, template.parent(), root);
    let path = root.join(format!("{name}.md"));
    write_new(&path, &fill(&text, name, now))?;
    Ok(Made { path, links_left })
}

/// Keeps `text`, that of the document `from`, as a template of the library, under a name that is free.
pub fn keep(root: &Path, from: &Path, text: String) -> io::Result<Made> {
    let dir = folder(root).unwrap_or_else(|| root.join(tr("Templates")));
    fs::create_dir_all(&dir)?;
    let (text, links_left) = carried(text, from.parent(), &dir);
    let name = from.file_stem().unwrap_or(from.as_os_str());
    let path = free_name(&dir, &name.to_string_lossy());
    write_new(&path, &text)?;
    Ok(Made { path, links_left })
}

/// Said when the library has no template.
pub fn how_to_make_one() -> &'static str {
    tr(
        "There is no template yet. Any document can be one: open it and run “Save a copy as a template”, or put it in the folder Templates of the library.",
    )
}

/// Said when a template was kept.
pub fn kept_text(made: &Made) -> String {
    let name = made.path.file_stem().unwrap_or_default().to_string_lossy();
    format!(
        "{} “{name}”. {}",
        tr("Kept in the folder of templates:"),
        tr(
            "Write {{title}}, {{date}} or {{time}} in it: they are filled in when you make a document from it."
        )
    )
}

/// Said when the addresses in a copy had to be left ([`Made::links_left`]).
pub fn links_left_text() -> &'static str {
    tr("Its pictures and links could not be changed to lead to the same files; check them.")
}

/// The text with addresses that lead to the same files from another folder, and whether they had to be left.
fn carried(text: String, from: Option<&Path>, to: &Path) -> (String, bool) {
    let new = from.map_or_else(
        || Some(text.clone()),
        |from| relink::carried(&text, from, to),
    );
    let left = new.is_none();
    (new.unwrap_or(text), left)
}

fn write_new(path: &Path, text: &str) -> io::Result<()> {
    let mut file = OpenFile::create(path)?;
    let written = match file.save(text) {
        Ok(Saved::Written | Saved::Unchanged) => return Ok(()),
        // Another program has already changed it: it isn't ours any more.
        Ok(_) => return Err(io::ErrorKind::AlreadyExists.into()),
        Err(e) => e,
    };
    // The empty file made just above.
    if fs::metadata(path).is_ok_and(|m| m.len() == 0) {
        let _ = fs::remove_file(path);
    }
    Err(written)
}

/// Fills in the title, the date (2026-12-30) and the time (14:05). Other words between braces stay.
pub fn fill(text: &str, title: &str, now: NaiveDateTime) -> String {
    let date = now.format("%Y-%m-%d").to_string();
    let time = now.format("%H:%M").to_string();
    let value = |name: &str, title: &str| match name.trim().to_ascii_lowercase().as_str() {
        "title" => Some(title.to_owned()),
        "date" => Some(date.clone()),
        "time" => Some(time.clone()),
        _ => None,
    };
    let front = feuillet_md::read(text).front_matter;
    let body = front.as_deref().and_then(|f| text.strip_prefix(f));
    let (front, body) = match (front.as_deref(), body) {
        (Some(f), Some(b)) => (f, b),
        _ => ("", text),
    };
    let mut out: String = front
        .split_inclusive('\n')
        .map(|line| fill_property(line, &|name| value(name, title)))
        .collect();
    // A name such as `_draft_` must read as it is.
    let title = feuillet_md::write(&Document::from_blocks([(
        BlockKind::Paragraph,
        title.to_owned(),
    )]));
    out.push_str(&replaced(body, &|name| value(name, title.trim_end())));
    out
}

/// A line of the properties, quoted if what is filled in makes it necessary.
fn fill_property(line: &str, value: &dyn Fn(&str) -> Option<String>) -> String {
    let whole = line.trim_end();
    let indented = whole.starts_with(char::is_whitespace);
    let start = match whole.trim_start().strip_prefix("- ") {
        Some(item) => Some(whole.len() - item.len()),
        None if indented => None,
        None => whole.find(": ").map(|i| i + 2),
    };
    let filled = replaced(whole, value);
    let (Some(start), true) = (start, filled != whole) else {
        return replaced(line, value);
    };
    let (head, old) = whole.split_at(start);
    let new = match old.trim_start().chars().next() {
        // In double quotes, a name can hold nothing that needs a backslash.
        Some('"' | '[') => replaced(old, value),
        Some('\'') => replaced(old, &|n| value(n).map(|v| v.replace('\'', "''"))),
        _ if old.contains(" #") => replaced(old, value),
        _ => props::scalar_text(replaced(old, value).trim()),
    };
    format!("{head}{new}{}", &line[whole.len()..])
}

/// The text with each `{{name}}` that has a value replaced by it.
fn replaced(text: &str, value: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find("{{") {
        out.push_str(&rest[..open]);
        rest = &rest[open..];
        let close = rest.find("}}").map(|c| c + 2);
        let found = close.and_then(|c| Some((c, value(&rest[2..c - 2])?)));
        let (used, new) = found.unwrap_or_else(|| (1, "{".to_owned()));
        out.push_str(&new);
        rest = &rest[used..];
    }
    out.push_str(rest);
    out
}
