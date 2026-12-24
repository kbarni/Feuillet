//! Search in the library's folder (`Ctrl+Shift+F`), or in one of its sub-folders (from its row in the Folder
//! tab): results as you type, grouped by document, with the text
//! around each match. Case and accents don't matter unless asked. The open document is searched as it is
//! on screen, unsaved edits included. The search runs in a thread; a newer one cancels it, so typing
//! never waits. Down goes to the results, Enter opens the first one or the one with focus.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};

use egui::{EventFilter, Key, RichText, Ui};
use feuillet_core::Document;
use feuillet_core::find::{FindOptions, Query};
use feuillet_store::Index;
use feuillet_store::index::{Doc, Hits};

use crate::backlinks::folder;
use crate::hits::{self, Group, HitList, Place, Row};
use crate::i18n::tr;
use crate::theme::Tokens;

/// Matches listed at most; the count covers all.
const MAX_ROWS: usize = 300;

/// What a search was made for.
#[derive(Clone, Debug)]
struct Asked {
    query: String,
    opts: FindOptions,
    index: Arc<Index>,
    /// The open document and its revision.
    open: Option<(PathBuf, u64)>,
    folder: Option<PathBuf>,
}

impl PartialEq for Asked {
    fn eq(&self, o: &Self) -> bool {
        self.query == o.query
            && self.opts == o.opts
            && Arc::ptr_eq(&self.index, &o.index)
            && self.open == o.open
            && self.folder == o.folder
    }
}

#[derive(Debug, Default)]
struct Results {
    groups: Vec<Group>,
    /// Documents and matches found, more than listed when there are many.
    documents: usize,
    matches: usize,
}

/// A search in progress; dropping it cancels it.
#[derive(Debug)]
struct Job {
    cancel: Arc<AtomicBool>,
    results: Receiver<Results>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Debug, Default)]
pub struct Search {
    query: String,
    opts: FindOptions,
    /// The sub-folder searched; `None` for the whole library.
    folder: Option<PathBuf>,
    asked: Option<Asked>,
    job: Option<Job>,
    results: Results,
    list: HitList,
    focus_pending: bool,
}

fn results(index: &Index, hits: &[Hits]) -> Results {
    let group = |h: &Hits| Group {
        name: h.doc.name.clone(),
        detail: [folder(index, &h.doc.path), format!("({})", h.total)]
            .join(" ")
            .trim()
            .to_owned(),
        rows: h
            .matches
            .iter()
            .map(|&(block, start, end)| {
                let path = h.doc.path.clone();
                let place = Place {
                    path,
                    block,
                    start,
                    end,
                };
                Row::new(
                    place,
                    h.doc.blocks.get(block).map_or("", String::as_str),
                    None,
                )
            })
            .collect(),
    };
    Results {
        groups: hits
            .iter()
            .filter(|h| !h.matches.is_empty())
            .map(group)
            .collect(),
        documents: hits.len(),
        matches: hits.iter().map(|h| h.total).sum(),
    }
}

impl Search {
    /// Moves keyboard focus to the search box on the next frame.
    pub fn focus(&mut self) {
        self.focus_pending = true;
    }

    /// A folder has another path.
    pub fn moved(&mut self, old: &Path, new: &Path) {
        if let Some(f) = &mut self.folder {
            *f = feuillet_store::moved_path(f, old, new);
        }
    }

    /// Searches only in this folder, or everywhere again.
    pub fn set_folder(&mut self, folder: Option<PathBuf>) {
        self.folder = folder;
    }

    /// Starts a search when what it depends on changed, and takes the results of one that ended.
    fn update(
        &mut self,
        ctx: &egui::Context,
        index: &Arc<Index>,
        open: Option<(&Path, &Document)>,
    ) {
        if let Some(r) = self.job.as_ref().and_then(|j| j.results.try_recv().ok()) {
            self.results = r;
            self.job = None;
        }
        let asked = Asked {
            query: self.query.clone(),
            opts: self.opts,
            index: Arc::clone(index),
            open: open.map(|(p, d)| (p.to_path_buf(), d.revision())),
            folder: self.folder.clone(),
        };
        if self.asked.as_ref() == Some(&asked) {
            return;
        }
        let query = Query::new(&self.query, self.opts);
        self.job = None;
        if query.is_empty() {
            self.results = Results::default();
            self.asked = Some(asked);
            return;
        }
        let (send, receive) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let open = open.map(|(p, d)| Arc::new(Doc::of(p, d)));
        let (index, stop, ctx) = (Arc::clone(index), Arc::clone(&cancel), ctx.clone());
        let within = self.folder.clone();
        let started = std::thread::Builder::new()
            .name("feuillet-search".to_owned())
            .spawn(move || {
                let within = within.as_deref();
                let found = index.search_in(within, &query, open.as_ref(), MAX_ROWS, &stop);
                if let Some(hits) = found {
                    let _ = send.send(results(&index, &hits));
                    ctx.request_repaint();
                }
            });
        if started.is_ok() {
            self.job = Some(Job {
                cancel,
                results: receive,
            });
            self.asked = Some(asked);
        }
    }

    /// Returns the match chosen.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        tokens: &Tokens,
        index: Option<&Arc<Index>>,
        open: Option<(&Path, &Document)>,
    ) -> Option<Place> {
        let focus = std::mem::take(&mut self.focus_pending);
        ui.strong(tr("Search in folder"));
        ui.separator();
        let Some(index) = index else {
            ui.label(RichText::new(tr("Choose a library folder first.")).color(tokens.muted));
            return None;
        };
        let hint = match self.folder {
            Some(_) => tr("Search in this folder"),
            None => tr("Search in all documents"),
        };
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .hint_text(hint)
                .desired_width(f32::INFINITY)
                .return_key(None)
                .event_filter(EventFilter {
                    tab: false,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: false,
                }),
        );
        ui.ctx().accesskit_node_builder(field.id, |n| {
            n.set_label(hint);
        });
        if focus {
            field.request_focus();
        }
        // Always said, as it stays until changed.
        if let Some(dir) = &self.folder {
            let inside = dir.strip_prefix(index.root()).unwrap_or(dir);
            let mut everywhere = false;
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("{} {}", tr("Only in"), inside.display()));
                everywhere = ui.button(tr("Search everywhere")).clicked();
            });
            if everywhere {
                self.folder = None;
                field.request_focus();
            }
        }
        ui.horizontal_wrapped(|ui| {
            crate::theme::outline_choices(ui);
            ui.checkbox(&mut self.opts.exact, tr("Match case and accents"));
            ui.checkbox(&mut self.opts.whole_word, tr("Whole words"));
        });
        self.update(ui.ctx(), index, open);

        let status = if self.query.is_empty() {
            String::new()
        } else if !index.complete {
            tr("Reading the library…").to_owned()
        } else if self.job.is_some() {
            tr("Searching…").to_owned()
        } else if self.results.matches == 0 {
            tr("Nothing found.").to_owned()
        } else {
            let (m, d) = (self.results.matches, self.results.documents);
            let mut s = format!("{m} {}, {d} {}", tr("matches"), tr("documents"));
            if m > MAX_ROWS {
                s.push_str(&format!(" ({} {MAX_ROWS})", tr("showing the first")));
            }
            s
        };
        // Always a line, so the results don't move while typing.
        let status = ui.label(RichText::new(status).color(tokens.muted));
        ui.ctx().accesskit_node_builder(status.id, |n| {
            n.set_live(egui::accesskit::Live::Polite);
        });
        let mut chosen = None;
        if field.has_focus() {
            // Taken here: the row that gets focus in this frame must not see the same key.
            let take = |key| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
            let (down, enter) = (take(Key::ArrowDown), take(Key::Enter));
            // Not the results of an earlier query.
            let current = self.job.is_none();
            if down {
                self.list.focus_first();
            } else if enter && current {
                let first = self.results.groups.first().and_then(|g| g.rows.first());
                chosen = first.map(|r| r.place.clone());
            }
        }
        let (picked, leave) = ui
            .push_id(hits::list_id("search"), |ui| {
                self.list.show(ui, tokens, &self.results.groups)
            })
            .inner;
        if leave {
            field.request_focus();
        }
        chosen.or(picked)
    }
}
