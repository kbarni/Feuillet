//! Managing the library's files: choosing the folder, favourites, renaming a document (and the links to
//! it) and moving one to the trash.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use egui::{Key, Panel, RichText, Ui};
use feuillet_store::relink::{self, Names};
use feuillet_store::session::Status;
use feuillet_store::{OpenFile, Saved};

use crate::app::App;
use crate::i18n::tr;

/// Moves a file to the trash. The system's one in the app; tests have their own.
pub type Trash = fn(&Path) -> std::io::Result<()>;

/// For an app without one: refuses.
pub(crate) fn no_trash(_: &Path) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// The new name of a document, being typed.
#[derive(Debug)]
pub(crate) struct Renaming {
    path: PathBuf,
    name: String,
    error: Option<String>,
    focus: bool,
}

/// Documents whose links have the old name of a renamed one.
#[derive(Debug)]
pub(crate) struct Relink {
    docs: Vec<(PathBuf, Names)>,
}

impl Relink {
    pub(crate) fn question(&self) -> String {
        format!(
            "{} ({}).",
            tr("Documents link to it by its old name"),
            self.docs.len()
        )
    }
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

impl App {
    /// Asks for the library folder.
    pub(crate) fn choose_library(&mut self) {
        let mut dialog = rfd::FileDialog::new().set_title(tr("Choose the library folder"));
        if let Some(root) = self.library_root() {
            dialog = dialog.set_directory(root);
        }
        if let Some(root) = dialog.pick_folder() {
            self.open_library(&root);
        }
    }

    /// Makes `root` the library, and opens its document used last.
    pub fn open_library(&mut self, root: &Path) {
        if self.library_root().as_deref() == Some(root) {
            return;
        }
        if !root.is_dir() {
            self.set_notice(format!(
                "{} {}",
                tr("This folder can't be found:"),
                root.display()
            ));
            return;
        }
        if !self.leave_document() {
            return;
        }
        self.set_library(root.to_path_buf());
        let last = self
            .prefs()
            .and_then(|p| p.recent.iter().find(|r| r.starts_with(root) && r.is_file()))
            .cloned();
        if let Some(last) = last {
            self.open(&last);
        }
        self.view.focus();
    }

    /// Adds a document to the favourites, or takes it out.
    pub fn toggle_favourite(&mut self, path: &Path) {
        self.change_prefs(|p| p.toggle_favourite(path));
    }

    /// Asks for a new name for a document.
    pub(crate) fn ask_name(&mut self, path: &Path) {
        self.renaming = Some(Renaming {
            path: path.to_path_buf(),
            name: stem(path),
            error: None,
            focus: true,
        });
    }

    /// Renames a document in its folder, with its versions. Then offers to change the links to it.
    pub fn rename_document(&mut self, old: &Path, name: &str) -> Result<PathBuf, String> {
        let is_open = self.path() == Some(old);
        if is_open {
            self.flush(0.0);
        }
        let versions = self.history().map(|h| h.folder(old));
        let new = feuillet_store::rename(old, name).map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => tr("Another document has this name.").to_owned(),
            std::io::ErrorKind::InvalidFilename => {
                tr("A document can't have this name.").to_owned()
            }
            _ => e.to_string(),
        })?;
        if new == old {
            return Ok(new);
        }
        if is_open {
            self.document_moved(&new);
        }
        self.set_notice_opt(None);
        if let (Some(h), Some(from)) = (self.history(), versions)
            && let Err(e) = h.moved(&from, &new)
        {
            let what = tr("The earlier versions didn't follow the new name");
            self.set_notice(format!("{what}: {e}"));
        }
        self.change_prefs(|p| p.moved(old, Some(&new)));
        let docs = self.links.moved(old, &new);
        self.relink = (!docs.is_empty()).then_some(Relink { docs });
        self.refresh_library();
        self.links.refresh();
        Ok(new)
    }

    /// The answer to [`Relink::question`]. Each document changed has a version kept first.
    pub(crate) fn answer_relink(&mut self, update: bool) {
        let Some(relink) = self.relink.take().filter(|_| update) else {
            return;
        };
        self.flush(0.0);
        let mut left = Vec::new();
        for (path, names) in relink.docs {
            if !self.relink_document(&path, &names) {
                left.push(stem(&path));
            }
        }
        self.links.refresh();
        if !left.is_empty() {
            let what = tr("The links in these documents could not be changed:");
            self.set_notice(format!("{what} {}.", left.join(", ")));
        }
    }

    fn relink_document(&self, path: &Path, names: &Names) -> bool {
        let Ok((mut file, text)) = OpenFile::open(path) else {
            return false;
        };
        let Some(new) = relink::relink(&text, names) else {
            return false;
        };
        if let Some(h) = self.history()
            && h.take(path, &text, SystemTime::now()).is_err()
        {
            return false;
        }
        // The open document's own session sees the change and loads it.
        matches!(file.save(&new), Ok(Saved::Written | Saved::Unchanged))
    }

    /// Moves a document to the trash. Its versions stay.
    pub fn trash_document(&mut self, path: &Path) {
        if self.path() == Some(path) && !self.leave_document() {
            return;
        }
        let name = stem(path);
        match (self.trash)(path) {
            Ok(()) => {
                if self.path() == Some(path) {
                    self.forget_document();
                }
                self.change_prefs(|p| p.moved(path, None));
                self.refresh_library();
                self.links.refresh();
                self.set_notice(format!("“{name}” {}", tr("is in the trash.")));
            }
            Err(e) => {
                let what = tr("Not moved to the trash:");
                self.set_notice(format!("{what} “{name}” ({e})"));
            }
        }
    }

    /// Saves the open document and keeps its version. False, saying why, when it has edits that can't be
    /// saved: it must stay open.
    fn leave_document(&mut self) -> bool {
        self.close_document(0.0);
        let saved = self
            .session_status()
            .is_none_or(|s| matches!(s, Status::Saved | Status::Missing));
        if !saved {
            let why = tr("The open document has changes that aren't saved.");
            self.set_notice(why.to_owned());
        }
        saved
    }

    /// The field for a document's new name, above the page.
    pub(crate) fn rename_bar(&mut self, ui: &mut Ui) {
        let Some(r) = &mut self.renaming else { return };
        let (mut done, mut cancel) = (false, false);
        Panel::top("rename").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let label = ui.label(RichText::new(tr("New name")).strong());
                let field = ui
                    .add(egui::TextEdit::singleline(&mut r.name).desired_width(320.0))
                    .labelled_by(label.id);
                if std::mem::take(&mut r.focus) {
                    field.request_focus();
                    select_all(ui, field.id, &r.name);
                }
                if field.changed() {
                    r.error = None;
                }
                done = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                cancel = ui.input(|i| i.key_pressed(Key::Escape));
                done |= ui.button(tr("Rename")).clicked();
                cancel |= ui.button(tr("Cancel")).clicked();
                if let Some(e) = &r.error {
                    ui.label(RichText::new(e).color(ui.visuals().error_fg_color));
                }
            });
        });
        if cancel {
            self.renaming = None;
            self.view.focus();
        } else if done && let Some(mut r) = self.renaming.take() {
            match self.rename_document(&r.path, r.name.trim()) {
                // The question about links takes the focus.
                Ok(_) if self.relink.is_none() => self.view.focus(),
                Ok(_) => {}
                Err(e) => {
                    r.error = Some(e);
                    r.focus = true;
                    self.renaming = Some(r);
                }
            }
        }
    }
}

/// Selects the whole text of a field, so typing replaces it.
pub(crate) fn select_all(ui: &Ui, id: egui::Id, text: &str) {
    use egui::text::{CCursor, CCursorRange};
    let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
    let end = CCursor::new(text.chars().count());
    state
        .cursor
        .set_char_range(Some(CCursorRange::two(CCursor::default(), end)));
    state.store(ui.ctx(), id);
}
