//! Managing the library's files: choosing the folder, favourites, renaming and moving documents and folders (and
//! the links to them), and moving them to the trash.

use std::path::{Path, PathBuf};

use egui::{Key, Panel, RichText, Ui};
use feuillet_store::moves::{self, To, relocate};
use feuillet_store::relink::{self, Names};
use feuillet_store::session::Status;

use crate::app::App;
use crate::i18n::tr;

/// Moves a file to the trash. The system's one in the app; tests have their own.
pub type Trash = fn(&Path) -> std::io::Result<()>;

/// For an app without one: refuses.
pub(crate) fn no_trash(_: &Path) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// The new name of a document or a folder, being typed.
#[derive(Debug)]
pub(crate) struct Renaming {
    path: PathBuf,
    name: String,
    error: Option<String>,
    focus: bool,
}

/// Documents whose links lead to where something was before it was renamed or moved.
#[derive(Debug)]
pub(crate) struct Relink {
    moved: bool,
    docs: Vec<(PathBuf, Names)>,
}

impl Relink {
    pub(crate) fn question(&self) -> String {
        format!(
            "{} ({}).",
            if self.moved {
                tr("Other documents link to its old place")
            } else {
                tr("Documents link to it by its old name")
            },
            self.docs.len()
        )
    }
}

/// The name shown: without `.md` for a document.
pub(crate) fn stem(path: &Path) -> String {
    let name = if path.is_dir() {
        path.file_name()
    } else {
        path.file_stem()
    };
    name.map_or_else(String::new, |s| s.to_string_lossy().into_owned())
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

    /// Asks for a new name for a document or a folder.
    pub(crate) fn ask_name(&mut self, path: &Path) {
        self.renaming = Some(Renaming {
            path: path.to_path_buf(),
            name: stem(path),
            error: None,
            focus: true,
        });
    }

    /// Renames a document or a folder in its place. Then offers to change the links to it.
    pub fn rename_document(&mut self, old: &Path, name: &str) -> Result<PathBuf, String> {
        self.relocate(old, To::Name(name))
    }

    /// Moves a document or a folder to the folder `dir`. Then offers to change the links to it.
    pub fn move_to(&mut self, old: &Path, dir: &Path) -> Result<PathBuf, String> {
        self.relocate(old, To::Folder(dir))
    }

    fn relocate(&mut self, old: &Path, to: To<'_>) -> Result<PathBuf, String> {
        if self.relink.is_some() {
            // Another move would lose the question, and the links with it.
            return Err(tr("Answer the question about the links first.").to_owned());
        }
        let open = self.path().filter(|p| p.starts_with(old));
        let open = open.map(Path::to_path_buf);
        if open.is_some() {
            self.flush(0.0);
        }
        let index = self.links.index.clone();
        let moved = relocate(old, to, index.as_deref(), self.history());
        let moved = moved.map_err(|e| moves::trouble(&e, old, to))?;
        let new = moved.path;
        if new == old {
            return Ok(new);
        }
        if let Some(open) = open {
            self.document_moved(&feuillet_store::moved_path(&open, old, &new));
        }
        self.set_notice_opt(None);
        if let Some(e) = moved.history_error {
            let what = tr("The earlier versions didn't follow");
            self.set_notice(format!("{what}: {e}"));
        }
        self.change_prefs(|p| p.moved(old, Some(&new)));
        self.links.moved(old, &new);
        self.change_links(moved.own);
        self.relink = (!moved.others.is_empty()).then_some(Relink {
            moved: matches!(to, To::Folder(_)),
            docs: moved.others,
        });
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
        self.change_links(relink.docs);
        self.links.refresh();
    }

    /// Changes links in documents. The open one's own session sees the change and loads it.
    fn change_links(&mut self, docs: Vec<(PathBuf, Names)>) {
        let left: Vec<String> = docs
            .iter()
            .filter(|(path, names)| !relink::apply(path, names, self.history()))
            .map(|(path, _)| stem(path))
            .collect();
        if !left.is_empty() {
            let what = tr("The links and pictures in these documents could not be changed:");
            self.set_notice(format!("{what} {}.", left.join(", ")));
        }
    }

    /// Moves a document to the trash, or asks first for a folder.
    pub(crate) fn ask_trash(&mut self, path: &Path) {
        if path.is_dir() {
            let text = moves::trash_question(path, self.links.index.as_deref());
            self.trashing = Some((path.to_path_buf(), text));
        } else {
            self.trash_document(path);
        }
    }

    /// The answer to the question about a folder.
    pub(crate) fn answer_trash(&mut self, yes: bool) {
        if let Some((path, _)) = self.trashing.take().filter(|_| yes) {
            self.trash_document(&path);
        }
    }

    /// Moves a document, or a folder with all it holds, to the trash. The versions stay.
    pub fn trash_document(&mut self, path: &Path) {
        let open = self.path().is_some_and(|p| p.starts_with(path));
        if open && !self.leave_document() {
            return;
        }
        let name = stem(path);
        match (self.trash)(path) {
            Ok(()) => {
                if open {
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
