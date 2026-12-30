//! The app window: the library sidebar, the editor in the middle, a status bar at the bottom, and the
//! open document's file (autosave, changes on disk).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use egui::{CentralPanel, Frame, Panel, RichText, Ui, ViewportCommand};
use feuillet_core::sidebar::{Place, Sidebar, Tab};
use feuillet_core::{Document, Editor};
use feuillet_store::session::{Session, Status};
use feuillet_store::{Daily, History, Prefs};

use crate::about::About;
use crate::assistant::Assistant;
use crate::commands::{self, Command, EguiCommand as _};
use crate::editor::{Count, Desk, EditorView, HtmlClipboard};
use crate::files::{Relink, Renaming, Trash, no_trash};
use crate::fonts::{self, Faces};
use crate::goal::GoalEdit;
use crate::history::{self, HistoryView, Line, changed_lines, legend, show_lines};
use crate::i18n::{mark, tr};
use crate::interop::{Export, Printer, no_printer};
use crate::links::Links;
use crate::map::MapView;
use crate::mover::Mover;
use crate::outline::Outline;
use crate::palette::{Doc, Item, Palette};
use crate::panels::Side;
use crate::properties::{Change, Properties};
use crate::settings::{Settings, Values};
use crate::sidebar::Library;
use crate::source::Source;
use crate::spelling::Spelling;
use crate::templates::TemplateWindow;
use crate::theme::{self, Colours, Tokens};
use crate::update::Updates;
use crate::web::Web;

/// The two versions of a document that conflict, compared.
#[derive(Debug)]
struct Differences {
    /// The revision of the document and the text on disk that were compared.
    of: Option<(u64, String)>,
    lines: Vec<Line>,
    opened: HashSet<usize>,
    limit: usize,
}

impl Differences {
    /// Lines drawn at first, and added on request.
    const PAGE: usize = 200;
}

impl Default for Differences {
    fn default() -> Self {
        Self {
            of: None,
            lines: Vec::new(),
            opened: HashSet::new(),
            limit: Self::PAGE,
        }
    }
}

#[derive(Debug)]
pub struct App {
    pub view: EditorView,
    /// The open document's file; `None` for the sample document or when no document is open.
    pub(crate) session: Option<Session>,
    /// A document is shown (the sample, or an open file).
    has_doc: bool,
    pub(crate) library: Option<Library>,
    /// Preferences and where they are kept; `None` keeps nothing (tests, the sample).
    pub(crate) prefs: Option<(PathBuf, Prefs)>,
    palette: Palette,
    pub(crate) settings: Settings,
    pub(crate) about: About,
    /// The newest version, looked for on the web.
    pub(crate) updates: Updates,
    /// Where the manual is copied; `None` for an app without one (tests, the sample).
    pub(crate) manual: Option<PathBuf>,
    /// The settings in use.
    pub(crate) values: Values,
    pub(crate) spelling: Spelling,
    pub(crate) assistant: Assistant,
    /// The sidebar: its tabs, and which one is shown.
    pub(crate) side: Side,
    pub(crate) outline: Outline,
    pub(crate) properties: Properties,
    /// Where the documents' earlier versions are kept; `None` keeps none (tests, the sample).
    history: Option<History>,
    /// The version history, shown in place of the page.
    pub(crate) history_view: Option<HistoryView>,
    /// The document's Markdown, shown in place of the page.
    pub(crate) source: Option<Source>,
    /// The document as a mind map, shown in place of the page.
    pub(crate) map: Option<MapView>,
    /// The library's index, and what uses it (links, backlinks, search).
    pub(crate) links: Links,
    /// The open document's bibliography.
    pub(crate) citations: feuillet_interop::bibliography::Reader,
    /// A message for the user (an error opening a file).
    notice: Option<String>,
    /// The user is asked whether to quit with edits that can't be saved, and said yes.
    quitting: bool,
    quit_anyway: bool,
    /// The exports and prints being made, and whether the window closes once they are.
    pub(crate) exports: Vec<Export>,
    close_after: bool,
    /// The version on disk compared with the document, while the user looks at it.
    conflict: Option<Differences>,
    title: String,
    /// Words and characters shown in the status bar: the document's, and the selection's if there is one.
    counts: (Count, Option<Count>),
    /// A document's new name, being typed.
    pub(crate) renaming: Option<Renaming>,
    /// The words written today, for the daily goal.
    pub(crate) daily: Daily,
    /// The document's word goal or the daily one, being typed.
    pub(crate) goal: Option<GoalEdit>,
    /// Links to change after a renaming, if the user wants.
    pub(crate) relink: Option<Relink>,
    /// The folder the user may want in the trash, and the question about it.
    pub(crate) trashing: Option<(PathBuf, String)>,
    pub(crate) mover: Option<Mover>,
    /// The window that makes a document from a template.
    pub(crate) template: Option<TemplateWindow>,
    /// The sidebar's row that had the keyboard when the palette opened: its commands act on it.
    palette_row: Option<PathBuf>,
    /// Moves files to the trash; refuses until the app sets the system's one.
    pub trash: Trash,
    /// Prints a PDF; refuses until the app sets the system's way.
    pub printer: Printer,
    frame_ms: f32,
    /// The page's font faces, once [`App::apply_fonts`] ran.
    faces: Option<Faces>,
    /// Where pastes look for HTML (handed to each document's editor).
    pub html_clipboard: HtmlClipboard,
    /// Where pictures come from: the file dialog and the clipboard's files (handed over the same way).
    pub desk: Desk,
    /// Fetches the pictures documents show from the web; `None` fetches nothing (tests).
    pub web: Option<Web>,
    /// The autosave writes the file in a thread; `false` until `main` says so (tests).
    pub background_saves: bool,
}

impl App {
    /// An app showing `doc`, with no file: nothing is saved.
    pub fn new(doc: Document) -> Self {
        Self {
            view: EditorView::new(Editor::new(doc)),
            session: None,
            has_doc: true,
            library: None,
            prefs: None,
            palette: Palette::default(),
            settings: Settings::default(),
            about: About::default(),
            updates: Updates::default(),
            manual: None,
            values: Values::default(),
            spelling: Spelling::default(),
            assistant: Assistant::default(),
            side: Side::default(),
            outline: Outline::default(),
            properties: Properties::default(),
            history: None,
            history_view: None,
            source: None,
            map: None,
            links: Links::default(),
            citations: Default::default(),
            notice: None,
            quitting: false,
            quit_anyway: false,
            exports: Vec::new(),
            close_after: false,
            conflict: None,
            title: String::new(),
            counts: Default::default(),
            renaming: None,
            daily: Daily::default(),
            goal: None,
            relink: None,
            trashing: None,
            mover: None,
            template: None,
            palette_row: None,
            trash: no_trash,
            printer: no_printer,
            frame_ms: 0.0,
            faces: None,
            html_clipboard: HtmlClipboard::None,
            desk: Desk::None,
            web: None,
            background_saves: false,
        }
    }

    /// An app on a library folder (or none yet), opening `file` if given. Preferences are read from and
    /// written to `prefs` when given.
    pub fn with_library(
        library: Option<PathBuf>,
        file: Option<PathBuf>,
        prefs: Option<(PathBuf, Prefs)>,
    ) -> Self {
        let mut app = Self::new(Document::from_blocks([(
            feuillet_core::BlockKind::Paragraph,
            String::new(),
        )]));
        app.has_doc = false;
        app.values = prefs
            .as_ref()
            .map(|(_, p)| Values::from(p))
            .unwrap_or_default();
        app.prefs = prefs;
        if let Some(root) = library {
            app.set_library(root);
        }
        if let Some(f) = file {
            app.open(&f);
        }
        app
    }

    /// Loads the fonts the settings ask for. Without this, text is in egui's own (tests).
    pub fn apply_fonts(&mut self, ctx: &egui::Context) {
        self.faces = Some(fonts::install(ctx, self.values.system_fonts));
        ctx.request_repaint();
    }

    /// Keeps earlier versions of the documents in `dir`, from now on.
    pub fn set_history(&mut self, dir: PathBuf) {
        self.history = Some(History::new(dir));
        self.start_history();
    }

    /// Starts the history of the document just opened.
    fn start_history(&mut self) {
        self.show_the_page();
        if let (Some(h), Some(s)) = (&self.history, &mut self.session) {
            s.set_history(h.clone(), &self.view);
        }
    }

    /// The open document's file.
    pub fn path(&self) -> Option<&Path> {
        self.session.as_ref().map(Session::path)
    }

    pub(crate) fn set_library(&mut self, root: PathBuf) {
        if !self.is_manual(&root) {
            self.change_prefs(|p| p.use_library(&root));
        }
        self.library = Some(Library::new(root));
        self.links.search.set_folder(None);
        let backlinks = self.side.state.backlinks;
        self.side.state = Sidebar::new(Tab::Folder, true);
        self.side.state.backlinks = backlinks;
    }

    pub(crate) fn prefs(&self) -> Option<&Prefs> {
        self.prefs.as_ref().map(|(_, p)| p)
    }

    /// Changes the preferences and keeps them.
    pub(crate) fn change_prefs(&mut self, change: impl FnOnce(&mut Prefs)) {
        if let Some((path, p)) = &mut self.prefs {
            let before = p.clone();
            change(p);
            if *p != before {
                let _ = p.save(path);
            }
        }
    }

    pub(crate) fn history(&self) -> Option<&History> {
        self.history.as_ref()
    }

    /// Whether the open document is saved; `None` without a file.
    /// The open document's file was renamed.
    pub(crate) fn document_moved(&mut self, path: &Path) {
        if let Some(s) = &mut self.session {
            s.moved_to(path);
        }
        self.history_view = None;
    }

    /// Shows no document any more: the open one's file is gone.
    pub(crate) fn forget_document(&mut self) {
        self.session = None;
        self.has_doc = false;
        self.show_the_page();
        self.view = EditorView::new(Editor::new(Document::from_blocks([(
            feuillet_core::BlockKind::Paragraph,
            String::new(),
        )])));
    }

    /// Closes what is shown in place of the page.
    pub(crate) fn show_the_page(&mut self) {
        self.history_view = None;
        self.source = None;
        self.map = None;
    }

    fn now(ui: &Ui) -> f64 {
        ui.input(|i| i.time)
    }

    /// Opens a document, after saving the current one; "Go back" returns to it. False when it can't be
    /// opened: the current document stays.
    pub fn open(&mut self, path: &Path) -> bool {
        let here = self.visit();
        let opened = self.load(path);
        if opened {
            self.links.left(here);
        }
        opened
    }

    /// The saved revision of the open document's file, to notice saves.
    pub(crate) fn saved_state(&self) -> Option<(PathBuf, u64)> {
        let s = self.session.as_ref()?;
        Some((s.path().to_path_buf(), s.saved_rev()))
    }

    /// Opens a document in place of the current one, which is saved; if it can't be, it stays.
    pub(crate) fn load(&mut self, path: &Path) -> bool {
        if !self.leave_document() {
            return false;
        }
        match Session::open(path) {
            Ok((session, editor)) => {
                self.view = EditorView::new(editor);
                self.view.scroll_to(0.0);
                self.session = Some(session);
                self.has_doc = true;
                self.notice = None;
                if !self.is_manual(path) {
                    self.change_prefs(|p| p.opened(path));
                }
                self.start_history();
                true
            }
            Err(e) => {
                self.notice = Some(format!("{} {}: {e}", tr("Can't open"), path.display()));
                false
            }
        }
    }

    pub(crate) fn new_document(&mut self) {
        if self.library.is_some() && !self.leave_document() {
            return;
        }
        let Some(lib) = &mut self.library else {
            self.notice = Some(tr("Choose a library folder first.").to_owned());
            return;
        };
        let path = feuillet_store::free_name(&lib.root, tr("Untitled"));
        lib.refresh();
        self.leave_place();
        match Session::create(&path) {
            Ok((session, editor)) => {
                self.view = EditorView::new(editor);
                self.session = Some(session);
                self.has_doc = true;
                self.notice = None;
                if !self.is_manual(&path) {
                    self.change_prefs(|p| p.opened(&path));
                }
                self.start_history();
            }
            Err(e) => self.notice = Some(format!("{} {}: {e}", tr("Can't create"), path.display())),
        }
    }

    pub(crate) fn history_view_is_open(&self) -> bool {
        self.history_view.is_some()
    }

    pub(crate) fn palette_is_open(&self) -> bool {
        self.palette.is_open()
    }

    /// Whether something open over the page, or above it, has the keyboard.
    pub(crate) fn something_has_the_keyboard(&self) -> bool {
        self.palette.is_open()
            || self.settings.is_open()
            || self.about.is_open()
            || self.mover.is_some()
            || self.template.is_some()
            || self.renaming.is_some()
            || self.goal.is_some()
            || self.notice.is_some()
            || self.quitting
    }

    pub(crate) fn has_doc(&self) -> bool {
        self.has_doc
    }

    /// The open document's file, if it has one.
    pub fn document_path(&self) -> Option<PathBuf> {
        self.session.as_ref().map(|s| s.path().to_path_buf())
    }

    pub(crate) fn library_root(&self) -> Option<PathBuf> {
        self.library.as_ref().map(|l| l.root.clone())
    }

    pub(crate) fn refresh_library(&mut self) {
        if let Some(lib) = &mut self.library {
            lib.refresh();
        }
    }

    /// The banner's message (a result or an error), until dismissed.
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    pub(crate) fn set_notice(&mut self, text: String) {
        self.notice = Some(text);
    }

    pub(crate) fn set_notice_opt(&mut self, text: Option<String>) {
        self.notice = text;
    }

    pub(crate) fn flush(&mut self, now: f64) {
        if let Some(s) = &mut self.session {
            s.flush(&mut self.view, now);
        }
    }

    /// Whether the file holds every edit of the open document. One without a file has nothing to save.
    pub(crate) fn is_saved(&self) -> bool {
        self.session
            .as_ref()
            .is_none_or(|s| s.saved_rev() == self.view.editor.doc().revision())
    }

    /// Saves the open document and keeps its version, before leaving it.
    pub(crate) fn close_document(&mut self, now: f64) {
        if let Some(s) = &mut self.session {
            s.close(&mut self.view, now);
        }
        self.count_today();
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        let colours = Colours::of(self.values.theme, ui.ctx().theme());
        let zoom = f32::from(self.values.zoom.percent()) / 100.0;
        let tokens = Tokens::new(&colours, &ui.visuals().text_cursor, self.faces).zoomed(zoom);
        // egui's own would make the whole interface larger, with the same keys.
        ui.ctx().options_mut(|o| o.zoom_with_keyboard = false);
        let now = Self::now(ui);
        let dt = ui.input(|i| i.unstable_dt) * 1000.0;
        self.frame_ms = self.frame_ms * 0.9 + dt * 0.1;

        // App-wide shortcuts, before the editor sees the keys.
        for cmd in commands::ALL.into_iter().filter(|c| c.is_app()) {
            if cmd.all_keys().any(|sc| consume_exact(ui, &sc)) {
                self.run_app_command(ui.ctx(), cmd, now);
            }
        }
        if self.settings.is_open()
            && !self.palette.is_open()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.settings.close();
            self.view.focus();
        }
        if self.about.is_open()
            && !self.palette.is_open()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.about.close();
            self.view.focus();
        }
        self.assistant_escape(ui);
        // Escape outside the editor (sidebar, banners) gives the editor focus back.
        if !self.palette.is_open()
            && self.mover.is_none()
            && self.template.is_none()
            && ui.input(|i| i.key_pressed(egui::Key::Escape))
            && ui.memory(|m| m.focused().is_none())
        {
            self.view.focus();
        }

        // Save and check the file; save before the window closes.
        if let Some(s) = &mut self.session {
            s.save_in_background(self.background_saves);
            let next = s.tick(&mut self.view, now);
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(next));
        }
        self.count_today();
        self.poll_updates();
        if ui.input(|i| i.viewport().close_requested()) {
            self.close_document(now);
            if !self.quit_anyway && !self.is_saved() {
                ui.ctx().send_viewport_cmd(ViewportCommand::CancelClose);
                self.quitting = true;
            } else if self.is_exporting() && !self.close_after {
                // The window closes when the export is written, or at once if asked again.
                ui.ctx().send_viewport_cmd(ViewportCommand::CancelClose);
                self.close_after = true;
            }
        }
        let failed = self.check_exports();
        if self.is_exporting() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        } else if std::mem::take(&mut self.close_after) && !failed {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
        self.quitting &= !self.is_saved();
        self.update_title(ui);
        self.update_links(ui, now);
        self.update_citations(ui, now);
        self.update_spelling(ui.ctx());

        self.status_bar(ui);
        self.show_sidebar(ui, &tokens, now);
        self.show_feedback(ui, &tokens);
        self.show_history(ui, now);
        // One at a time: a button's focus would be lost when the bar above it goes.
        if self.renaming.is_some() {
            self.rename_bar(ui);
            if self.renaming.is_none() {
                ui.ctx().request_repaint();
            }
        } else if self.goal.is_some() {
            self.goal_bar(ui);
            if self.goal.is_none() {
                ui.ctx().request_repaint();
            }
        } else {
            self.banner(ui, &tokens);
        }
        self.view.focus_mode = self.values.focus_mode;
        self.view.typewriter = self.values.typewriter;
        CentralPanel::default()
            .frame(Frame::NONE.fill(tokens.page_bg))
            .show(ui, |ui| {
                if let Some(h) = &mut self.history_view {
                    h.show_changes(ui, &tokens, self.view.editor.doc());
                } else if self.source.is_some() {
                    self.show_source(ui, &tokens);
                } else if self.map.is_some() {
                    self.show_map(ui, &tokens);
                } else if self.has_doc {
                    self.view.html_clipboard.clone_from(&self.html_clipboard);
                    self.view.desk.clone_from(&self.desk);
                    self.view.pictures.web.clone_from(&self.web);
                    self.view.pictures.set_place(
                        self.session.as_ref().and_then(|s| s.path().parent()),
                        self.library.as_ref().map(|l| l.root.as_path()),
                    );
                    self.show_page(ui, &tokens);
                    self.handle_link_request();
                    if let Some(notice) = self.view.notice.take() {
                        self.set_notice(notice);
                    }
                } else {
                    self.empty_state(ui);
                }
            });
        self.show_assistant(ui, &tokens);
        self.show_settings(ui);
        self.show_about(ui.ctx());
        self.show_palette(ui, now);
        self.show_mover(ui);
        self.show_template_window(ui);
        // The status bar is drawn before the editor, so show a changed count on the next frame.
        let counts = (self.view.count(), self.view.selected_count());
        if counts != self.counts {
            self.counts = counts;
            ui.ctx().request_repaint();
        }
    }

    /// The version history's side panel, and what the user does there.
    fn show_history(&mut self, ui: &mut Ui, now: f64) {
        let Some(h) = &mut self.history_view else {
            return;
        };
        let keys = !self.palette.is_open();
        let mut action = None;
        Panel::right("history")
            .frame(theme::side_panel(ui))
            .resizable(true)
            .default_size(270.0)
            .show(ui, |ui| {
                action = h.show_list(ui, self.view.editor.doc(), keys);
            });
        match action {
            Some(history::Action::Close) => {
                self.history_view = None;
                self.view.focus();
            }
            Some(history::Action::Restore(version)) => {
                let Some(s) = &mut self.session else { return };
                let text = match s.history().map(|h| h.read(s.path(), &version)) {
                    Some(Ok(text)) => text,
                    Some(Err(e)) => {
                        h.set_error(format!("{}: {e}", tr("This version can't be read")));
                        return;
                    }
                    None => return,
                };
                if s.restore(&mut self.view, &text, now) {
                    self.history_view = None;
                    self.view.focus();
                } else {
                    h.set_error(format!(
                        "{}: {}",
                        tr("Not restored, because the present text can't be kept in the history"),
                        s.history_error().unwrap_or_default()
                    ));
                }
            }
            Some(history::Action::Delete) => {
                let Some(s) = &self.session else { return };
                match s.history().map(|h| h.delete(s.path())) {
                    Some(Err(e)) => h.set_error(format!("{}: {e}", tr("Can't delete the history"))),
                    _ => h.deleted(),
                }
            }
            None => {}
        }
    }

    /// Opens the version history of the document.
    fn open_history(&mut self) -> Option<&mut HistoryView> {
        if !self.has_doc {
            return None;
        }
        let source = self.session.as_ref().and_then(|s| {
            let history = s.history()?.clone();
            Some((history, s.path().to_path_buf()))
        });
        let mut view = HistoryView::new(source);
        // A version that couldn't be kept is said here, where it matters.
        if let Some(e) = self.session.as_ref().and_then(Session::history_error) {
            view.set_error(format!("{}: {e}", tr("The last version couldn't be kept")));
        }
        self.source = None;
        self.map = None;
        Some(self.history_view.insert(view))
    }

    pub(crate) fn apply_property_change(&mut self, change: Change, now: f64) {
        // It changes the page, so show it.
        self.show_the_page();
        let ed = &mut self.view.editor;
        let result = match &change {
            Change::Set(key, value) => ed.set_property(key, value, now),
            Change::Add(key, value) => ed.add_property(key, value, now),
            Change::Remove(key) => ed.remove_property(key, now),
            Change::Yaml(text) => ed.set_properties_yaml(text, now),
        };
        match result {
            Ok(()) => self.properties.applied(&change),
            Err(e) => self.properties.refuse(prop_error(&e).to_owned()),
        }
    }

    pub(crate) fn run_app_command(&mut self, ctx: &egui::Context, cmd: Command, now: f64) {
        if let Some(place) = Place::of(cmd) {
            self.run_side_command(place);
            return;
        }
        match cmd {
            Command::Palette => {
                self.palette_row = self.focused_row();
                self.palette.open();
            }
            Command::Settings => self.settings.open(),
            Command::Help => self.open_manual(),
            Command::About => self.about.open(),
            Command::CheckUpdates => self.check_updates(ctx),
            Command::FocusMode | Command::TypewriterMode => self.toggle_page_mode(cmd),
            Command::ZoomIn | Command::ZoomOut | Command::ZoomReset => self.change_zoom(ctx, cmd),
            Command::SourceView => self.toggle_source(),
            Command::MapView => self.toggle_map(),
            Command::WordGoal => self.ask_goal(),
            Command::DailyGoal => self.ask_daily_goal(),
            Command::BookLayout | Command::ManuscriptLayout | Command::BookContents => {
                self.change_layout(cmd, now);
            }
            Command::NewDocument => self.new_document(),
            Command::NewFromTemplate => self.ask_template(),
            Command::KeepAsTemplate => self.keep_as_template(),
            Command::ChooseLibrary => self.choose_library(),
            Command::RenameDocument
            | Command::MoveDocument
            | Command::TrashDocument
            | Command::ToggleFavourite => {
                // The sidebar's row with the keyboard focus, or the open document.
                let row = self.focused_row().or_else(|| self.palette_row.take());
                let row = row.filter(|p| cmd != Command::ToggleFavourite || !p.is_dir());
                let Some(path) = row.or_else(|| self.document_path()) else {
                    return;
                };
                match cmd {
                    Command::RenameDocument => self.ask_name(&path),
                    Command::MoveDocument => self.ask_place(&path),
                    Command::TrashDocument => self.ask_trash(&path),
                    _ => self.toggle_favourite(&path),
                }
            }
            Command::Print => self.print(),
            Command::Export => self.export_dialog(feuillet_interop::Format::Docx),
            Command::ExportPdf => self.export_dialog(feuillet_interop::Format::Pdf),
            Command::ExportOdt => self.export_dialog(feuillet_interop::Format::Odt),
            Command::ExportEpub => self.export_dialog(feuillet_interop::Format::Epub),
            Command::ExportHtml => self.export_dialog(feuillet_interop::Format::Html),
            Command::ExportLatex => self.export_dialog(feuillet_interop::Format::Latex),
            Command::Import => self.import_dialog(),
            Command::GoBack | Command::GoForward => self.go_back(cmd == Command::GoForward),
            Command::ToggleSidebar => self.toggle_sidebar(),
            Command::History => {
                if self.history_view.take().is_some() {
                    self.view.focus();
                } else {
                    self.open_history();
                }
            }
            Command::DeleteHistory => {
                if let Some(h) = self.open_history() {
                    h.ask_to_delete();
                }
            }
            _ => {}
        }
    }

    pub(crate) fn has_notice(&self) -> bool {
        self.notice.is_some()
    }

    fn focused_row(&self) -> Option<PathBuf> {
        let row = self.library.as_ref().and_then(Library::focused_row);
        row.map(Path::to_path_buf)
    }

    fn show_palette(&mut self, ui: &Ui, now: f64) {
        if !self.palette.is_open() {
            return;
        }
        let docs: Vec<Doc> = self.library.as_ref().map_or_else(Vec::new, |lib| {
            lib.documents()
                .map(|e| Doc {
                    path: e.path.clone(),
                    name: e.name.clone(),
                    folder: e
                        .path
                        .parent()
                        .and_then(|p| p.strip_prefix(&lib.root).ok())
                        .map(|p| p.display().to_string())
                        .unwrap_or_default(),
                })
                .collect()
        });
        let (recent, mut libraries) = self
            .prefs()
            .map(|p| (p.recent.clone(), p.libraries.clone()))
            .unwrap_or_default();
        libraries.retain(|l| self.library_root().as_ref() != Some(l));
        let current = self.path().map(Path::to_path_buf);
        let chosen = self
            .palette
            .show(ui.ctx(), &docs, &recent, &libraries, current.as_deref());
        match chosen {
            Some(Item::Library(root)) => self.open_library(&root),
            Some(Item::Document(d)) => {
                if current.as_deref() != Some(d.path.as_path()) {
                    self.open(&d.path);
                }
                self.view.focus();
            }
            Some(Item::Command(cmd)) if cmd.is_app() => {
                self.run_app_command(ui.ctx(), cmd, now);
                // These may open nothing that takes the keyboard: there is no place to go back to, or a file
                // dialog was cancelled. A message above the page keeps it for its button.
                let stays = matches!(
                    cmd,
                    Command::ToggleSidebar
                        | Command::ToggleFavourite
                        | Command::ZoomIn
                        | Command::ZoomOut
                        | Command::ZoomReset
                        | Command::GoBack
                        | Command::GoForward
                        | Command::ChooseLibrary
                        | Command::Import
                        | Command::Print
                        | Command::Export
                        | Command::ExportPdf
                        | Command::ExportOdt
                        | Command::ExportEpub
                        | Command::ExportHtml
                        | Command::ExportLatex
                );
                if stays && self.notice.is_none() && !self.settings.is_open() {
                    self.view.focus();
                }
            }
            // The map has its own way to do some of them.
            Some(Item::Command(cmd)) if self.run_map_command(cmd, now) => {}
            Some(Item::Command(cmd)) => {
                // Editing commands act on the page, so show it.
                self.show_the_page();
                self.view.focus();
                if self.has_doc {
                    self.view.run_command(ui.ctx(), cmd, now);
                }
            }
            None if !self.palette.is_open() => {
                self.palette_row = None;
                self.view.focus();
            }
            None => {}
        }
    }

    fn update_title(&mut self, ui: &Ui) {
        let title = match &self.session {
            Some(s) => format!("{} — Feuillet", s.name()),
            None => "Feuillet".to_owned(),
        };
        if title != self.title {
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        Panel::bottom("status")
            .frame(theme::side_panel(ui).inner_margin(egui::Margin::symmetric(12, 4)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let state = match &self.session {
                        Some(s) => match s.status(&self.view) {
                            Status::Saved => tr("Saved").to_owned(),
                            Status::Pending => tr("Editing…").to_owned(),
                            Status::Conflict => tr("Not saved: changed on disk").to_owned(),
                            Status::Missing => tr("Not saved: file moved or deleted").to_owned(),
                            Status::Failed(e) => format!("{}: {e}", tr("Not saved")),
                        },
                        None if self.has_doc => tr("Sample document, not saved").to_owned(),
                        None => String::new(),
                    };
                    if !state.is_empty() {
                        ui.label(state);
                        ui.separator();
                    }
                    if self.is_exporting() {
                        ui.label(self.export_state());
                        ui.separator();
                    }
                    if self.session.as_ref().is_some_and(Session::just_merged) {
                        ui.label(tr("Merged with the changes of another program"));
                        ui.separator();
                    }
                    if self.has_doc {
                        let (all, selected) = self.counts;
                        let text = |n: usize, part: Option<usize>, what: &str| match part {
                            Some(p) => format!("{p} {} {n} {what}", tr("of")),
                            None => format!("{n} {what}"),
                        };
                        ui.label(text(all.words, selected.map(|c| c.words), tr("words")));
                        self.goal_status(ui, all.words);
                        ui.separator();
                        ui.label(text(all.chars, selected.map(|c| c.chars), tr("characters")))
                            .on_hover_text(tr("Spaces included"));
                        self.spelling_status(ui);
                    }
                    self.daily_status(ui);
                    // For working on Feuillet itself.
                    if self.has_doc && cfg!(debug_assertions) {
                        let s = self.view.stats;
                        ui.separator();
                        ui.label(format!(
                            "{}: {} · {}: {}",
                            tr("painted"),
                            s.painted,
                            tr("laid out"),
                            s.laid_out
                        ));
                        ui.separator();
                        ui.label(format!("{}: {:.1} ms", tr("frame"), self.frame_ms));
                    }
                    let right = egui::Layout::right_to_left(egui::Align::Center);
                    ui.with_layout(right, |ui| {
                        self.settings_button(ui);
                        if self.has_doc {
                            ui.separator();
                            self.zoom_button(ui);
                            ui.separator();
                            self.language_status(ui);
                        }
                        self.update_status(ui);
                    });
                });
            });
    }

    /// A calm message above the page: a change on disk that conflicts with local edits, a missing file,
    /// or an error opening a file. Its first button takes keyboard focus when it appears.
    fn banner(&mut self, ui: &mut Ui, tokens: &Tokens) {
        let status = self.session.as_ref().map(|s| s.status(&self.view));
        let offer = self.links.offer();
        let relink = self.relink.as_ref().map(Relink::question);
        let quitting = self.quitting;
        let (text, buttons): (String, Vec<&'static str>) = match (&status, &self.notice) {
            _ if quitting => (
                tr("The open document has changes that can't be saved. They are lost if you quit.")
                    .to_owned(),
                vec![mark("Stay"), mark("Quit without saving")],
            ),
            (Some(Status::Conflict), _) => (
                tr("This document was changed by another program while you were editing it.")
                    .to_owned(),
                // The first button has the focus, and the user may be typing: it changes nothing.
                vec![
                    mark("Show the differences"),
                    mark("Keep my version"),
                    mark("Use the version on disk"),
                ],
            ),
            (Some(Status::Missing), _) => (
                tr("This document was moved or deleted by another program.").to_owned(),
                vec![mark("Save it again here")],
            ),
            (_, Some(n)) => (n.clone(), vec![mark("OK")]),
            // The first button has the focus: it changes nothing.
            (_, None) if let Some((_, text)) = &self.trashing => (
                text.clone(),
                vec![mark("Keep the folder"), mark("Move it to the trash")],
            ),
            (_, None) if let Some(text) = relink => {
                (text, vec![mark("Update the links"), mark("Leave them")])
            }
            (_, None) if let Some(text) = offer => (text, vec![mark("Create it"), mark("Cancel")]),
            _ => return,
        };
        let id = ui.make_persistent_id(("feuillet-banner", quitting));
        let mut clicked = None;
        Panel::top("banner").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(text).strong());
                for (i, b) in buttons.iter().enumerate() {
                    let r = ui.button(tr(b));
                    if i == 0 && !ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false)) {
                        r.request_focus();
                        ui.data_mut(|d| d.insert_temp(id, true));
                    }
                    if r.clicked() {
                        clicked = Some(*b);
                    }
                }
            });
            if status == Some(Status::Conflict) && !quitting {
                self.show_differences(ui, tokens);
            } else {
                self.conflict = None;
            }
        });
        let Some(b) = clicked else { return };
        if b == "Show the differences" {
            self.conflict = match self.conflict {
                Some(_) => None,
                None => Some(Differences::default()),
            };
            return;
        }
        self.conflict = None;
        let now = Self::now(ui);
        ui.data_mut(|d| d.remove::<bool>(id));
        match (b, &mut self.session) {
            ("Stay", _) => self.quitting = false,
            ("Quit without saving", _) => {
                self.quit_anyway = true;
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
            // The notice, if any, was that the document couldn't be left.
            ("Keep my version" | "Save it again here", Some(s)) => {
                s.keep_mine(&self.view);
                self.notice = None;
            }
            ("Use the version on disk", Some(s)) => {
                s.use_disk(&mut self.view, now);
                self.notice = None;
            }
            ("Update the links", _) => self.answer_relink(true),
            ("Leave them", _) => self.answer_relink(false),
            ("Move it to the trash", _) => self.answer_trash(true),
            ("Keep the folder", _) => self.answer_trash(false),
            ("Create it", _) => self.answer_offer(true),
            ("Cancel", _) => self.answer_offer(false),
            _ => self.notice = None,
        }
        self.view.focus();
    }

    /// The version on disk compared with the document, under the question which one to keep.
    fn show_differences(&mut self, ui: &mut Ui, tokens: &Tokens) {
        let Some(d) = &mut self.conflict else { return };
        let Some(disk) = self.session.as_ref().and_then(Session::conflicting) else {
            return;
        };
        let rev = self.view.editor.doc().revision();
        if d.of.as_ref().is_none_or(|(r, t)| (*r, t) != (rev, &disk)) {
            let mine = feuillet_md::write(self.view.editor.doc());
            d.lines = changed_lines(&disk, &mine);
            d.opened.clear();
            d.of = Some((rev, disk));
        }
        legend(
            ui,
            tokens,
            tr("− only on disk"),
            tr("+ only in your version"),
        );
        let height = ui.ctx().content_rect().height() * 0.4;
        egui::ScrollArea::vertical()
            .id_salt("feuillet-differences")
            .max_height(height)
            .show(ui, |ui| {
                let width = ui.available_width();
                let more = show_lines(ui, tokens, width, &d.lines, &mut d.opened, d.limit);
                if more && ui.button(tr("Show more changes")).clicked() {
                    d.limit += Differences::PAGE;
                }
            });
    }

    /// What the page shows with no document open.
    fn empty_state(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.3);
            if self.library.is_some() {
                ui.label(tr("Open a document from the library, or create one."));
                let cmd = Command::NewDocument;
                let label = format!(
                    "{} ({})",
                    cmd.name(),
                    cmd.shortcut_text(ui.ctx()).unwrap_or_default()
                );
                if ui.button(label).clicked() {
                    self.new_document();
                }
                return;
            }
            ui.label(tr(
                "Feuillet keeps your documents as Markdown files in a folder of your choice.",
            ));
            ui.add_space(8.0);
            let cmd = Command::ChooseLibrary;
            let r = ui.button(tr("Choose the folder…"));
            if !self.view_focus_given(ui) {
                r.request_focus();
            }
            if r.on_hover_text(cmd.shortcut_text(ui.ctx()).unwrap_or_default())
                .clicked()
            {
                self.choose_library();
            }
            if let Some(root) = feuillet_store::suggested_root() {
                ui.add_space(8.0);
                let label = format!("{} {}", tr("Use the folder"), root.display());
                if ui.button(label).clicked() {
                    match std::fs::create_dir_all(&root) {
                        Ok(()) => self.set_library(root),
                        Err(e) => {
                            self.notice =
                                Some(format!("{} {}: {e}", tr("Can't create"), root.display()))
                        }
                    }
                }
            }
        });
    }

    fn view_focus_given(&self, ui: &Ui) -> bool {
        ui.memory(|m| m.focused().is_some())
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        App::ui(self, ui);
    }
}

pub(crate) fn prop_error(e: &feuillet_core::props::PropError) -> &'static str {
    use feuillet_core::props::PropError;
    match e {
        PropError::Unrecognised => tr("The properties of this file can't be edited here."),
        PropError::BadKey => tr("A property name is one line, without a colon or #."),
        PropError::Duplicate => tr("A property with this name already exists."),
        PropError::NoSuchKey => tr("This property no longer exists."),
        PropError::Delimiter => {
            tr("A line of three dashes or dots would end the properties early.")
        }
        PropError::NotANumber => tr("A word goal is a number, such as 1500."),
    }
}

/// Takes a shortcut out of the input if it was pressed with exactly its modifiers: egui's own test lets
/// more of them through, and `Alt+Shift+←` (a column, a word) is not `Alt+←` (go back).
fn consume_exact(ui: &Ui, sc: &egui::KeyboardShortcut) -> bool {
    ui.input_mut(|i| {
        let before = i.events.len();
        i.events.retain(|e| {
            !matches!(e, egui::Event::Key { key, modifiers, pressed: true, .. }
                if *key == sc.logical_key && modifiers.matches_exact(sc.modifiers))
        });
        i.events.len() < before
    })
}
