//! The library beside the page, and what is done with its files: opening, creating, renaming, moving,
//! the trash, exporting and importing.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

use chrono::Local;
use crossterm::event::{KeyCode, KeyEvent};
use feuillet_core::i18n::tr;
use feuillet_core::keymap::Command;
use feuillet_core::sidebar::{Sidebar, Tab};
use feuillet_interop::{Format, Pictures, Problem, losses_text, problem_text};
use feuillet_store::moves::{self, To, relocate};
use feuillet_store::relink::{self, Names};
use feuillet_store::{Entry, OpenFile, Session, attachments, moved_path, templates};

use crate::app::App;
use crate::keys::Act;
use crate::lists::{Answer, List, Overlay, Question};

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

/// The name shown: without `.md` for a document.
pub(crate) fn stem(path: &Path) -> String {
    let name = if path.is_dir() {
        path.file_name()
    } else {
        path.file_stem()
    };
    name.map_or_else(String::new, |s| s.to_string_lossy().into_owned())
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
        if !self.is_manual(&root) {
            self.change_prefs(|p| p.use_library(&root));
        }
        self.side = Side::default();
        // Its folder is shown.
        let backlinks = self.tabs.backlinks;
        self.tabs = Sidebar::new(Tab::Folder, true);
        self.tabs.backlinks = backlinks;
        self.side.read(&root);
        self.library = Some(root);
    }

    /// Whether this is in the copy of the manual, which isn't remembered as the user's own folders are.
    pub(crate) fn is_manual(&self, path: &Path) -> bool {
        self.manual.as_ref().is_some_and(|m| path.starts_with(m))
    }

    pub(crate) fn open_manual(&mut self, now: f64) {
        let Some(dir) = self.manual.clone() else {
            return;
        };
        let copied = feuillet_store::manual::install(&dir, self.history.as_ref());
        // Libraries are known by their real path.
        let opened = copied
            .and_then(std::fs::canonicalize)
            .map_err(|e| e.to_string())
            .and_then(|start| {
                let dir = start.parent().map_or(dir, Path::to_path_buf);
                self.manual = Some(dir.clone());
                self.open_library(&dir, now).map(|()| start)
            });
        match opened {
            Ok(start) => {
                if self.load(&start, now) {
                    self.say(tr("This is your copy of the manual, to read and to try things in. To go back to your folder, choose it in the palette (Ctrl+P)."));
                }
            }
            Err(e) => self.say(format!("{} {e}", tr("Can't open the manual:"))),
        }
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

    pub(crate) fn ask_template(&mut self) {
        let Some(root) = &self.library else {
            self.say(tr("Choose a library folder first."));
            return;
        };
        let list = List::Templates(templates::templates(root));
        self.open_list(tr("New document from a template"), true, list);
    }

    /// Makes a document from a template at the top of the library, and opens it.
    pub fn new_from_template(
        &mut self,
        template: &Path,
        name: &str,
        now: f64,
    ) -> Result<(), String> {
        let Some(root) = self.library.clone() else {
            return Err(tr("Choose a library folder first.").to_owned());
        };
        if self.path() == Some(template) {
            // With what was just typed in it.
            self.flush(now);
        }
        let name = name.trim();
        let made = templates::create(&root, template, name, Local::now().naive_local());
        let made = made.map_err(|e| moves::trouble(&e, template, To::Name(name)))?;
        self.files_changed();
        if self.open(&made.path, now) && made.links_left {
            self.say(templates::links_left_text());
        }
        Ok(())
    }

    pub(crate) fn keep_as_template(&mut self) {
        let (Some(root), Some(path)) = (&self.library, self.path()) else {
            self.say(tr("Choose a library folder first."));
            return;
        };
        let text = feuillet_md::write(self.page.editor.doc());
        match templates::keep(root, path, text) {
            Ok(made) => {
                self.files_changed();
                let mut said = templates::kept_text(&made);
                if made.links_left {
                    said = format!("{said} {}", templates::links_left_text());
                }
                self.say(said);
            }
            Err(e) => self.say(format!("{} {e}", tr("The template wasn't saved:"))),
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

    /// What a command is about: the library's row with the keyboard, or the open document.
    pub(crate) fn chosen_row(&self) -> Option<PathBuf> {
        if self.in_folder() {
            return self.side.current().map(|e| e.path.clone());
        }
        self.path().map(Path::to_path_buf)
    }

    /// Renames a document or a folder in its place. Then offers to change the links to it.
    pub fn rename_document(&mut self, old: &Path, name: &str, now: f64) -> Result<(), String> {
        self.relocate(old, To::Name(name), now)
    }

    /// Asks for the folder to move a document or a folder to.
    pub(crate) fn ask_place(&mut self, path: &Path) {
        let Some(root) = self.library.clone().filter(|r| path.starts_with(r)) else {
            self.say(tr("Only what is in the library folder can be moved."));
            return;
        };
        let title = format!("{} “{}” {}", tr("Move"), stem(path), tr("to"));
        let list = List::Move {
            path: path.to_path_buf(),
            folders: feuillet_store::library::folders(&root),
        };
        self.open_list(&title, true, list);
    }

    /// Moves a document or a folder to the folder `dir`. Then offers to change the links to it.
    pub fn move_to(&mut self, old: &Path, dir: &Path, now: f64) -> Result<(), String> {
        self.relocate(old, To::Folder(dir), now)
    }

    fn relocate(&mut self, old: &Path, to: To<'_>, now: f64) -> Result<(), String> {
        let open = self.path().filter(|p| p.starts_with(old));
        let open = open.map(Path::to_path_buf);
        if open.is_some() {
            self.flush(now);
        }
        let index = self.links.index.as_deref();
        let moved = relocate(old, to, index, self.history.as_ref());
        let moved = moved.map_err(|e| moves::trouble(&e, old, to))?;
        let new = moved.path;
        if new == old {
            return Ok(());
        }
        if let (Some(s), Some(open)) = (self.session.as_mut(), open) {
            s.moved_to(&moved_path(&open, old, &new));
        }
        if let Some(e) = moved.history_error {
            self.say(format!("{}: {e}", tr("The earlier versions didn't follow")));
        }
        self.change_prefs(|p| p.moved(old, Some(&new)));
        self.links.moved(old, &new);
        self.change_links(moved.own);
        self.files_changed();
        self.side.show(&new);
        let docs = moved.others;
        if !docs.is_empty() {
            let what = match to {
                To::Name(_) => tr("Documents link to it by its old name"),
                To::Folder(_) => tr("Other documents link to its old place"),
            };
            let text = format!("{what} ({}).", docs.len());
            let q = Question::new(&text, vec![(tr("Update the links"), Answer::Relink(docs))]);
            self.overlay = Some(Overlay::Question(q.or(tr("Leave them"))));
        }
        Ok(())
    }

    /// Changes the links to something renamed or moved, as the user agreed.
    pub(crate) fn relink(&mut self, docs: Vec<(PathBuf, Names)>, now: f64) {
        self.flush(now);
        self.change_links(docs);
        self.links.refresh();
    }

    /// Changes links in documents. The open one's own session sees the change and loads it.
    fn change_links(&mut self, docs: Vec<(PathBuf, Names)>) {
        let history = self.history.as_ref();
        let left: Vec<String> = docs
            .iter()
            .filter(|(path, names)| !relink::apply(path, names, history))
            .map(|(path, _)| stem(path))
            .collect();
        if !left.is_empty() {
            let what = tr("The links and pictures in these documents could not be changed:");
            self.say(format!("{what} {}.", left.join(", ")));
        }
    }

    /// Moves a document to the trash, or asks first for a folder.
    pub(crate) fn ask_trash(&mut self, path: &Path, now: f64) {
        if !path.is_dir() {
            self.trash_document(path, now);
            return;
        }
        let text = moves::trash_question(path, self.links.index.as_deref());
        let yes = (
            tr("Move it to the trash"),
            Answer::Trash(path.to_path_buf()),
        );
        let q = Question::new(&text, vec![yes]).or(tr("Keep the folder"));
        self.overlay = Some(Overlay::Question(q));
    }

    /// Moves a document, or a folder with all it holds, to the trash. The versions stay.
    pub(crate) fn trash_document(&mut self, path: &Path, now: f64) {
        let is_open = self.path().is_some_and(|p| p.starts_with(path));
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
        let doc = self.page.editor.doc();
        let whole = match self.path() {
            Some(file) => feuillet_store::book::whole(doc, file, library.as_deref()),
            None => feuillet_store::book::Whole {
                doc: doc.clone(),
                missing: Vec::new(),
            },
        };
        let result = feuillet_interop::export(&whole.doc, format, &load)
            .map_err(|e| e.to_string())
            .and_then(|mut out| {
                if !whole.missing.is_empty() {
                    out.problems.push(Problem::MissingParts(whole.missing));
                }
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
