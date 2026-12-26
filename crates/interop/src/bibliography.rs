//! The document's bibliography while it is being written: the works it can cite, and what its citations
//! show, by the same code as the exports (see [`crate::cite`]). The files are read in a thread, again when
//! they change; nothing here is kept on disk.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use feuillet_core::inline::{self, Token};
use feuillet_core::props::{self, Value};
use feuillet_core::{BlockKind, Document, NewBlock, citations};
use hayagriva::Library;

use crate::{Problem, cite};

/// Seconds between looks at the files.
const REFRESH: f64 = 3.0;

/// Reads a file the document names; `None` when it isn't there or can't be read from the document.
pub type Load = Box<dyn Fn(&str) -> Option<Vec<u8>> + Send>;

/// A work of the bibliography.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Work {
    pub key: String,
    /// "Smith, Martin & Durand", family names only.
    pub authors: String,
    pub title: String,
    pub year: Option<i32>,
}

impl Work {
    /// "Smith et al. 2020", or the key when the file says neither.
    fn short(&self) -> String {
        let mut names = self.authors.split([',', '&']).map(str::trim);
        let first = names.next().unwrap_or_default();
        let author = match names.count() {
            0 => first.to_owned(),
            1 => self.authors.clone(),
            _ => format!("{first} et al."),
        };
        let year = self.year.map(|y| y.to_string()).unwrap_or_default();
        match format!("{author} {year}").trim() {
            "" => self.key.clone(),
            s => s.to_owned(),
        }
    }
}

impl Work {
    /// "Smith, Martin & Durand (2020)", or the key when the file says neither.
    pub fn name(&self) -> String {
        let year = self.year.map(|y| format!("({y})")).unwrap_or_default();
        match format!("{} {year}", self.authors).trim() {
            "" => self.key.clone(),
            s => s.to_owned(),
        }
    }
}

/// How a citation is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// In the document's style.
    Text(String),
    /// Raised: a number, or the work cited in a note, for the styles that put citations in notes.
    Raised(String),
    /// A key the bibliography doesn't have.
    Unknown,
}

/// The bibliography, and the document's citations by their source.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bibliography {
    works: Vec<Work>,
    shown: HashMap<String, Shown>,
    /// Files that can't be read, an unknown style.
    pub problems: Vec<Problem>,
}

impl Bibliography {
    /// The works, by author and year.
    pub fn works(&self) -> &[Work] {
        &self.works
    }

    /// What the citation written `source` shows; `None` when it stays as it is written.
    pub fn shown(&self, source: &str) -> Option<&Shown> {
        self.shown.get(source)
    }
}

/// The text drawn for the citation written `source`, `shown` as the bibliography says.
pub fn text_of<'a>(source: &'a str, shown: Option<&'a Shown>) -> &'a str {
    match shown {
        Some(Shown::Text(t) | Shown::Raised(t)) => t,
        Some(Shown::Unknown) | None => source,
    }
}

/// Whether the document names a bibliography.
pub fn is_named(doc: &Document) -> bool {
    !cite::files(&props::properties(doc.front_matter.as_deref())).is_empty()
}

/// The citations of a document, each once, in the order of the text.
fn sources(doc: &Document) -> Vec<String> {
    let mut seen = HashSet::new();
    let cited = doc.blocks().iter().filter(|b| b.text.contains('@'));
    cited
        .flat_map(inline::tokens)
        .filter_map(|f| match f.token {
            Token::Cite { source } => Some(source),
            _ => None,
        })
        .filter(|s| seen.insert(s.clone()))
        .collect()
}

/// What `sources` show, with the works of `library`.
fn read(
    front_matter: Option<String>,
    sources: &[String],
    library: &Library,
    load: &dyn Fn(&str) -> Option<Vec<u8>>,
    mut problems: Vec<Problem>,
) -> Bibliography {
    let mut works: Vec<Work> = library.iter().map(work).collect();
    works.sort_by_cached_key(|w| (w.authors.to_lowercase(), w.year, w.key.clone()));
    let mut shown = HashMap::new();
    // Nothing is unknown to a bibliography that couldn't be read.
    if !works.is_empty() {
        let blocks = sources
            .iter()
            .map(|s| NewBlock::new(BlockKind::Paragraph, s.clone()));
        let mut doc = Document::from_blocks(blocks);
        doc.front_matter = front_matter;
        let mut cited = cite::render(&doc, library, load, &mut problems);
        let by_key: HashMap<&str, &Work> = works.iter().map(|w| (w.key.as_str(), w)).collect();
        for (i, source) in sources.iter().enumerate() {
            let cite = cited.cites.remove(&i).and_then(|c| c.into_iter().next());
            let show = match cite {
                Some(c) if c.note.is_some() => {
                    let group = citations::find(source, &[]);
                    let items = group.iter().flat_map(|f| &f.items);
                    let names = items.filter_map(|it| by_key.get(it.key.as_str()));
                    let names: Vec<String> = names.map(|w| w.short()).collect();
                    Shown::Raised(names.join("; "))
                }
                Some(c) => {
                    let raised = c.runs.iter().all(|(_, f)| f.sup);
                    let text: String = c.runs.into_iter().map(|(t, _)| t).collect();
                    match text.trim() {
                        "" => continue,
                        _ if raised => Shown::Raised(text),
                        _ => Shown::Text(text),
                    }
                }
                None if source.starts_with('[') => Shown::Unknown,
                // `@word` in prose may be anything.
                None => continue,
            };
            shown.insert(source.clone(), show);
        }
    }
    // What the page shows itself.
    problems.retain(|p| !matches!(p, Problem::UnknownCitations(_)));
    Bibliography {
        works,
        shown,
        problems,
    }
}

fn work(e: &hayagriva::Entry) -> Work {
    let names: Vec<String> = e
        .authors()
        .unwrap_or_default()
        .iter()
        .map(|p| match &p.prefix {
            Some(prefix) => format!("{prefix} {}", p.name),
            None => p.name.clone(),
        })
        .collect();
    let authors = match names.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, others)) => format!("{} & {last}", others.join(", ")),
        None => String::new(),
    };
    Work {
        key: e.key().to_owned(),
        authors,
        title: e.title().map(ToString::to_string).unwrap_or_default(),
        year: e.date_any().map(|d| d.year),
    }
}

/// What the thread works from.
struct Job {
    front_matter: Option<String>,
    sources: Vec<String>,
    load: Load,
}

type Files = HashMap<String, Option<Vec<u8>>>;

fn work_through(jobs: &Receiver<Job>, done: &Sender<Bibliography>, wake: &dyn Fn()) {
    let mut last: Option<(Option<String>, Vec<String>, Files)> = None;
    let mut library: Option<(Library, Vec<Problem>)> = None;
    while let Ok(mut job) = jobs.recv() {
        // Only the last state of the document matters.
        while let Ok(newer) = jobs.try_recv() {
            job = newer;
        }
        let p = props::properties(job.front_matter.as_deref());
        let names = cite::files(&p);
        let style = p
            .iter()
            .find(|p| p.key == "csl")
            .and_then(|p| match &p.value {
                Value::Text(t) if t.trim().to_ascii_lowercase().ends_with(".csl") => {
                    Some(t.trim().to_owned())
                }
                _ => None,
            });
        let read_now = names.iter().chain(&style);
        let files: Files = read_now.map(|n| (n.clone(), (job.load)(n))).collect();
        let same_files = last.as_ref().is_some_and(|(_, _, f)| *f == files);
        let same_text = last
            .as_ref()
            .is_some_and(|(f, s, _)| *f == job.front_matter && *s == job.sources);
        if same_files && same_text {
            continue;
        }
        let load = |name: &str| files.get(name).cloned().flatten();
        if !same_files {
            library = None;
        }
        let (works, problems) = library.get_or_insert_with(|| {
            let mut problems = Vec::new();
            (cite::library(&names, &load, &mut problems), problems)
        });
        let out = read(
            job.front_matter.clone(),
            &job.sources,
            works,
            &load,
            problems.clone(),
        );
        last = Some((job.front_matter, job.sources, files));
        if done.send(out).is_err() {
            return;
        }
        wake();
    }
}

/// Follows the open document and its bibliography.
#[derive(Default)]
pub struct Reader {
    thread: Option<(Sender<Job>, Receiver<Bibliography>)>,
    current: Arc<Bibliography>,
    /// Counts the changes of `current`.
    rev: u64,
    /// The document's place and revision when last asked, and when.
    asked: Option<(PathBuf, u64, f64)>,
}

impl std::fmt::Debug for Reader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Reader")
            .field("rev", &self.rev)
            .finish_non_exhaustive()
    }
}

impl Reader {
    pub fn current(&self) -> &Arc<Bibliography> {
        &self.current
    }

    pub fn rev(&self) -> u64 {
        self.rev
    }

    fn set(&mut self, b: Bibliography) {
        if b != *self.current {
            self.current = Arc::new(b);
            self.rev += 1;
        }
    }

    /// Takes in what was read, and asks again when the document changed or its files may have. `path` is
    /// the document's, `load` makes what reads the files it names, `wake` is called when there is news.
    /// Returns when to look again, in seconds; `None` for a document without a bibliography.
    pub fn update(
        &mut self,
        doc: &Document,
        path: Option<&std::path::Path>,
        now: f64,
        load: impl FnOnce() -> Load,
        wake: impl Fn() + Send + 'static,
    ) -> Option<f64> {
        let path = path.unwrap_or(std::path::Path::new(""));
        let moved = self.asked.as_ref().is_some_and(|(p, _, _)| p != path);
        if moved || (self.asked.is_some() && !is_named(doc)) {
            // What is being read is about something else.
            self.thread = None;
            self.asked = None;
            self.set(Bibliography::default());
        }
        if let Some((_, done)) = &self.thread
            && let Some(b) = done.try_iter().last()
        {
            self.set(b);
        }
        let same = |(_, rev, at): &(PathBuf, u64, f64)| {
            *rev == doc.revision() && (0.0..REFRESH).contains(&(now - at))
        };
        if self.asked.as_ref().is_some_and(same) {
            return Some(REFRESH);
        }
        if !is_named(doc) {
            return None;
        }
        let (jobs, _) = self.thread.get_or_insert_with(|| {
            let (jobs, todo) = channel();
            let (send, done) = channel();
            // Without a thread the citations stay as they are written.
            let _ = std::thread::Builder::new()
                .name("bibliography".to_owned())
                .spawn(move || work_through(&todo, &send, &wake));
            (jobs, done)
        });
        let _ = jobs.send(Job {
            front_matter: doc.front_matter.clone(),
            sources: sources(doc),
            load: load(),
        });
        self.asked = Some((path.to_path_buf(), doc.revision(), now));
        Some(REFRESH)
    }
}
