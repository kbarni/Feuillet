//! Links between documents: the library's index, following a link, going back and forward, and the search
//! in the whole library.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};

use feuillet_core::find::{FindOptions, Query};
use feuillet_core::i18n::tr;
use feuillet_core::inline::Wiki;
use feuillet_core::{Pos, Selection};
use feuillet_store::index::{Doc, Hits, is_attachment};
use feuillet_store::{Index, Indexer};

use crate::app::App;
use crate::lists::{Answer, Overlay, Question};

/// Seconds between looks for changed files.
const REFRESH: f64 = 3.0;
/// Places remembered for "Go back".
const HISTORY: usize = 100;
/// Matches listed at most by the search.
const MAX_MATCHES: usize = 300;

/// Where the user was in a document.
#[derive(Clone, Debug, PartialEq)]
struct Visit {
    path: PathBuf,
    block: usize,
    offset: usize,
    scroll: usize,
}

/// A place in a document: chars `start..end` of block number `block`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub path: PathBuf,
    pub block: usize,
    pub start: usize,
    pub end: usize,
}

/// A search in the library, running in a thread. Dropping it cancels it.
#[derive(Debug)]
struct Job {
    cancel: Arc<AtomicBool>,
    results: Receiver<Vec<Hits>>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Debug, Default)]
pub struct Links {
    indexer: Option<(PathBuf, Indexer)>,
    pub index: Option<Arc<Index>>,
    refreshed: f64,
    /// The open file and the revision last saved, to index it again after a save.
    saved: Option<(PathBuf, u64)>,
    back: Vec<Visit>,
    forward: Vec<Visit>,
    job: Option<Job>,
    /// The sub-folder searched; `None` for the whole library.
    pub within: Option<PathBuf>,
    pub opts: FindOptions,
}

impl Links {
    /// Looks for changed files now.
    pub fn refresh(&self) {
        if let Some((_, indexer)) = &self.indexer {
            indexer.refresh();
        }
    }

    /// A document or a folder has another path: the places to go back to follow.
    pub fn moved(&mut self, old: &Path, new: &Path) {
        for v in self.back.iter_mut().chain(&mut self.forward) {
            v.path = feuillet_store::moved_path(&v.path, old, new);
        }
    }
}

impl App {
    /// Keeps the index up to date and hands it to the page. `now` is `None` right after another document
    /// was opened. Reading files is the index thread's work.
    pub(crate) fn update_links(&mut self, now: Option<f64>) {
        let saved = self
            .session
            .as_ref()
            .map(|s| (s.path().to_path_buf(), s.saved_rev()));
        let links = &mut self.links;
        if links.indexer.as_ref().map(|(r, _)| r) != self.library.as_ref() {
            links.index = None;
            links.job = None;
            links.indexer = self.library.clone().and_then(|r| {
                let started = Indexer::start(r.clone(), self.wake.waker());
                started.ok().map(|i| (r, i))
            });
        }
        if let Some((_, indexer)) = &links.indexer {
            if let Some(index) = indexer.latest() {
                links.index = Some(index);
            }
            if let (Some((path, rev)), Some((old, old_rev))) = (&saved, &links.saved)
                && path == old
                && rev != old_rev
            {
                indexer.saved(path);
            }
            if let Some(now) = now
                && now - links.refreshed >= REFRESH
            {
                links.refreshed = now;
                indexer.refresh();
                self.side.stale = true;
            }
        }
        links.saved = saved;
        let path = self.session.as_ref().map(|s| s.path());
        self.page.set_links(self.links.index.as_ref(), path);
        self.refresh_side();
    }

    /// Keeps the citations up to date with the document and its bibliography, read in a thread.
    pub(crate) fn update_citations(&mut self, now: f64) {
        let path = self.path().map(Path::to_path_buf);
        let dir = path.as_deref().and_then(Path::parent);
        let (dir, library) = (dir.map(Path::to_path_buf), self.library.clone());
        let load = || -> feuillet_interop::bibliography::Load {
            Box::new(move |name| {
                let dir = dir.as_deref()?;
                feuillet_interop::load_from(dir)(name).or_else(|| {
                    let name = name.replace('%', "%25");
                    let file = feuillet_store::attachments::locate(dir, library.as_deref(), &name)?;
                    std::fs::read(file).ok()
                })
            })
        };
        let doc = self.page.editor.doc();
        let wake = self.wake.waker();
        self.citations.update(doc, path.as_deref(), now, load, wake);
        self.page.set_bibliography(self.citations.current());
    }

    /// Whether the library has been read (used by tests).
    pub fn is_indexed(&self) -> bool {
        self.links.index.as_ref().is_some_and(|i| i.complete)
    }

    fn visit(&self) -> Option<Visit> {
        let ed = &self.page.editor;
        let head = ed.selection().head;
        Some(Visit {
            path: self.path()?.to_path_buf(),
            block: ed.doc().index_of(head.block).unwrap_or(0),
            offset: head.offset,
            scroll: self.page.scroll,
        })
    }

    /// Remembers where the user is, before going elsewhere. "Go forward" starts over.
    fn left(links: &mut Links, place: Option<Visit>) {
        if let Some(v) = place {
            links.back.push(v);
            if links.back.len() > HISTORY {
                links.back.remove(0);
            }
            links.forward.clear();
        }
    }

    pub(crate) fn leave_place(&mut self) {
        let here = self.visit();
        Self::left(&mut self.links, here);
    }

    /// Opens a document after saving the current one; "Go back" returns there. False when it can't be
    /// opened: the current document stays.
    pub fn open(&mut self, path: &Path, now: f64) -> bool {
        if self.path() == Some(path) {
            self.side.focused = false;
            return true;
        }
        let here = self.visit();
        let opened = self.load(path, now);
        if opened {
            Self::left(&mut self.links, here);
        }
        opened
    }

    pub(crate) fn go_back(&mut self, forward: bool, now: f64) {
        let links = &mut self.links;
        let from = if forward {
            &mut links.forward
        } else {
            &mut links.back
        };
        let Some(to) = from.last().cloned() else {
            self.say(tr("There is no place to go to."));
            return;
        };
        let here = self.visit();
        let there = self.path() == Some(&to.path) || self.load(&to.path, now);
        // A document that is gone says so, and its place is forgotten.
        let gone = !there && !to.path.exists();
        let links = &mut self.links;
        let (from, other) = if forward {
            (&mut links.forward, &mut links.back)
        } else {
            (&mut links.back, &mut links.forward)
        };
        if there || gone {
            from.pop();
        }
        if !there {
            return;
        }
        other.extend(here);
        let doc = self.page.editor.doc();
        if let Some(b) = doc.blocks().get(to.block.min(doc.len() - 1)) {
            let pos = Pos::new(b.id, to.offset.min(b.char_len()));
            self.page.editor.set_selection(Selection::caret(pos));
        }
        self.page.scroll = to.scroll;
        self.page.after_edit();
    }

    /// Goes to a place found by a search or a list of links.
    pub(crate) fn open_target(&mut self, t: &Target, now: f64) {
        if self.path() == Some(&t.path) {
            self.leave_place();
        } else if !self.open(&t.path, now) {
            return;
        }
        self.page.go_to_range(t.block, t.start, t.end);
    }

    pub(crate) fn follow(&mut self, w: &Wiki, now: f64) {
        let current = self.path().map(Path::to_path_buf);
        if w.target.is_empty() {
            self.leave_place();
        } else if is_attachment(&w.target) {
            self.say(tr("This link leads to a file that isn't a document."));
            return;
        } else {
            let Some(index) = &self.links.index else {
                self.say(tr("Links to other documents need a library folder."));
                return;
            };
            let found = index.resolve(&w.target, current.as_deref());
            let Some(path) = found.map(|d| d.path.clone()) else {
                let text = format!("{} “{}”.", tr("There is no document named"), w.target);
                let create = (tr("Create it"), Answer::Create(w.target.clone()));
                let q = Question::new(&text, vec![create]);
                self.overlay = Some(Overlay::Question(q.or(tr("Cancel"))));
                return;
            };
            if current.as_deref() == Some(path.as_path()) {
                self.leave_place();
            } else if !self.open(&path, now) {
                return;
            }
        }
        if let Some(a) = &w.anchor
            && !self.page.go_to_anchor(a)
        {
            let what = tr("The document has no heading or block named");
            self.say(format!("{what} “{a}”."));
        }
    }

    /// Searches the library in the background; [`App::take_hits`] has the results.
    pub(crate) fn search_library(&mut self, query: &str) {
        self.links.job = None;
        let query = Query::new(query, self.links.opts);
        let Some(index) = self.links.index.clone().filter(|_| !query.is_empty()) else {
            return;
        };
        // The open document is searched as it is on screen.
        let open = self
            .path()
            .map(|p| Arc::new(Doc::of(p, self.page.editor.doc())));
        let (tx, results) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (stop, wake) = (Arc::clone(&cancel), self.wake.waker());
        let within = self.links.within.clone();
        std::thread::spawn(move || {
            let within = within.as_deref();
            if let Some(hits) = index.search_in(within, &query, open.as_ref(), MAX_MATCHES, &stop) {
                let _ = tx.send(hits);
                wake();
            }
        });
        self.links.job = Some(Job { cancel, results });
    }

    /// The results of the search, when they have come.
    pub(crate) fn take_hits(&mut self) -> Option<Vec<Hits>> {
        let hits = self.links.job.as_ref()?.results.try_recv().ok()?;
        self.links.job = None;
        Some(hits)
    }
}
