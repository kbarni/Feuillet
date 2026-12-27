//! Links between documents, on the app's side: the library's index, opening what a link points to, going
//! back and forward between places.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::Ui;
use feuillet_core::inline::Wiki;
use feuillet_core::{Pos, Selection};
use feuillet_store::index::is_attachment;
use feuillet_store::{Index, Indexer, moved_path};

use crate::app::App;
use crate::backlinks::Backlinks;
use crate::editor::Request;
use crate::hits::Place;
use crate::i18n::tr;
use crate::search::Search;

/// Seconds between looks for changed files.
const REFRESH: f64 = 3.0;
/// Places remembered for "Go back".
const HISTORY: usize = 100;

/// Where the user was in a document.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Visit {
    /// `None` for a document without a file.
    path: Option<PathBuf>,
    block: usize,
    offset: usize,
    scroll: f32,
}

#[derive(Debug, Default)]
pub struct Links {
    indexer: Option<(PathBuf, Indexer)>,
    pub(crate) index: Option<Arc<Index>>,
    refreshed: f64,
    /// The open file and the revision last saved, to index it again after a save.
    saved: Option<(PathBuf, u64)>,
    back: Vec<Visit>,
    forward: Vec<Visit>,
    pub(crate) backlinks: Backlinks,
    pub(crate) search: Search,
    /// A link's missing document the user may want to create.
    offer: Option<String>,
}

impl Links {
    /// The question to ask about a link to a document that doesn't exist.
    pub(crate) fn offer(&self) -> Option<String> {
        let name = self.offer.as_ref()?;
        Some(format!("{} “{name}”.", tr("There is no document named")))
    }

    /// Remembers the place the user goes away from; "Go forward" starts over.
    pub(crate) fn left(&mut self, place: Option<Visit>) {
        // The question was about a link in that place.
        self.offer = None;
        if let Some(v) = place {
            self.back.push(v);
            if self.back.len() > HISTORY {
                self.back.remove(0);
            }
            self.forward.clear();
        }
    }

    /// A document or a folder has another path: the places to go back to, and the folder searched, follow.
    pub(crate) fn moved(&mut self, old: &Path, new: &Path) {
        for v in self.back.iter_mut().chain(&mut self.forward) {
            if let Some(p) = &mut v.path {
                *p = moved_path(p, old, new);
            }
        }
        self.search.moved(old, new);
    }

    /// Looks for changed files now.
    pub(crate) fn refresh(&self) {
        if let Some((_, indexer)) = &self.indexer {
            indexer.refresh();
        }
    }

    fn take_offer(&mut self) -> Option<String> {
        self.offer.take()
    }
}

impl App {
    /// Keeps the index up to date and hands it to the editor. Nothing here reads files: that is the
    /// index thread's work.
    pub(crate) fn update_links(&mut self, ui: &Ui, now: f64) {
        let root = self.library_root();
        let saved = self.saved_state();
        let links = &mut self.links;
        if links.indexer.as_ref().map(|(r, _)| r) != root.as_ref() {
            links.index = None;
            let ctx = ui.ctx().clone();
            links.indexer = root.and_then(|r| {
                let started = Indexer::start(r.clone(), move || ctx.request_repaint());
                started.ok().map(|i| (r, i))
            });
            links.refreshed = now;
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
            if now - links.refreshed >= REFRESH {
                links.refreshed = now;
                indexer.refresh();
            }
        }
        links.saved = saved;
        let path = self.path().map(Path::to_path_buf);
        self.view
            .set_links(self.links.index.as_ref(), path.as_deref());
    }

    /// Keeps the citations up to date with the document and its bibliography, read in a thread.
    pub(crate) fn update_citations(&mut self, ui: &Ui, now: f64) {
        let path = self.path().map(Path::to_path_buf);
        let dir = path.as_deref().and_then(Path::parent);
        let (dir, library) = (dir.map(Path::to_path_buf), self.library_root());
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
        let ctx = ui.ctx().clone();
        let doc = self.view.editor.doc();
        let next = self
            .citations
            .update(doc, path.as_deref(), now, load, move || {
                ctx.request_repaint()
            });
        if let Some(next) = next {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(next));
        }
        self.view.set_bibliography(self.citations.current());
    }

    /// Whether the library has been read (used by tests).
    pub fn is_indexed(&self) -> bool {
        self.links.index.as_ref().is_some_and(|i| i.complete)
    }

    /// Where the user is now.
    pub(crate) fn visit(&self) -> Option<Visit> {
        let ed = &self.view.editor;
        let head = ed.selection().head;
        self.has_doc().then(|| Visit {
            path: self.path().map(Path::to_path_buf),
            block: ed.doc().index_of(head.block).unwrap_or(0),
            offset: head.offset,
            scroll: self.view.scroll(),
        })
    }

    /// Remembers where the user is, before going elsewhere.
    pub(crate) fn leave_place(&mut self) {
        let here = self.visit();
        self.links.left(here);
    }

    /// "Go back" (or forward again): the document, caret and scroll position from before.
    pub(crate) fn go_back(&mut self, forward: bool) {
        let links = &mut self.links;
        let from = if forward {
            &mut links.forward
        } else {
            &mut links.back
        };
        let Some(to) = from.pop() else { return };
        let here = self.visit();
        if to.path.as_deref() != self.path() {
            // A document that is gone says so, and its place is forgotten.
            let Some(path) = &to.path else { return };
            if !self.leave_document() {
                let links = &mut self.links;
                let from = if forward {
                    &mut links.forward
                } else {
                    &mut links.back
                };
                from.push(to);
                return;
            }
            if !self.load(path) {
                return;
            }
        }
        let doc = self.view.editor.doc();
        if let Some(b) = doc.blocks().get(to.block.min(doc.len() - 1)) {
            let pos = Pos::new(b.id, to.offset.min(b.char_len()));
            self.view.editor.set_selection(Selection::caret(pos));
        }
        self.view.scroll_to(to.scroll);
        self.view.focus();
        let links = &mut self.links;
        let other = if forward {
            &mut links.back
        } else {
            &mut links.forward
        };
        other.extend(here);
    }

    /// Opens a document (or stays in the open one) at a place found by a search or a link.
    pub(crate) fn open_place(&mut self, place: &Place) {
        self.show_the_page();
        if self.path().unwrap_or(Path::new("")) == place.path {
            self.leave_place();
        } else if !self.open(&place.path) {
            return;
        }
        self.view.go_to_range(place.block, place.start, place.end);
    }

    /// What the editor asked for since the last frame.
    pub(crate) fn handle_link_request(&mut self) {
        match self.view.request.take() {
            Some(Request::Follow(w)) => self.follow(&w),
            Some(Request::Jump(block)) => {
                self.leave_place();
                self.view.go_to_block(block);
            }
            Some(Request::Create(name)) => {
                self.create_linked(&name);
            }
            None => {}
        }
    }

    fn follow(&mut self, w: &Wiki) {
        let current = self.path().map(Path::to_path_buf);
        if !w.target.is_empty() {
            if is_attachment(&w.target) {
                self.set_notice(tr("This link leads to a file that isn't a document.").to_owned());
                return;
            }
            let Some(index) = &self.links.index else {
                let why = tr("Links to other documents need a library folder.");
                self.set_notice(why.to_owned());
                return;
            };
            let found = index.resolve(&w.target, current.as_deref());
            let Some(path) = found.map(|d| d.path.clone()) else {
                self.links.offer = Some(w.target.clone());
                return;
            };
            if current.as_deref() == Some(path.as_path()) {
                self.leave_place();
            } else if !self.open(&path) {
                return;
            }
        } else {
            self.leave_place();
        }
        self.view.focus();
        if let Some(a) = &w.anchor
            && !self.view.go_to_anchor(a)
        {
            let what = tr("The document has no heading or block named");
            self.set_notice(format!("{what} “{a}”."));
        }
    }

    /// Creates the empty document a link names. Returns its path, or says why it can't.
    fn create_linked(&mut self, name: &str) -> Option<PathBuf> {
        let current = self.path().map(Path::to_path_buf);
        let index = self.links.index.as_ref()?;
        let Some(path) = index.new_path(name, current.as_deref()) else {
            let what = tr("A document can't have this name:");
            self.set_notice(format!("{what} {name}"));
            return None;
        };
        let made = match path.parent() {
            Some(dir) => std::fs::create_dir_all(dir),
            None => Ok(()),
        };
        // A file that appeared meanwhile is used as it is.
        let made = made.and_then(|()| match feuillet_store::OpenFile::create(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => Err(e),
            _ => Ok(()),
        });
        if let Err(e) = made {
            self.set_notice(format!("{} {}: {e}", tr("Can't create"), path.display()));
            return None;
        }
        self.refresh_library();
        self.links.refresh();
        Some(path)
    }

    /// The answer to [`Links::offer`].
    pub(crate) fn answer_offer(&mut self, create: bool) {
        if let Some(name) = self.links.take_offer()
            && create
            && let Some(path) = self.create_linked(&name)
        {
            self.open(&path);
        }
    }
}
