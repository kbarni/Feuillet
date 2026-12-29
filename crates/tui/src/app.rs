//! The app: the open document with its file, the library beside it, and where each key goes. The one
//! thing with the keyboard is, in this order: the open list, prompt or question, the search bar, the
//! library, and otherwise the page.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use feuillet_core::count::{Count, Counter, count_in};
use feuillet_core::i18n::{Language, tr};
use feuillet_core::keymap::Command;
use feuillet_core::sidebar::{Sidebar, Tab};
use feuillet_core::typography::Options;
use feuillet_core::{Document, Editor, Selection};
use feuillet_store::session::{Session, Status};
use feuillet_store::{Daily, History, Prefs, UiState, prefs};
use ratatui::layout::Rect;

use crate::assistant::Assistant;
use crate::clipboard::Clipboard;
use crate::files::{Side, no_trash};
use crate::find::FindBar;
use crate::keys::Act;
use crate::links::Links;
use crate::lists::{Answer, Overlay, Question};
use crate::page::{Page, Request};
use crate::panel::Panel;
use crate::source::Source;
use crate::spelling::Spelling;

/// Seconds between two clicks of a double click.
const DOUBLE_CLICK: f64 = 0.4;

/// Set by other threads when there is something new to show.
#[derive(Clone, Debug, Default)]
pub struct Wake(Arc<AtomicBool>);

impl Wake {
    pub fn waker(&self) -> impl Fn() + Send + 'static {
        let flag = Arc::clone(&self.0);
        move || flag.store(true, Ordering::Relaxed)
    }

    fn take(&self) -> bool {
        self.0.swap(false, Ordering::Relaxed)
    }
}

/// The settings in use.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// The language of the interface; `None` is the system's.
    pub interface: Option<Language>,
    pub spelling_off: bool,
    pub grammar_off: bool,
    pub language: Option<String>,
    pub typography: Options,
    /// The blocks not being written are dimmed.
    pub focus_mode: bool,
    /// The line being written stays in the middle.
    pub typewriter: bool,
    /// The words to write each day.
    pub daily_goal: Option<usize>,
    /// Pictures have no frame in their place.
    pub frames_off: bool,
    /// The writing assistant's server.
    pub assistant: prefs::Assistant,
}

/// Where things were drawn, for the mouse.
#[derive(Clone, Copy, Debug, Default)]
pub struct Areas {
    pub page: Rect,
    /// The text inside the page.
    pub text: Rect,
    /// The sidebar's rows, and its first line with the tabs.
    pub side: Rect,
    pub tabs: Rect,
    /// The arrow that shows or hides the sidebar.
    pub handle: Rect,
    /// There is room for the sidebar beside the page.
    pub wide: bool,
    /// The rows of the open list, and the first one shown.
    pub list: Rect,
    pub list_top: usize,
    /// The buttons of the assistant's windows.
    pub buttons: [Rect; 5],
}

#[derive(Debug, Default)]
struct Mouse {
    last: Option<(f64, u16, u16)>,
    clicks: usize,
}

#[derive(Debug)]
pub struct App {
    pub page: Page,
    /// The Markdown source, while it is shown in place of the page.
    pub(crate) source: Option<Source>,
    pub(crate) session: Option<Session>,
    has_doc: bool,
    pub(crate) library: Option<PathBuf>,
    /// How many times higher than wide a cell of the terminal is; zero when it doesn't say.
    pub cell: f32,
    pub(crate) side: Side,
    /// Which tab the sidebar shows, and whether it is open.
    pub(crate) tabs: Sidebar,
    pub(crate) panel: Panel,
    /// Where the sidebar's state is kept, and what is there; `None` keeps nothing (tests).
    pub(crate) kept_state: Option<(PathBuf, Option<UiState>)>,
    /// Preferences and where they are kept; `None` keeps nothing (tests).
    prefs: Option<(PathBuf, Prefs)>,
    pub(crate) settings: Settings,
    pub(crate) history: Option<History>,
    /// Where the manual is copied; `None` for an app without one (tests).
    pub manual: Option<PathBuf>,
    /// The words written today, for the daily goal.
    daily: Daily,
    pub(crate) overlay: Option<Overlay>,
    pub(crate) find: Option<FindBar>,
    pub(crate) links: Links,
    /// The open document's bibliography.
    pub(crate) citations: feuillet_interop::bibliography::Reader,
    pub(crate) spelling: Spelling,
    pub(crate) assistant: Assistant,
    pub(crate) wake: Wake,
    /// A message for the user, until the next key.
    notice: Option<String>,
    /// The state of the file the user was last asked about.
    asked: Option<Status>,
    pub clipboard: Clipboard,
    /// Moves files to the trash; refuses until `main` sets the system's one.
    pub trash: fn(&Path) -> std::io::Result<()>,
    /// Opens an address in the browser; does nothing until `main` sets it.
    pub open_url: fn(&str) -> std::io::Result<()>,
    /// The autosave writes the file in a thread; `false` until `main` says so (tests).
    pub background_saves: bool,
    /// The terminal can send every key (the kitty keyboard protocol).
    pub enhanced: bool,
    quit: bool,
    pub(crate) areas: Areas,
    mouse: Mouse,
    counted: Option<((u64, Selection), Count, Option<Count>)>,
    counter: Counter,
}

impl App {
    /// The app on a library folder (or none), with `file` open if given.
    pub fn new(
        library: Option<PathBuf>,
        file: Option<&Path>,
        prefs: Option<(PathBuf, Prefs)>,
        history: Option<History>,
    ) -> Self {
        let settings = prefs
            .as_ref()
            .map_or_else(Settings::default, |(_, p)| Settings {
                interface: p.interface,
                spelling_off: p.spelling_off,
                grammar_off: p.grammar_off,
                language: p.language.clone(),
                typography: p.typography,
                focus_mode: p.focus_mode,
                typewriter: p.typewriter,
                daily_goal: p.daily_goal,
                frames_off: p.frames_off,
                assistant: p.assistant.clone(),
            });
        let mut app = Self {
            page: Page::new(Editor::new(Document::new())),
            source: None,
            session: None,
            has_doc: false,
            library: None,
            cell: 0.0,
            side: Side::default(),
            tabs: Sidebar::default(),
            panel: Panel::default(),
            kept_state: None,
            prefs,
            settings,
            history,
            manual: None,
            daily: Daily::default(),
            overlay: None,
            find: None,
            links: Links::default(),
            citations: Default::default(),
            spelling: Spelling::default(),
            assistant: Assistant::default(),
            wake: Wake::default(),
            notice: None,
            asked: None,
            clipboard: Clipboard::default(),
            trash: no_trash,
            open_url: |_| Ok(()),
            background_saves: false,
            enhanced: false,
            quit: false,
            areas: Areas::default(),
            mouse: Mouse::default(),
            counted: None,
            counter: Counter::default(),
        };
        if let Some(root) = library {
            app.set_library(root);
        }
        let opened = file.is_some_and(|f| app.load(f, 0.0));
        app.side.focused = !opened && app.library.is_some();
        app
    }

    pub fn has_doc(&self) -> bool {
        self.has_doc
    }

    pub fn path(&self) -> Option<&Path> {
        self.session.as_ref().map(Session::path)
    }

    pub fn status(&self) -> Option<Status> {
        self.session.as_ref().map(|s| s.status(&self.page))
    }

    pub fn wants_to_quit(&self) -> bool {
        self.quit
    }

    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    pub(crate) fn say(&mut self, what: impl Into<String>) {
        self.notice = Some(what.into());
    }

    pub(crate) fn quit_now(&mut self) {
        self.quit = true;
    }

    pub(crate) fn prefs(&self) -> Option<&Prefs> {
        self.prefs.as_ref().map(|(_, p)| p)
    }

    /// Changes the preferences and keeps them.
    pub(crate) fn change_prefs(&mut self, change: impl FnOnce(&mut Prefs)) {
        let Some((path, p)) = &mut self.prefs else {
            return;
        };
        let before = p.clone();
        change(p);
        if *p != before
            && let Err(e) = p.save(path)
        {
            self.notice = Some(format!("{}: {e}", tr("Your preferences weren't saved")));
        }
    }

    /// Words and characters: the document's, and the selection's if there is one.
    pub(crate) fn counts(&mut self) -> (Count, Option<Count>) {
        let ed = &self.page.editor;
        let (doc, sel) = (ed.doc(), ed.selection());
        let key = (doc.revision(), sel);
        if let Some((k, all, selected)) = self.counted
            && k == key
        {
            return (all, selected);
        }
        let blocks = doc.blocks().iter().enumerate();
        let all = match self.counted {
            Some(((rev, _), all, _)) if rev == key.0 => all,
            _ => self.counter.count(doc),
        };
        let selected = (!sel.is_caret()).then(|| {
            blocks
                .filter_map(|(i, b)| {
                    sel.range_in_block(doc, i)
                        .map(|(a, z, _)| count_in(b, a, z))
                })
                .fold(Count::default(), |a, b| a + b)
        });
        self.counted = Some((key, all, selected));
        (all, selected)
    }

    /// Keeps the count of the words written today in `path`, from now on.
    pub fn set_daily(&mut self, path: PathBuf) {
        self.daily = Daily::new(path);
    }

    /// Adds what was just written to today's words. Nothing is kept without a goal.
    fn count_today(&mut self) {
        let written = self.session.as_mut().map_or(0, Session::take_written);
        if self.settings.daily_goal.is_some() {
            // A count that can't be written is still shown.
            let _ = self.daily.add(today(), written);
        }
    }

    /// The words written today and the goal, if there is one.
    pub(crate) fn daily(&self) -> Option<(usize, usize)> {
        Some((self.daily.words(today()), self.settings.daily_goal?))
    }

    // ---- the document ---------------------------------------------------------------------------------

    /// Shows a document, or none.
    pub(crate) fn show(&mut self, opened: Option<(Session, Editor)>) {
        let shown = opened.is_some();
        let (session, editor) = opened.map_or_else(
            || (None, Editor::new(Document::new())),
            |(s, e)| (Some(s), e),
        );
        self.close_find();
        self.page = Page::new(editor);
        self.source = None;
        self.assistant.feedback = None;
        self.session = session;
        self.has_doc = shown;
        self.asked = None;
        self.counted = None;
        // Its blocks are numbered as those of the last document.
        self.counter = Counter::default();
        self.panel = Panel::default();
        if let (Some(h), Some(s)) = (&self.history, &mut self.session) {
            s.set_history(h.clone(), &self.page);
        }
        if let Some(path) = self.path().map(Path::to_path_buf) {
            if !self.is_manual(&path) {
                self.change_prefs(|p| p.opened(&path));
            }
            self.side.show(&path);
        }
        self.update_links(None);
    }

    /// Saves the open document and keeps its version. False, saying why, when it has edits that can't be
    /// saved: it must stay open.
    pub(crate) fn leave_document(&mut self, now: f64) -> bool {
        let Some(s) = &mut self.session else {
            return true;
        };
        s.close(&mut self.page, now);
        let saved = s.saved_rev() == self.page.editor.doc().revision();
        self.count_today();
        if !saved {
            self.say(tr("The open document has changes that aren't saved."));
        }
        saved
    }

    /// For the end of the program, whatever its cause: saves what can be saved.
    pub fn close(&mut self, now: f64) {
        self.leave_document(now);
    }

    pub(crate) fn flush(&mut self, now: f64) {
        if let Some(s) = &mut self.session {
            s.flush(&mut self.page, now);
        }
    }

    /// Runs often: saves, checks the file, takes in what threads found. Returns whether there may be
    /// something new to show.
    pub fn tick(&mut self, now: f64) -> bool {
        let state = |a: &Self| {
            let merged = a.session.as_ref().is_some_and(Session::just_merged);
            (
                a.status(),
                a.page.editor.doc().revision(),
                merged,
                a.daily(),
            )
        };
        let before = state(self);
        if let Some(s) = &mut self.session {
            s.save_in_background(self.background_saves);
            s.tick(&mut self.page, now);
        }
        self.count_today();
        let woken = self.wake.take();
        self.update_links(Some(now));
        self.update_citations(now);
        self.update_spelling();
        let framed = self.update_pictures(now);
        let listed = self.update_lists();
        let answered = self.update_assistant();
        self.ask_about_file();
        woken || framed || listed || answered || before != state(self)
    }

    /// Keeps the frames of the pictures on the document. Returns whether one changed.
    fn update_pictures(&mut self, now: f64) -> bool {
        let page = &mut self.page;
        let before = page.pictures.rev();
        page.pictures.turn_off(self.settings.frames_off);
        let path = self.session.as_ref().map(Session::path);
        let dir = path.and_then(Path::parent);
        let (doc, library) = (page.editor.doc(), self.library.as_deref());
        page.pictures
            .update(doc, dir, library, now, self.wake.waker());
        page.pictures.rev() != before
    }

    /// Asks what to do when the document can't be saved because of its file, once for each time.
    fn ask_about_file(&mut self) {
        let status = self.status();
        if status == self.asked || self.overlay.is_some() {
            return;
        }
        let question = match status {
            Some(Status::Conflict) => Some(Question::new(
                tr("This document was changed by another program while you were editing it."),
                vec![
                    (tr("Keep my version"), Answer::KeepMine),
                    (tr("Load the version on disk"), Answer::UseDisk),
                ],
            ))
            .map(|q| q.comparing(self.conflict_lines())),
            Some(Status::Missing) => Some(Question::new(
                tr("The file of this document was moved or deleted."),
                vec![(tr("Save it again in the same place"), Answer::KeepMine)],
            )),
            _ => None,
        };
        // A state that comes back is asked about again.
        self.asked = status;
        if let Some(q) = question {
            self.overlay = Some(Overlay::Question(q.or(tr("Decide later"))));
        }
    }

    // ---- input ----------------------------------------------------------------------------------------

    pub fn event(&mut self, e: Event, now: f64) {
        match e {
            Event::Key(k) if k.kind != KeyEventKind::Release => self.key(&k, now),
            Event::Paste(s) => self.paste(&s, false, now),
            Event::Mouse(m) => self.mouse(m, now),
            _ => {}
        }
        self.handle_request(now);
        if let Some(n) = self.page.notice.take() {
            self.notice = Some(n);
        }
        self.update_matches();
        self.keep_ui_state();
    }

    fn key(&mut self, k: &KeyEvent, now: f64) {
        // Without the keyboard protocol, terminals send Ctrl+Backspace as Ctrl+H.
        let ctrl_h = k.code == KeyCode::Char('h') && k.modifiers == KeyModifiers::CONTROL;
        let fixed = KeyEvent::new(KeyCode::Backspace, KeyModifiers::CONTROL);
        let k = if ctrl_h && !self.enhanced { &fixed } else { k };
        self.notice = None;
        let page = self.overlay.is_none()
            && !self.side.focused
            && !self.find.as_ref().is_some_and(|f| f.focused);
        let act = Act::for_key(k, page && self.source.is_none() && self.page.in_table());
        if act == Some(Act::Quit) {
            self.run(Act::Quit, now);
        } else if self.overlay.is_some() {
            self.overlay_key(k, now);
        } else if self.find_key(k, now) {
        } else if self.side.focused {
            self.tab_key(k, act, now);
        } else if self.source.is_some() {
            self.source_key(k, act, now);
        } else if self.has_doc && self.page.popup_key(k, now) {
        } else if let Some(act) = act {
            self.run(act, now);
        } else if k.code == KeyCode::Esc && self.find.is_some() {
            self.close_find();
        } else if self.has_doc {
            self.page_key(k, now);
        }
    }

    fn page_key(&mut self, k: &KeyEvent, now: f64) {
        if let KeyCode::Char(c) = k.code {
            let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
            let alt = k.modifiers.contains(KeyModifiers::ALT);
            // Windows sends the characters typed with AltGr as Ctrl+Alt.
            if ctrl == alt && (!ctrl || cfg!(windows)) {
                self.page.type_text(c.encode_utf8(&mut [0; 4]), now);
            }
        } else if self.page.key(k, now) {
            self.page.update_popup();
        }
    }

    /// Text pasted by the terminal, or by the command.
    fn paste(&mut self, s: &str, plain: bool, now: f64) {
        if let Some(o) = &mut self.overlay {
            if let Some(f) = o.field() {
                f.insert(s);
                self.overlay_changed();
            }
        } else if self.find_paste(s) || !self.has_doc || self.side.focused {
        } else if self.source.is_some() {
            self.say_read_only();
        } else {
            self.page.paste(s, plain, now);
        }
    }

    /// Runs a command, from its key or the palette.
    pub fn run(&mut self, act: Act, now: f64) {
        if self.run_on_source(act) {
            return;
        }
        match act {
            Act::Quit => self.ask_to_quit(now),
            Act::Save => {
                self.flush(now);
                self.asked = None;
            }
            Act::Copy | Act::Cut if self.has_doc => {
                if let Some(text) = self.page.copy() {
                    self.clipboard.copy(text);
                    if act == Act::Cut {
                        self.page.editor.delete_selection(now);
                        self.page.after_edit();
                    }
                }
            }
            Act::Paste | Act::Core(Command::PastePlain) => {
                let text = self.clipboard.read();
                self.side.focused = false;
                self.paste(&text, act != Act::Paste, now);
            }
            Act::Copy | Act::Cut => {}
            Act::Core(c) if c.is_app() => self.run_app(c, now),
            Act::Core(_) if !self.has_doc => self.say(tr("Open a document first.")),
            Act::Core(c) => {
                self.side.focused = false;
                match c {
                    _ if c.is_find() => self.run_find(c),
                    Command::Corrections | Command::NextMistake => self.run_spelling(c),
                    _ if c.is_assistant() => self.run_assistant(c),
                    _ if self.ask_for_command(c) => {}
                    _ => self.page.run(c, now),
                }
            }
        }
        if let Some(f) = self.find.as_mut()
            && !matches!(act, Act::Core(c) if c.is_find())
            && act != Act::Paste
        {
            f.focused = false;
        }
    }

    fn ask_to_quit(&mut self, now: f64) {
        if self.leave_document(now) {
            self.quit = true;
            return;
        }
        let q = Question::new(
            tr("The open document has changes that can't be saved. They are lost if you quit."),
            vec![(tr("Quit without saving"), Answer::Quit)],
        );
        self.overlay = Some(Overlay::Question(q.or(tr("Stay"))));
    }

    /// Does what the page asked for.
    pub(crate) fn handle_request(&mut self, now: f64) {
        match self.page.request.take() {
            Some(Request::Follow(w)) => self.follow(&w, now),
            Some(Request::Url(url)) => self.visit_web(&url),
            Some(Request::Create(name)) => {
                self.create_linked(&name);
            }
            Some(Request::Picture(typed)) => self.ask_picture(typed),
            Some(Request::Bibliography) => self.ask_bibliography(),
            Some(Request::Note(label)) => self.ask_note(&label),
            Some(Request::Copy(text)) => {
                self.clipboard.copy(text);
                self.say(tr("Copied."));
            }
            None => {}
        }
    }

    /// Opens a web address. Anything else a document names (a program, a file) isn't opened.
    fn visit_web(&mut self, url: &str) {
        let lower = url.to_ascii_lowercase();
        let known = ["https://", "http://", "mailto:"];
        if !known.iter().any(|k| lower.starts_with(k)) {
            self.say(format!(
                "{} {url}",
                tr("Only web and mail links open from here:")
            ));
        } else if let Err(e) = (self.open_url)(url) {
            self.say(format!("{} {url}: {e}", tr("Can't open")));
        }
    }

    // ---- the mouse ------------------------------------------------------------------------------------

    fn mouse(&mut self, m: MouseEvent, now: f64) {
        let inside = |r: Rect| r.contains((m.column, m.row).into());
        let (x, y) = (
            usize::from(m.column.saturating_sub(self.areas.text.x)),
            usize::from(m.row.saturating_sub(self.areas.text.y)),
        );
        let wheel = match m.kind {
            MouseEventKind::ScrollUp => -3,
            MouseEventKind::ScrollDown => 3,
            _ => 0,
        };
        if wheel != 0 {
            if self.overlay.is_some() {
                self.move_in_list(wheel);
            } else if inside(self.areas.side) {
                if self.tabs.tab() == Tab::Folder {
                    self.side.move_by(wheel);
                } else {
                    self.panel.move_by(wheel);
                }
            } else {
                self.shown_page().scroll_by(wheel);
            }
            return;
        }
        match m.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.notice = None;
                let again = self
                    .mouse
                    .last
                    .is_some_and(|(t, a, b)| now - t < DOUBLE_CLICK && (a, b) == (m.column, m.row));
                self.mouse.clicks = if again { self.mouse.clicks % 3 + 1 } else { 1 };
                self.mouse.last = Some((now, m.column, m.row));
                if self.overlay.is_some() {
                    let mut buttons = self.areas.buttons.iter();
                    if let Some(i) = buttons.position(|b| inside(*b)) {
                        self.press_assistant(i, now);
                    } else if inside(self.areas.list) {
                        let row = usize::from(m.row - self.areas.list.y) + self.areas.list_top;
                        self.press_in_list(row, now);
                    }
                } else if inside(self.areas.handle) {
                    self.toggle_sidebar();
                } else if inside(self.areas.side) {
                    let row = usize::from(m.row - self.areas.side.y);
                    if self.tabs.tab() == Tab::Folder {
                        self.press_side(row, now);
                    } else {
                        self.press_panel(row, now);
                    }
                } else if inside(self.areas.tabs) {
                    self.press_tabs(usize::from(m.column - self.areas.tabs.x));
                } else if inside(self.areas.page) && self.has_doc {
                    self.side.focused = false;
                    if let Some(f) = &mut self.find {
                        f.focused = false;
                    }
                    let shift = m.modifiers.contains(KeyModifiers::SHIFT);
                    if m.modifiers.contains(KeyModifiers::CONTROL) && self.source.is_none() {
                        if let Some(at) = self.page.hit(x, y) {
                            self.page.follow_link(at);
                        }
                    } else {
                        let clicks = self.mouse.clicks;
                        self.shown_page().press(x, y, clicks, shift, now);
                    }
                }
            }
            MouseEventKind::Drag(MouseButton::Left) if self.overlay.is_none() => {
                // At the edge, the page scrolls under the mouse.
                let text = self.areas.text;
                if m.row <= text.y {
                    self.shown_page().scroll_by(-1);
                } else if m.row + 1 >= text.bottom() {
                    self.shown_page().scroll_by(1);
                }
                self.shown_page().drag_to(x, y);
            }
            MouseEventKind::Up(_) => self.shown_page().release(),
            _ => {}
        }
    }
}

fn today() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}
