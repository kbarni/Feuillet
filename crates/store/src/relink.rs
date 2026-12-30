//! Keeping links right when a document or a folder is renamed or moved: `[[links]]` by name, the addresses of
//! links and pictures, and the files named in the properties. Only those change, never another byte of a
//! file, and a file where that can't be done safely is left alone.

use std::collections::{BTreeMap, HashSet};
use std::ops::Range;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use feuillet_core::inline::{self, Token};
use feuillet_core::props::{self, Value};
use feuillet_core::{Block, BlockKind, Document, Mark};

use crate::attachments::{self, outside};
use crate::file::{OpenFile, Saved};
use crate::history::History;
use crate::index::{Doc, Index, is_attachment};
use crate::library::scan;
use crate::moves::moved_path;

/// What changes in one document, by what is written there now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Names {
    /// What stands in `[[…]]` before `#` or `|`.
    links: BTreeMap<String, String>,
    /// Addresses in `[text](…)` and `![picture](…)`.
    addresses: BTreeMap<String, String>,
    /// Files in the properties.
    files: BTreeMap<String, String>,
}

impl Names {
    fn is_empty(&self) -> bool {
        self.links.is_empty() && self.addresses.is_empty() && self.files.is_empty()
    }
}

/// The properties that name files.
const FILES: [&str; 2] = ["bibliography", "csl"];

/// The documents where something leads to `old`, a document or a folder that is now `new`, or that moved
/// with it, and what they must say instead. Paths are those after the move.
pub fn affected(index: &Index, old: &Path, new: &Path) -> Vec<(PathBuf, Names)> {
    // The documents before and after. Those that moved are read again: the index may be late.
    let mut docs: Vec<(PathBuf, Arc<Doc>)> = Vec::new();
    for d in index.docs() {
        let to = moved_path(&d.path, old, new);
        let after = if to == d.path {
            Arc::clone(d)
        } else if to.is_file() {
            Arc::new(Doc::read(&to))
        } else {
            Arc::new(d.renamed(&to))
        };
        docs.push((d.path.clone(), after));
    }
    // And those it doesn't have yet.
    let there = if new.is_dir() {
        let entries = scan(new).into_iter().filter(|e| !e.is_dir);
        entries.map(|e| e.path).collect()
    } else if new.is_file() {
        vec![new.to_path_buf()]
    } else {
        Vec::new()
    };
    let known: HashSet<PathBuf> = docs.iter().map(|(_, d)| d.path.clone()).collect();
    for path in there.into_iter().filter(|p| !known.contains(p)) {
        docs.push((moved_path(&path, new, old), Arc::new(Doc::read(&path))));
    }
    let all = docs.iter().map(|(_, d)| Arc::clone(d)).collect();
    let after = Index::new(index.root(), all, index.complete);

    let mut out = Vec::new();
    for (was, d) in &docs {
        let mut names = Names::default();
        let place = Place {
            from: was.parent().unwrap_or(was),
            to: d.path.parent().unwrap_or(&d.path),
            moved: &|p| moved_path(p, old, new),
        };
        for l in d.links.iter().filter(|l| !l.to.target.is_empty()) {
            let target = &l.to.target;
            let name = if is_attachment(target) {
                l.to.embed.then(|| place.embed(target)).flatten()
            } else if let Some(to) = index.resolve(target, Some(was)) {
                let to = moved_path(&to.path, old, new);
                // The same words may still lead there (a change of case).
                let still = after.resolve(target, Some(&d.path));
                still
                    .is_none_or(|t| t.path != to)
                    .then(|| after.link_name(&to, Some(&d.path)))
                    .flatten()
            } else {
                None
            };
            if let Some(name) = name {
                names.links.insert(target.clone(), name);
            }
        }
        for a in &d.addresses {
            if let Some(new) = place.address(a) {
                names.addresses.insert(a.clone(), new);
            }
        }
        for f in &d.files {
            // A path as it is, without escapes.
            if let Some(new) = place.file(&f.replace('%', "%25")) {
                names.files.insert(f.clone(), new);
            }
        }
        if !names.is_empty() {
            out.push((d.path.clone(), names));
        }
    }
    out
}

/// The text of a document of the folder `from`, copied to the folder `to`: its pictures, its links to files and
/// the files in its properties are still those of the original. `None` when it can't be done safely.
pub fn carried(text: &str, from: &Path, to: &Path) -> Option<String> {
    let doc = Doc::of(from, &feuillet_md::read(text));
    let place = Place {
        from,
        to,
        moved: &|p| p.to_path_buf(),
    };
    let embeds = doc.links.iter().map(|l| &l.to);
    let embeds = embeds.filter(|w| w.embed && is_attachment(&w.target));
    let names = Names {
        links: embeds
            .filter_map(|w| Some((w.target.clone(), place.embed(&w.target)?)))
            .collect(),
        addresses: doc
            .addresses
            .iter()
            .filter_map(|a| Some((a.clone(), place.address(a)?)))
            .collect(),
        files: doc
            .files
            .iter()
            .filter_map(|f| Some((f.clone(), place.file(&f.replace('%', "%25"))?)))
            .collect(),
    };
    if names.is_empty() {
        return Some(text.to_owned());
    }
    relink(text, &names)
}

/// How many documents outside `folder` link to a document in it, or use one of its files.
pub fn users(index: &Index, folder: &Path) -> usize {
    let inside = |p: &Path| p.starts_with(folder);
    let uses = |d: &&Arc<Doc>| {
        let dir = d.path.parent().unwrap_or(&d.path);
        let leads = |a: &String| outside(dir, a).is_some_and(|p| inside(&p));
        d.links.iter().any(|l| {
            let to = index.resolve(&l.to.target, Some(&d.path));
            !l.to.target.is_empty() && to.is_some_and(|t| inside(&t.path))
        }) || d.addresses.iter().any(leads)
            || d.files.iter().any(leads)
    };
    let others = index.docs().iter().filter(|d| !inside(&d.path));
    others.filter(uses).count()
}

/// The folder of a document before and after, and where files are now.
struct Place<'a> {
    from: &'a Path,
    to: &'a Path,
    moved: &'a dyn Fn(&Path) -> PathBuf,
}

impl Place<'_> {
    /// The path that leads from the new folder to the file that `dest` named; `None` when `dest` still
    /// does, or named no file.
    fn file(&self, dest: &str) -> Option<String> {
        let file = (self.moved)(&outside(self.from, dest)?);
        if !file.exists() || outside(self.to, dest).as_ref() == Some(&file) {
            return None;
        }
        between(self.to, &file)
    }

    fn address(&self, dest: &str) -> Option<String> {
        let whole = outside(self.from, dest).is_some_and(|p| (self.moved)(&p).exists());
        let (path, rest) = match dest.find('#') {
            Some(i) if !whole => dest.split_at(i),
            _ => (dest, ""),
        };
        Some(format!("{}{rest}", escaped(&self.file(path)?)))
    }

    /// `![[picture.png]]` is looked for in the document's folder, then in its attachments.
    fn embed(&self, name: &str) -> Option<String> {
        let places = |dir: &Path| {
            let name = name.replace('%', "%25");
            let kept = format!("{}/{name}", attachments::FOLDER);
            [outside(dir, &name), outside(dir, &kept)]
        };
        let was = places(self.from).into_iter().flatten();
        let file = was.map(|p| (self.moved)(&p)).find(|p| p.exists())?;
        let now = places(self.to).into_iter().flatten().find(|p| p.exists());
        if now.as_ref() == Some(&file) {
            return None;
        }
        between(self.to, &file).filter(|p| !p.contains(ENDS) && !p.contains('['))
    }
}

/// The relative path from the folder `dir` to `file`, with `/` on every system.
pub fn between(dir: &Path, file: &Path) -> Option<String> {
    let shared = dir.components().zip(file.components());
    let shared = shared.take_while(|(a, b)| a == b).count();
    if shared == 0 {
        return None;
    }
    let mut parts = vec![".."; dir.components().count() - shared];
    for c in file.components().skip(shared) {
        let Component::Normal(name) = c else {
            return None;
        };
        parts.push(name.to_str()?);
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// A path as an address in Markdown, wherever it stands.
fn escaped(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for c in path.chars() {
        if c.is_ascii() && (c.is_ascii_control() || " %#?()<>[]|\\\"'&`".contains(c)) {
            out.push_str(&format!("%{:02X}", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

/// Whether an address can be a file's, rather than one on the web or a place in the document.
fn may_be_file(dest: &str) -> bool {
    let scheme = dest.split(['/', '#', '?']).next().unwrap_or_default();
    !dest.is_empty()
        && !dest.starts_with(['#', '?'])
        && !dest.starts_with("//")
        && !scheme.contains(':')
}

/// The files the properties name.
pub(crate) fn files(front_matter: Option<&str>) -> Vec<String> {
    let named = props::properties(front_matter);
    let named = named
        .into_iter()
        .filter(|p| FILES.contains(&p.key.as_str()));
    named
        .flat_map(|p| match p.value {
            Value::Text(t) => vec![t.trim().to_owned()],
            Value::List(l) => l,
            Value::Complex => Vec::new(),
        })
        .filter(|f| may_be_file(f))
        .collect()
}

/// The addresses in a document that may be files.
pub(crate) fn addresses(doc: &Document) -> Vec<String> {
    let mut out = Vec::new();
    for b in doc.blocks() {
        if let BlockKind::Image { url, .. } = &b.kind {
            out.push(url.clone());
        }
        out.extend(links_of(b).map(str::to_owned));
        out.extend(in_source(b).into_iter().map(|r| plain(&b.text[r])));
    }
    out.retain(|a| may_be_file(a));
    out.sort();
    out.dedup();
    out
}

fn links_of(b: &Block) -> impl Iterator<Item = &str> {
    b.spans.iter().filter_map(|s| match &s.mark {
        Mark::Link(url) => Some(url.as_str()),
        _ => None,
    })
}

/// The addresses in what a block keeps as Markdown: pictures in the text, links with a title…
fn in_source(b: &Block) -> Vec<Range<usize>> {
    if b.kind != BlockKind::Raw && b.kind.is_source() {
        return Vec::new();
    }
    let byte = |n| feuillet_core::text::byte_of(&b.text, n);
    let raw: Vec<Range<usize>> = b
        .spans
        .iter()
        .filter(|s| s.mark == Mark::Raw)
        .map(|s| byte(s.start)..byte(s.end))
        .collect();
    let mut found = destinations(&b.text);
    found.retain(|d| {
        b.kind == BlockKind::Raw || raw.iter().any(|r| r.start <= d.start && d.end <= r.end)
    });
    found
}

/// Where addresses stand in Markdown: `](address`, and `[label]: address` at the start of a line.
fn destinations(text: &str) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = text
        .match_indices("](")
        .filter_map(|(i, _)| destination(text, i + 2))
        .collect();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let label = line.trim_start_matches([' ', '>']);
        if label.starts_with('[')
            && !label.starts_with("[^")
            && let Some(i) = label.find("]:")
        {
            out.extend(destination(text, at + line.len() - label.len() + i + 2));
        }
        at += line.len();
    }
    out.sort_by_key(|r| r.start);
    out.dedup();
    out
}

fn destination(text: &str, from: usize) -> Option<Range<usize>> {
    let rest = &text[from..];
    let from = from + rest.len() - rest.trim_start().len();
    let rest = &text[from..];
    if let Some(inner) = rest.strip_prefix('<') {
        let end = inner.find(['>', '\n']).filter(|e| *e > 0)?;
        return Some(from + 1..from + 1 + end);
    }
    let (mut depth, mut escape) = (0, false);
    let end = rest.char_indices().find(|(_, c)| {
        if std::mem::take(&mut escape) {
            return false;
        }
        match c {
            '\\' => escape = true,
            '(' => depth += 1,
            ')' if depth == 0 => return true,
            ')' => depth -= 1,
            c => return c.is_whitespace(),
        }
        false
    });
    let end = end.map_or(rest.len(), |(i, _)| i);
    (end > 0).then_some(from..from + end)
}

/// An address without the backslashes that Markdown needs.
fn plain(address: &str) -> String {
    let mut out = String::with_capacity(address.len());
    let mut chars = address.chars().peekable();
    while let Some(c) = chars.next() {
        match chars.peek() {
            Some(next) if c == '\\' && next.is_ascii_punctuation() => {}
            _ => out.push(c),
        }
    }
    out
}

/// The characters that end the target of a link; `\` comes before `|` in a table.
const ENDS: [char; 4] = ['#', '|', ']', '\\'];

/// Makes the changes of `names` in a file, keeping a version of it first. False when it can't be done.
pub fn apply(path: &Path, names: &Names, history: Option<&History>) -> bool {
    let Ok((mut file, text)) = OpenFile::open(path) else {
        return false;
    };
    let Some(new) = relink(&text, names) else {
        return false;
    };
    if let Some(h) = history
        && h.take(path, &text, SystemTime::now()).is_err()
    {
        return false;
    }
    matches!(file.save(&new), Ok(Saved::Written | Saved::Unchanged))
}

/// The front matter with the new files in its properties.
fn with_files(front_matter: &str, names: &Names) -> Option<String> {
    let mut out = front_matter.to_owned();
    let new = |f: &String| names.files.get(f.trim()).unwrap_or(f).clone();
    for p in props::properties(Some(front_matter)) {
        if !FILES.contains(&p.key.as_str()) {
            continue;
        }
        let value = match &p.value {
            Value::Text(t) => Value::Text(new(t)),
            Value::List(l) => Value::List(l.iter().map(new).collect()),
            Value::Complex => continue,
        };
        if value != p.value {
            out = props::set(Some(&out), &p.key, &value).ok()??;
        }
    }
    Some(out)
}

/// Changes in `text` what `names` has. `None` when it can't be done without touching something else (the
/// same words in a code block, say).
pub fn relink(text: &str, names: &Names) -> Option<String> {
    let old = feuillet_md::read(text);
    let (mut front, mut body) = (None, text);
    if !names.files.is_empty() {
        let was = old.front_matter.as_deref()?;
        body = text.strip_prefix(was)?;
        front = Some(with_files(was, names)?);
    }

    let mut edits: Vec<(Range<usize>, &str)> = Vec::new();
    for (i, _) in body.match_indices("[[") {
        let from = i + 2;
        let Some(len) = body[from..].find(ENDS) else {
            break;
        };
        let target = from..from + len;
        if let Some(new) = names.links.get(body[target.clone()].trim()) {
            edits.push((target, new));
        }
    }
    if !names.addresses.is_empty() {
        for r in destinations(body) {
            if let Some(new) = names.addresses.get(&plain(&body[r.clone()])) {
                edits.push((r, new));
            }
        }
    }
    let mut out = front.clone().unwrap_or_default();
    out.push_str(&edited(body, edits)?);

    // The result must read as the same document, but for these links.
    let new = feuillet_md::read(&out);
    let same_front = match &front {
        Some(f) => new.front_matter.as_ref() == Some(f),
        None => new.front_matter == old.front_matter,
    };
    let wanted: Option<Vec<Read>> = old.blocks().iter().map(|b| renamed(b, names)).collect();
    let got: Vec<Read> = new.blocks().iter().map(Read::of).collect();
    (same_front && wanted? == got).then_some(out)
}

fn edited(text: &str, mut edits: Vec<(Range<usize>, &str)>) -> Option<String> {
    edits.sort_by_key(|(r, _)| r.start);
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (r, new) in edits {
        out.push_str(text.get(at..r.start)?);
        out.push_str(new);
        at = r.end;
    }
    out.push_str(&text[at..]);
    Some(out)
}

/// What a block says.
#[derive(Debug, PartialEq)]
struct Read {
    kind: BlockKind,
    text: String,
    links: Vec<String>,
}

impl Read {
    fn of(b: &Block) -> Read {
        Read {
            kind: b.kind.clone(),
            text: b.text.clone(),
            links: links_of(b).map(str::to_owned).collect(),
        }
    }
}

/// A block with the new names in its links.
fn renamed(b: &Block, names: &Names) -> Option<Read> {
    let new = |a: &str| names.addresses.get(a).map_or(a, String::as_str).to_owned();
    let mut read = Read::of(b);
    if let BlockKind::Image { url, .. } = &mut read.kind {
        *url = new(url);
    }
    for l in &mut read.links {
        *l = new(l);
    }
    let byte = |n| feuillet_core::text::byte_of(&b.text, n);
    let mut edits: Vec<(Range<usize>, &str)> = Vec::new();
    for f in inline::tokens(b) {
        let Token::Wiki(w) = &f.token else { continue };
        let Some(name) = names.links.get(&w.target) else {
            continue;
        };
        let link = byte(f.start)..byte(f.end);
        let from = link.start + b.text[link.clone()].find("[[")? + 2;
        let len = b.text[from..link.end].find(ENDS)?;
        edits.push((from..from + len, name));
    }
    for r in in_source(b) {
        if let Some(new) = names.addresses.get(&plain(&b.text[r.clone()])) {
            edits.push((r, new));
        }
    }
    read.text = edited(&b.text, edits)?;
    Some(read)
}
