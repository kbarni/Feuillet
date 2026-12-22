//! The backlinks panel (`Ctrl+Shift+L`): the documents that link to the open one, with the text around each
//! link. Enter or a click opens the document at the link.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{RichText, Ui};
use feuillet_store::Index;

use crate::hits::{self, Group, HitList, Place, Row};
use crate::i18n::tr;
use crate::theme::Tokens;

#[derive(Debug, Default)]
pub struct Backlinks {
    list: HitList,
    /// The groups for a document, as of an index.
    cache: Option<(Arc<Index>, PathBuf, Vec<Group>)>,
}

/// What the user did in a side panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Open(Place),
    Close,
}

/// The links to `path`, by the document they are in.
pub fn groups(index: &Index, path: &Path) -> Vec<Group> {
    let mut out: Vec<(PathBuf, Group)> = Vec::new();
    for (doc, link) in index.backlinks(path) {
        let place = Place {
            path: doc.path.clone(),
            block: link.block,
            start: link.start,
            end: link.end,
        };
        let text = doc.blocks.get(link.block).map_or("", String::as_str);
        let row = Row::new(place, text, Some(link.to.shown()));
        match out.last_mut() {
            Some((p, g)) if *p == doc.path => g.rows.push(row),
            _ => out.push((
                doc.path.clone(),
                Group {
                    name: doc.name.clone(),
                    detail: folder(index, &doc.path),
                    rows: vec![row],
                },
            )),
        }
    }
    out.into_iter().map(|(_, g)| g).collect()
}

/// The folder of a document inside the library ("" at the top).
pub fn folder(index: &Index, path: &Path) -> String {
    path.parent()
        .and_then(|p| p.strip_prefix(index.root()).ok())
        .map(|p| p.display().to_string())
        .unwrap_or_default()
}

impl Backlinks {
    /// Moves keyboard focus to the first link on the next frame.
    pub fn focus(&mut self) {
        self.list.focus_first();
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        tokens: &Tokens,
        index: Option<&Arc<Index>>,
        path: Option<&Path>,
    ) -> Option<Action> {
        if hits::title(ui, tr("Linked from")) {
            return Some(Action::Close);
        }
        let (Some(index), Some(path)) = (index, path) else {
            ui.label(
                RichText::new(tr("Links need a document in a library folder.")).color(tokens.muted),
            );
            return None;
        };
        let fresh =
            |(i, p, _): &(Arc<Index>, PathBuf, Vec<Group>)| Arc::ptr_eq(i, index) && p == path;
        if !self.cache.as_ref().is_some_and(fresh) {
            self.cache = Some((Arc::clone(index), path.to_path_buf(), groups(index, path)));
        }
        let groups = self.cache.as_ref().map_or(&[][..], |(_, _, g)| g);
        if groups.is_empty() {
            let text = if index.complete {
                tr("No document links here yet. Type [[ in another document to link to this one.")
            } else {
                tr("Reading the library…")
            };
            ui.label(RichText::new(text).color(tokens.muted));
            return None;
        }
        let (chosen, _) = ui
            .push_id(hits::list_id("backlinks"), |ui| {
                self.list.show(ui, tokens, groups)
            })
            .inner;
        chosen.map(Action::Open)
    }
}
