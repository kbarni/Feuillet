//! The library beside the page, and what is done with its files: opening, creating, renaming, moving to
//! the trash, exporting and importing.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crossterm::event::{KeyCode, KeyEvent};
use feuillet_core::i18n::tr;
use feuillet_core::keymap::Command;
use feuillet_core::sidebar::{Sidebar, Tab};
use feuillet_interop::{Format, Pictures, losses_text, problem_text};
use feuillet_store::relink::{self, Names};
use feuillet_store::{Entry, OpenFile, Saved, Session, attachments};

use crate::app::App;
use crate::keys::Act;
use crate::lists::{Answer, Overlay, Question};

/// For an app without a trash: refuses.
pub fn no_trash(_: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// The library's tree.
#[derive(Debug, Default)]
pub struct Side {
    entries: Vec<Entry>,
    closed: HashSet<PathBuf>,
    /// The row the keys act on, among those shown.
    pub selected: usize,
    /// The first row drawn.
    pub top: usize,
    /// The sidebar has the keyboard, whatever its tab.
    pub focused: bool,
    /// The folder must be read again.
    pub stale: bool,
}

impl Side {
    /// The rows not in a closed folder.
    pub fn shown(&self) -> impl Iterator<Item = &Entry> {
        let open = |e: &&Entry| !e.path.ancestors().skip(1).any(|a| self.closed.contains(a));
        self.entries.iter().filter(open)
    }

    pub fn is_closed(&self, e: &Entry) -> bool {
        self.closed.contains(&e.path)
    }

    pub fn documents(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| !e.is_dir)
    }

    pub fn current(&self) -> Option<&Entry> {
        self.shown().nth(self.selected)
    }

    /// Puts the selection on a document, opening the folders it is in.
    pub fn show(&mut self, path: &Path) {
        for a in path.ancestors().skip(1) {
            self.closed.remove(a);
        }
        let row = self.shown().position(|e| e.path == path);
        self.selected = row.unwrap_or(self.selected);
    }

    pub fn move_by(&mut self, rows: isize) {
        let last = self.shown().count().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(rows).min(last);
    }

    fn read(&mut self, root: &Path) {
        self.stale = false;
        let entries = feuillet_store::scan(root);
        if entries == self.entries {
            return;
        }
        let was = self.current().map(|e| e.path.clone());
        self.entries = entries;
        let row = was.and_then(|p| self.shown().position(|e| e.path == p));
        self.selected = row.unwrap_or(self.selected);
        self.move_by(0);
    }
}

pub(crate) fn stem(path: &Path) -> String {
    path.file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

/// Keeps the pictures of an imported document in the attachments of the document in `dir`.
struct Attached<'a> {
    dir: &'a Path,
    /// What the files are named after.
    name: &'a str,
    /// The folder of the page being imported, whose pictures are files next to it.
    from: Option<&'a Path>,
}

impl Pictures for Attached<'_> {
    fn load(&self, path: &str) -> Option<Vec<u8>> {
        feuillet_interop::load_from(self.from?)(path)
    }

    fn save(&mut self, extension: &str, bytes: &[u8]) -> Option<String> {
        let name = format!("{}.{extension}", self.name);
        feuillet_store::is_picture(Path::new(&name))
            .then(|| feuillet_store::attach_bytes(self.dir, &name, bytes).ok())?
    }
}

impl App {
    pub(crate) fn set_library(&mut self, root: PathBuf) {
        self.change_prefs(|p| p.use_library(&root));
        self.side = Side::default();
        // Its folder is shown.
        let backlinks = self.tabs.backlinks;
        self.tabs = Sidebar::new(Tab::Folder, true);
        self.tabs.backlinks = backlinks;
        self.side.read(&root);
        self.library = Some(root);
    }

    /// Reads the folder again if it may have changed.
    pub(crate) fn refresh_side(&mut self) {
        if let Some(root) = self.library.as_ref().filter(|_| self.side.stale) {
            self.side.read(root);
        }
    }

    /// After Feuillet changed a file itself.
    fn files_changed(&mut self) {
        self.side.stale = true;
        self.refresh_side();
        self.links.refresh();
    }

    // ---- the library's keys ---------------------------------------------------------------------------

    pub(crate) fn side_key(&mut self, k: &KeyEvent, act: Option<Act>, now: f64) {
        let row = self.side.current().cloned();
        match k.code {
            KeyCode::Up if k.modifiers.is_empty() => self.side.move_by(-1),
            KeyCode::Down if k.modifiers.is_empty() => self.side.move_by(1),
            KeyCode::PageUp => self.side.move_by(-10),
            KeyCode::PageDown => self.side.move_by(10),
            KeyCode::Home => self.side.move_by(isize::MIN),
            KeyCode::End => self.side.move_by(isize::MAX),
            KeyCode::Enter | KeyCode::Char(' ') if k.modifiers.is_empty() => {
                self.open_row(now);
            }
            KeyCode::Left if k.modifiers.is_empty() => match row {
                Some(e) if e.is_dir && !self.side.is_closed(&e) => {
                    self.side.closed.insert(e.path);
                }
                Some(e) => {
                    let parent = e.path.parent();
                    let at = self
                        .side
                        .shown()
                        .position(|p| Some(p.path.as_path()) == parent);
                    self.side.selected = at.unwrap_or(self.side.selected);
                }
                None => {}
            },
            KeyCode::Right if k.modifiers.is_empty() => {
                if let Some(e) = row {
                    self.side.closed.remove(&e.path);
                }
            }
            KeyCode::Delete => self.run_app(Command::TrashDocument, now),
            _ => {
                if let Some(act) = act {
                    self.run(act, now);
                }
            }
        }
    }

    /// Opens the document of the selected row, or opens or closes its folder.
    fn open_row(&mut self, now: f64) {
        match self.side.current().cloned() {
            Some(e) if e.is_dir => {
                if !self.side.closed.remove(&e.path) {
                    self.side.closed.insert(e.path);
                }
            }
            Some(e) => {
                self.open(&e.path, now);
            }
            None => {}
        }
    }

    pub(crate) fn press_side(&mut self, row: usize, now: f64) {
        let row = self.side.top + row;
        if row < self.side.shown().count() {
            self.side.selected = row;
            self.side.focused = true;
            self.open_row(now);
        }
    }

    // ---- opening and creating -------------------------------------------------------------------------

    /// Opens a document in place of the current one, which is saved first.
    pub(crate) fn load(&mut self, path: &Path, now: f64) -> bool {
        if !self.leave_document(now) {
            return false;
        }
        match Session::open(path) {
            Ok(opened) => {
                self.show(Some(opened));
                self.side.focused = false;
                true
            }
            Err(e) => {
                self.say(format!("{} {}: {e}", tr("Can't open"), path.display()));
                false
            }
        }
    }

    pub(crate) fn new_document(&mut self, now: f64) {
        let Some(root) = &self.library else {
            self.say(tr("Choose a library folder first."));
            return;
        };
        let path = feuillet_store::free_name(root, tr("Untitled"));
        if !self.leave_document(now) {
            return;
        }
        self.leave_place();
        match Session::create(&path) {
            Ok(opened) => {
                self.files_changed();
                self.show(Some(opened));
                self.side.focused = false;
            }
            Err(e) => self.say(format!("{} {}: {e}", tr("Can't create"), path.display())),
        }
    }

    /// Creates the empty document a link names. Returns its path, or says why it can't.
    pub(crate) fn create_linked(&mut self, name: &str) -> Option<PathBuf> {
        let index = self.links.index.as_ref()?;
        let Some(path) = index.new_path(name, self.path()) else {
            self.say(format!("{} {name}", tr("A document can't have this name:")));
            return None;
        };
        let made = path.parent().map_or(Ok(()), std::fs::create_dir_all);
        // A file that appeared meanwhile is used as it is.
        let made = made.and_then(|()| match OpenFile::create(&path) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => Err(e),
            _ => Ok(()),
        });
        if let Err(e) = made {
            self.say(format!("{} {}: {e}", tr("Can't create"), path.display()));
            return None;
        }
        self.files_changed();
        Some(path)
    }

    /// Makes `root` the library, and opens its document used last.
    pub fn open_library(&mut self, root: &Path, now: f64) -> Result<(), String> {
        let root = std::fs::canonicalize(root).map_err(|e| e.to_string())?;
        if !root.is_dir() {
            return Err(tr("This isn't a folder.").to_owned());
        }
        if self.library.as_ref() == Some(&root) {
            return Ok(());
        }
        if !self.leave_document(now) {
            return Err(tr("The open document has changes that aren't saved.").to_owned());
        }
        let last = self.prefs().and_then(|p| {
            let mut recent = p.recent.iter();
            recent
                .find(|r| r.starts_with(&root) && r.is_file())
                .cloned()
        });
        self.set_library(root);
        if !last.is_some_and(|l| self.load(&l, now)) {
            self.show(None);
            self.focus_folder();
        }
        Ok(())
    }

    // ---- renaming and the trash -----------------------------------------------------------------------

    /// The document a command is about: the library's row with the keyboard, or the open one.
    pub(crate) fn chosen_document(&self) -> Option<PathBuf> {
        if self.in_folder() {
            let row = self.side.current().filter(|e| !e.is_dir);
            return row.map(|e| e.path.clone());
        }
        self.path().map(Path::to_path_buf)
    }

    /// Renames a document in its folder, with its versions. Then offers to change the links to it.
    pub fn rename_document(&mut self, old: &Path, name: &str, now: f64) -> Result<(), String> {
        let is_open = self.path() == Some(old);
        if is_open {
            self.flush(now);
        }
        let versions = self.history.as_ref().map(|h| h.folder(old));
        let new = feuillet_store::rename(old, name).map_err(|e| match e.kind() {
            io::ErrorKind::AlreadyExists => tr("Another document has this name.").to_owned(),
            io::ErrorKind::InvalidFilename => tr("A document can't have this name.").to_owned(),
            _ => e.to_string(),
        })?;
        if new == old {
            return Ok(());
        }
        if let Some(s) = self.session.as_mut().filter(|_| is_open) {
            s.moved_to(&new);
        }
        if let (Some(h), Some(from)) = (&self.history, versions)
            && let Err(e) = h.moved(&from, &new)
        {
            let what = tr("The earlier versions didn't follow the new name");
            self.say(format!("{what}: {e}"));
        }
        self.change_prefs(|p| p.moved(old, Some(&new)));
        self.links.moved(old, &new);
        let index = self.links.index.as_ref();
        let docs = index.map_or_else(Vec::new, |i| relink::affected(i, old, &new));
        self.files_changed();
        self.side.show(&new);
        if !docs.is_empty() {
            let what = tr("Documents link to it by its old name");
            let text = format!("{what} ({}).", docs.len());
            let q = Question::new(&text, vec![(tr("Update the links"), Answer::Relink(docs))]);
            self.overlay = Some(Overlay::Question(q.or(tr("Leave them"))));
        }
        Ok(())
    }

    /// Changes the links to a renamed document. Each document changed has a version kept first.
    pub(crate) fn relink(&mut self, docs: Vec<(PathBuf, Names)>, now: f64) {
        self.flush(now);
        let mut left = Vec::new();
        for (path, names) in docs {
            if !self.relink_document(&path, &names) {
                left.push(stem(&path));
            }
        }
        self.links.refresh();
        if !left.is_empty() {
            let what = tr("The links in these documents could not be changed:");
            self.say(format!("{what} {}.", left.join(", ")));
        }
    }

    fn relink_document(&self, path: &Path, names: &Names) -> bool {
        let Ok((mut file, text)) = OpenFile::open(path) else {
            return false;
        };
        let Some(new) = relink::relink(&text, names) else {
            return false;
        };
        if let Some(h) = &self.history
            && h.take(path, &text, SystemTime::now()).is_err()
        {
            return false;
        }
        // The open document's own session sees the change and loads it.
        matches!(file.save(&new), Ok(Saved::Written | Saved::Unchanged))
    }

    /// Moves a document to the trash. Its versions stay.
    pub(crate) fn trash_document(&mut self, path: &Path, now: f64) {
        let is_open = self.path() == Some(path);
        if is_open && !self.leave_document(now) {
            return;
        }
        let name = stem(path);
        match (self.trash)(path) {
            Ok(()) => {
                if is_open {
                    self.show(None);
                    self.focus_folder();
                }
                self.change_prefs(|p| p.moved(path, None));
                self.files_changed();
                self.say(format!("“{name}” {}", tr("is in the trash.")));
            }
            Err(e) => self.say(format!("{} “{name}” ({e})", tr("Not moved to the trash:"))),
        }
    }

    // ---- export and import ----------------------------------------------------------------------------

    /// A path the user typed: `~` is the home folder, and a relative one starts at the document's folder.
    pub(crate) fn typed_path(&self, typed: &str) -> PathBuf {
        let typed = typed.trim();
        let home = std::env::home_dir();
        if let (Some(rest), Some(home)) = (typed.strip_prefix('~'), home)
            && (rest.is_empty() || rest.starts_with(['/', '\\']))
        {
            return home.join(rest.trim_start_matches(['/', '\\']));
        }
        let dir = self.path().and_then(Path::parent);
        match dir.or(self.library.as_deref()) {
            Some(d) => d.join(typed),
            None => PathBuf::from(typed),
        }
    }

    /// The file an export would be, before the user changes it.
    pub(crate) fn export_path(&self, format: Format) -> String {
        let path = self.path().map(|p| p.with_extension(format.extension()));
        path.unwrap_or_default().display().to_string()
    }

    /// Writes the document to `path` with the pictures of its folder and of the library, and says how it
    /// went. Pictures on the web are not fetched.
    pub fn export_to(&mut self, path: &Path, format: Format) {
        let dir = self.path().and_then(Path::parent).map(Path::to_path_buf);
        let library = self.library.clone();
        let load = |dest: &str| {
            let dir = dir.as_deref()?;
            feuillet_interop::load_from(dir)(dest).or_else(|| {
                let file = attachments::locate(dir, library.as_deref(), dest)?;
                std::fs::read(file).ok()
            })
        };
        let result = feuillet_interop::export(self.page.editor.doc(), format, &load)
            .map_err(|e| e.to_string())
            .and_then(|out| {
                feuillet_store::write_atomic(path, &out.bytes)
                    .map(|()| out.problems)
                    .map_err(|e| e.to_string())
            });
        let text = match result {
            Ok(problems) => {
                let mut parts = vec![format!("{} {}.", tr("Exported to"), path.display())];
                parts.extend(problems.iter().map(problem_text));
                parts.join(" ")
            }
            Err(e) => format!("{} {}: {e}", tr("Can't export to"), path.display()),
        };
        self.say(text);
    }

    /// Imports `path` as a new Markdown document, and opens it.
    pub fn import_from(&mut self, path: &Path, now: f64) -> Result<(), String> {
        let format = path
            .extension()
            .and_then(|e| Format::from_extension(&e.to_string_lossy()))
            .filter(|f| f.imports())
            .ok_or_else(|| tr("This kind of file can't be imported.").to_owned())?;
        let beside = self.path().and_then(Path::parent).or(path.parent());
        let dir = self.library.clone().or(beside.map(Path::to_path_buf));
        let dir = dir.ok_or_else(|| tr("Choose a library folder first.").to_owned())?;
        let name = stem(path);
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let mut pictures = Attached {
            dir: &dir,
            name: &name,
            from: path.parent(),
        };
        let imported = feuillet_interop::import(&bytes, format, &mut pictures);
        let imported = imported.map_err(|e| e.to_string())?;
        let to = feuillet_store::free_name(&dir, &name);
        let text = feuillet_md::write(&imported.doc);
        feuillet_store::write_atomic(&to, text.as_bytes()).map_err(|e| e.to_string())?;
        self.files_changed();
        self.open(&to, now);
        let mut parts = vec![format!("{} {}.", tr("Imported as"), stem(&to))];
        parts.extend(losses_text(tr("Not imported:"), &imported.losses));
        self.say(parts.join(" "));
        Ok(())
    }
}
