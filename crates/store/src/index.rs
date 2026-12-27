//! The index of the library: for each document its title, headings, named blocks, wiki links and text, to
//! resolve links, list backlinks and search. It is kept in memory only and never written to disk.
//!
//! An [`Index`] is a snapshot that never changes, so the UI and a search running in a thread can share it.
//! The [`Indexer`]'s thread reads the files and makes a new snapshot when something changed. Whether a
//! file changed is told by its modification time and size, as in [`crate::file`].

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::SystemTime;

use feuillet_core::Document;
use feuillet_core::anchors::{self, Anchor};
use feuillet_core::find::Query;
use feuillet_core::inline::{self, Token, Wiki};
use feuillet_core::props::{self, Value};

use crate::library::{is_document, is_valid_name, scan};
use crate::relink;

/// Larger files are listed by name only.
const MAX_SIZE: u64 = 16 * 1024 * 1024;

/// A wiki link in a document: chars `start..end` of block number `block`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub to: Wiki,
    pub block: usize,
    pub start: usize,
    pub end: usize,
}

/// What the index knows of one document. Blocks are numbered as in the document read from its file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Doc {
    pub path: PathBuf,
    /// The file name without `.md`: what links use.
    pub name: String,
    /// `title:` in the front matter.
    pub title: Option<String>,
    pub anchors: Vec<Anchor>,
    pub links: Vec<Link>,
    /// The addresses of its links and pictures that may be files, as written.
    pub addresses: Vec<String>,
    /// The files its properties name (`bibliography:`, `csl:`), as written.
    pub files: Vec<String>,
    /// The text of each block.
    pub blocks: Vec<String>,
}

impl Doc {
    /// A document known by its name only.
    fn unread(path: &Path) -> Doc {
        Doc {
            path: path.to_path_buf(),
            name: path
                .file_stem()
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned()),
            ..Doc::default()
        }
    }

    /// The same document under another path.
    pub(crate) fn renamed(&self, path: &Path) -> Doc {
        Doc {
            path: path.to_path_buf(),
            name: Doc::unread(path).name,
            ..self.clone()
        }
    }

    pub fn of(path: &Path, doc: &Document) -> Doc {
        let mut links = Vec::new();
        for (block, b) in doc.blocks().iter().enumerate() {
            links.extend(inline::tokens(b).into_iter().filter_map(|f| match f.token {
                Token::Wiki(to) => Some(Link {
                    to,
                    block,
                    start: f.start,
                    end: f.end,
                }),
                _ => None,
            }));
        }
        let title = props::properties(doc.front_matter.as_deref())
            .into_iter()
            .find(|p| p.key == "title")
            .and_then(|p| match p.value {
                Value::Text(t) if !t.trim().is_empty() => Some(t),
                _ => None,
            });
        Doc {
            title,
            anchors: anchors::anchors(doc),
            links,
            addresses: relink::addresses(doc),
            files: relink::files(doc.front_matter.as_deref()),
            blocks: doc.blocks().iter().map(|b| b.text.clone()).collect(),
            ..Doc::unread(path)
        }
    }

    pub(crate) fn read(path: &Path) -> Doc {
        let small = fs::metadata(path).is_ok_and(|m| m.len() <= MAX_SIZE);
        let text = small.then(|| fs::read_to_string(path).ok()).flatten();
        // A file that breaks the parser must not end the index of all the others.
        text.and_then(|t| {
            catch_unwind(AssertUnwindSafe(|| Doc::of(path, &feuillet_md::read(&t)))).ok()
        })
        .unwrap_or_else(|| Doc::unread(path))
    }

    /// The first `limit` matches of `query` (block, start, end), and how many there are.
    fn matches(&self, query: &Query, limit: usize) -> (Vec<(usize, usize, usize)>, usize) {
        let mut found = Vec::new();
        let mut total = 0;
        for (block, text) in self.blocks.iter().enumerate() {
            for (start, end) in query.find_in(text) {
                total += 1;
                if found.len() < limit {
                    found.push((block, start, end));
                }
            }
        }
        (found, total)
    }
}

/// A document's search results.
#[derive(Clone, Debug)]
pub struct Hits {
    pub doc: Arc<Doc>,
    /// The first matches: block, start and end in chars.
    pub matches: Vec<(usize, usize, usize)>,
    /// How many matches the document has.
    pub total: usize,
}

/// A snapshot of the library.
#[derive(Clone, Debug, Default)]
pub struct Index {
    root: PathBuf,
    /// Sorted by path.
    docs: Vec<Arc<Doc>>,
    /// Lowercase file name without extension → documents.
    names: HashMap<String, Vec<usize>>,
    /// Document → the links to it: (document, link number).
    incoming: HashMap<usize, Vec<(usize, usize)>>,
    /// Every document was read; before that only names are known.
    pub complete: bool,
}

/// A path inside the library as the folders and the name a link would use, in lowercase.
fn parts(root: &Path, path: &Path) -> Vec<String> {
    let rel = path.strip_prefix(root).unwrap_or(path).with_extension("");
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
        .collect()
}

/// A link's target without a `.md` ending.
fn bare(target: &str) -> &str {
    let t = target.trim();
    [".md", ".markdown"]
        .iter()
        .find_map(|ext| {
            let at = t.len().checked_sub(ext.len())?;
            (t.get(at..)?.eq_ignore_ascii_case(ext)).then(|| &t[..at])
        })
        .unwrap_or(t)
}

/// Whether a link's target is a picture, a PDF or another file that isn't a document.
pub fn is_attachment(target: &str) -> bool {
    const OTHERS: [&str; 11] = [
        "pdf", "mp3", "wav", "ogg", "mp4", "webm", "csv", "bib", "docx", "odt", "canvas",
    ];
    let ext = target.rsplit_once('.').map(|(_, e)| e.to_lowercase());
    ext.is_some_and(|e| {
        crate::attachments::PICTURES.contains(&e.as_str()) || OTHERS.contains(&e.as_str())
    })
}

impl Index {
    pub fn new(root: &Path, mut docs: Vec<Arc<Doc>>, complete: bool) -> Index {
        docs.sort_by(|a, b| a.path.cmp(&b.path));
        let mut names: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, d) in docs.iter().enumerate() {
            names.entry(d.name.to_lowercase()).or_default().push(i);
        }
        let mut index = Index {
            root: root.to_path_buf(),
            docs,
            names,
            incoming: HashMap::new(),
            complete,
        };
        let mut incoming: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
        for (from, d) in index.docs.iter().enumerate() {
            for (n, l) in d.links.iter().enumerate() {
                if let Some(to) = index.position(&l.to.target, Some(&d.path))
                    && to != from
                {
                    incoming.entry(to).or_default().push((from, n));
                }
            }
        }
        index.incoming = incoming;
        index
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn docs(&self) -> &[Arc<Doc>] {
        &self.docs
    }

    fn number(&self, path: &Path) -> Option<usize> {
        self.docs
            .binary_search_by(|d| d.path.as_path().cmp(path))
            .ok()
    }

    pub fn get(&self, path: &Path) -> Option<&Arc<Doc>> {
        self.number(path).map(|i| &self.docs[i])
    }

    /// The document a link's target names, seen from the document `from`: by file name anywhere in the
    /// library, whatever its case. `Folder/Name` narrows it down; a leading `/` means from the library's
    /// top. Among several, one in `from`'s folder wins, then the shortest path. Only documents of the
    /// library are ever found.
    pub fn resolve(&self, target: &str, from: Option<&Path>) -> Option<&Arc<Doc>> {
        self.position(target, from).map(|i| &self.docs[i])
    }

    fn position(&self, target: &str, from: Option<&Path>) -> Option<usize> {
        // A name can itself end in ".md" once its extension is taken off; that is tried last.
        self.locate(bare(target), from)
            .or_else(|| self.locate(target.trim(), from))
    }

    fn locate(&self, target: &str, from: Option<&Path>) -> Option<usize> {
        let (target, from_top) = match target.strip_prefix('/') {
            Some(t) => (t, true),
            None => (target, false),
        };
        let wanted: Vec<String> = target.split('/').map(|p| p.trim().to_lowercase()).collect();
        let name = target.rsplit('/').next()?.trim();
        let folder = from.and_then(Path::parent);
        let beside = folder.map(|f| {
            let mut p = parts(&self.root, &f.join("x"));
            p.pop();
            p.extend(wanted.iter().cloned());
            p
        });
        let near = self.names.get(wanted.last()?)?.iter().copied();
        let found = near.filter_map(|i| {
            let d = &self.docs[i];
            let own = parts(&self.root, &d.path);
            let exact = own == wanted;
            if if from_top {
                !exact
            } else {
                !own.ends_with(&wanted)
            } {
                return None;
            }
            // Lowest wins. With a folder in the link, the path from the top is meant first.
            let rank = (
                !(exact && wanted.len() > 1),
                beside.as_ref() != Some(&own),
                folder != d.path.parent(),
                own.len(),
                d.path.as_os_str().len(),
                d.name != name,
                i,
            );
            Some((rank, i))
        });
        found.min().map(|(_, i)| i)
    }

    /// The shortest link target that names `path` from the document `from`. `None` when no link can (a
    /// name with `#`, `|` or brackets).
    pub fn link_name(&self, path: &Path, from: Option<&Path>) -> Option<String> {
        let rel = path.strip_prefix(&self.root).ok()?;
        let stem = path.file_stem()?.to_str()?;
        let mut names: Vec<&str> = rel
            .parent()
            .into_iter()
            .flat_map(Path::components)
            .map(|c| c.as_os_str().to_str())
            .collect::<Option<_>>()?;
        names.push(stem);
        if names
            .iter()
            .any(|n| n.contains(['#', '|', '[', ']', '^', '\n']))
        {
            return None;
        }
        let reaches = |t: &String| self.resolve(t, from).is_some_and(|d| d.path == path);
        let shorter = (0..names.len()).rev().map(|i| names[i..].join("/"));
        shorter
            .chain(std::iter::once(format!("/{}", names.join("/"))))
            .find(reaches)
    }

    /// The links to a document from the others, in path order.
    pub fn backlinks(&self, path: &Path) -> Vec<(&Arc<Doc>, &Link)> {
        let Some(incoming) = self.number(path).and_then(|i| self.incoming.get(&i)) else {
            return Vec::new();
        };
        incoming
            .iter()
            .map(|&(d, l)| (&self.docs[d], &self.docs[d].links[l]))
            .collect()
    }

    /// Searches every document, with `open` (the open document, unsaved edits included) in place of its
    /// file. Documents whose name matches come first, then in path order. Keeps at most `limit` matches in
    /// all. `None` when `cancel` was set meanwhile.
    pub fn search(
        &self,
        query: &Query,
        open: Option<&Arc<Doc>>,
        limit: usize,
        cancel: &AtomicBool,
    ) -> Option<Vec<Hits>> {
        self.search_in(None, query, open, limit, cancel)
    }

    /// As [`Index::search`], only in the documents of `folder` and its sub-folders when one is given.
    pub fn search_in(
        &self,
        folder: Option<&Path>,
        query: &Query,
        open: Option<&Arc<Doc>>,
        limit: usize,
        cancel: &AtomicBool,
    ) -> Option<Vec<Hits>> {
        let mut out = Vec::new();
        if query.is_empty() {
            return Some(out);
        }
        // An open document outside the library, or not indexed yet, is searched too.
        let extra = open.filter(|o| self.number(&o.path).is_none());
        for d in extra.into_iter().chain(&self.docs) {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            if folder.is_some_and(|f| !d.path.starts_with(f)) {
                continue;
            }
            let doc = open.filter(|o| o.path == d.path).unwrap_or(d);
            let (matches, total) = doc.matches(query, limit);
            if total > 0 {
                out.push(Hits {
                    doc: Arc::clone(doc),
                    matches,
                    total,
                });
            }
        }
        out.sort_by_key(|h| Reverse(!query.find_in(&h.doc.name).is_empty()));
        let mut left = limit;
        for h in &mut out {
            h.matches.truncate(left);
            left -= h.matches.len();
        }
        Some(out)
    }

    /// The file a new document named by a link would get: in the folder of `from`, or, for `Folder/Name`,
    /// from the library's top. `None` when the name can't be a file name or would lead out of the library.
    pub fn new_path(&self, target: &str, from: Option<&Path>) -> Option<PathBuf> {
        let target = bare(target);
        let names: Vec<&str> = target
            .strip_prefix('/')
            .unwrap_or(target)
            .split('/')
            .map(str::trim)
            .collect();
        if !names.iter().all(|n| is_valid_name(n)) {
            return None;
        }
        let beside = from
            .and_then(Path::parent)
            .filter(|p| p.starts_with(&self.root));
        let dir = match beside {
            Some(d) if !target.contains('/') => d,
            _ => &self.root,
        };
        // The name as written: `v1.2` is not a name with an extension.
        let path = dir.join(format!("{}.md", names.join("/")));
        // A folder that links elsewhere leads out of the library.
        let existing = path.ancestors().skip(1).find(|p| p.exists())?;
        let inside = fs::canonicalize(existing)
            .ok()?
            .starts_with(fs::canonicalize(&self.root).ok()?);
        let plain = path.components().all(|c| c != Component::ParentDir);
        (inside && plain && is_document(&path)).then_some(path)
    }
}

type Fingerprint = Option<(SystemTime, u64)>;

fn fingerprint(path: &Path) -> Fingerprint {
    let m = fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// Reads the library and keeps what it read, to read again only what changed.
#[derive(Debug)]
pub struct Reader {
    root: PathBuf,
    docs: BTreeMap<PathBuf, (Fingerprint, Arc<Doc>)>,
}

impl Reader {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            docs: BTreeMap::new(),
        }
    }

    /// The documents of the library now, by name only: a first index, before reading them.
    pub fn names(&self) -> Index {
        let docs = scan(&self.root)
            .into_iter()
            .filter(|e| !e.is_dir)
            .map(|e| Arc::new(Doc::unread(&e.path)));
        Index::new(&self.root, docs.collect(), false)
    }

    /// Reads the documents that are new or changed and forgets those that are gone. Whether anything
    /// changed.
    pub fn refresh(&mut self) -> bool {
        let mut old = std::mem::take(&mut self.docs);
        let mut changed = false;
        for e in scan(&self.root).into_iter().filter(|e| !e.is_dir) {
            let now = fingerprint(&e.path);
            let kept = old.remove(&e.path).filter(|(f, _)| *f == now);
            let entry = kept.unwrap_or_else(|| {
                changed = true;
                (now, Arc::new(Doc::read(&e.path)))
            });
            self.docs.insert(e.path, entry);
        }
        changed || !old.is_empty()
    }

    /// Reads one document again, whatever its modification time says (it was just saved). Whether its
    /// content changed.
    pub fn read(&mut self, path: &Path) -> bool {
        let Some(entry) = self.docs.get_mut(path) else {
            return false;
        };
        let now = fingerprint(path);
        let doc = Doc::read(path);
        let changed = *entry.1 != doc;
        *entry = (
            now,
            if changed {
                Arc::new(doc)
            } else {
                Arc::clone(&entry.1)
            },
        );
        changed
    }

    pub fn index(&self) -> Index {
        let docs = self.docs.values().map(|(_, d)| Arc::clone(d)).collect();
        Index::new(&self.root, docs, true)
    }
}

#[derive(Debug)]
enum Request {
    Refresh,
    Saved(PathBuf),
}

/// The thread that keeps the index of a library folder. Dropping this ends it.
#[derive(Debug)]
pub struct Indexer {
    requests: Sender<Request>,
    ready: Receiver<Arc<Index>>,
}

impl Indexer {
    /// Starts reading the library in `root`. `wake` is called, from the thread, when a new index is ready.
    pub fn start(root: PathBuf, wake: impl Fn() + Send + 'static) -> io::Result<Self> {
        let (requests, todo) = mpsc::channel();
        let (send, ready) = mpsc::channel();
        std::thread::Builder::new()
            .name("feuillet-index".to_owned())
            .spawn(move || {
                let mut reader = Reader::new(root);
                let publish = |index: Index| {
                    let sent = send.send(Arc::new(index)).is_ok();
                    wake();
                    sent
                };
                if !publish(reader.names()) {
                    return;
                }
                reader.refresh();
                let mut open = publish(reader.index());
                while open && let Ok(first) = todo.recv() {
                    let (mut refresh, mut changed) = (false, false);
                    // Requests that piled up are served together.
                    for r in std::iter::once(first).chain(todo.try_iter()) {
                        match r {
                            Request::Refresh => refresh = true,
                            Request::Saved(p) => changed |= reader.read(&p),
                        }
                    }
                    if refresh {
                        changed |= reader.refresh();
                    }
                    if changed {
                        open = publish(reader.index());
                    }
                }
            })?;
        Ok(Self { requests, ready })
    }

    /// Looks for documents added, changed or removed.
    pub fn refresh(&self) {
        let _ = self.requests.send(Request::Refresh);
    }

    /// Reads a document again, right after it was saved.
    pub fn saved(&self, path: &Path) {
        let _ = self.requests.send(Request::Saved(path.to_path_buf()));
    }

    /// The newest index, if there is one since the last call.
    pub fn latest(&self) -> Option<Arc<Index>> {
        self.ready.try_iter().last()
    }
}
