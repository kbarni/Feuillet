//! What opens over the page: a list to choose from (the palette, the outline, the versions, the
//! settings…), a prompt for one line of text, or a question. One is open at a time and has the keyboard;
//! Escape closes it and changes nothing.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Local};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use feuillet_ai::Task;
use feuillet_core::comments;
use feuillet_core::diff::{self, Hunk, Tag};
use feuillet_core::find::Match;
use feuillet_core::i18n::{Language, tr, use_language};
use feuillet_core::keymap::Command;
use feuillet_core::numbering::label_of;
use feuillet_core::props::{self, PropError, Value, parse_goal};
use feuillet_core::typography::QuoteStyle;
use feuillet_core::{
    Attrs, BlockAction, BlockId, BlockKind, CaptionError, Family, NewBlock, Pos, Selection, figure,
    footnotes, math,
};
use feuillet_interop::Format;
use feuillet_proof::{Remark, Suggestions};
use feuillet_store::index::Hits;
use feuillet_store::library::destinations;
use feuillet_store::relink::Names;
use feuillet_store::templates::{Template, how_to_make_one};
use feuillet_store::{History, Version, attachments};

use crate::app::App;
use crate::assistant::Run;
use crate::complete::ranked;
use crate::field::Field;
use crate::files::stem;
use crate::find::options_text;
use crate::keys::{self, Act};
use crate::layout::kind_name;
use crate::links::Target;
use crate::panel::place_of;

/// Entries of the palette and of long lists.
const MAX_ITEMS: usize = 300;
/// Unchanged lines shown around a change.
const CONTEXT: usize = 2;
/// Languages offered for a code block; any other can be typed.
const LANGUAGES: [&str; 24] = [
    "bash",
    "c",
    "cpp",
    "css",
    "diff",
    "go",
    "html",
    "java",
    "javascript",
    "json",
    "julia",
    "latex",
    "lua",
    "markdown",
    "matlab",
    "php",
    "python",
    "r",
    "ruby",
    "rust",
    "sql",
    "toml",
    "typescript",
    "yaml",
];

#[derive(Debug)]
pub enum Overlay {
    List(Box<Chooser>),
    Prompt(Prompt),
    Question(Question),
    /// The writing assistant at work.
    Assistant(Box<Run>),
    /// What it said of the document; the button selected.
    Feedback(usize),
}

impl Overlay {
    /// The field text goes to, if there is one.
    pub fn field(&mut self) -> Option<&mut Field> {
        match self {
            Overlay::List(c) => c.query.as_mut(),
            Overlay::Prompt(p) => Some(&mut p.field),
            Overlay::Question(_) | Overlay::Assistant(_) | Overlay::Feedback(_) => None,
        }
    }
}

// ---- questions ----------------------------------------------------------------------------------------

/// What a button of a question does.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Nothing,
    KeepMine,
    UseDisk,
    Quit,
    Create(String),
    Relink(Vec<(PathBuf, Names)>),
    DeleteHistory,
    Overwrite(PathBuf, Format),
    /// A folder.
    Trash(PathBuf),
}

#[derive(Debug)]
pub struct Question {
    pub text: String,
    pub buttons: Vec<(String, Answer)>,
    pub selected: usize,
    /// Two versions to choose from, compared; the first line shown.
    pub lines: Vec<DiffLine>,
    pub scroll: usize,
}

impl Question {
    pub fn new(text: &str, buttons: Vec<(&str, Answer)>) -> Self {
        Self {
            text: text.to_owned(),
            buttons: buttons
                .into_iter()
                .map(|(name, a)| (name.to_owned(), a))
                .collect(),
            selected: 0,
            lines: Vec::new(),
            scroll: 0,
        }
    }

    pub fn comparing(mut self, lines: Vec<DiffLine>) -> Self {
        self.lines = lines;
        self
    }

    /// Adds the button that changes nothing. It is the one selected, unless what is asked can't lose
    /// anything: a question can come while the user is typing.
    pub fn or(mut self, name: &str) -> Self {
        let harmless = |a: &Answer| matches!(a, Answer::Create(_) | Answer::Relink(_));
        if !self.buttons.iter().any(|(_, a)| harmless(a)) {
            self.selected = self.buttons.len();
        }
        self.buttons.push((name.to_owned(), Answer::Nothing));
        self
    }
}

// ---- prompts ------------------------------------------------------------------------------------------

/// What the text of a prompt is for.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Rename(PathBuf),
    /// The name of a document made from this template.
    FromTemplate(PathBuf),
    /// The address of the link on this selection.
    Link(Selection),
    Library,
    Export(Format),
    Import,
    /// A picture's file, in place of what was typed between these places.
    Picture(Option<(Pos, Pos)>),
    /// The document's bibliography.
    Bibliography,
    ImageUrl(BlockId),
    ImageWidth(BlockId),
    ImageLabel(BlockId),
    EquationLabel(BlockId),
    TableCaption(BlockId),
    TableLabel(BlockId),
    Note(String),
    NewProperty,
    Property(String, Value),
    WordGoal,
    DailyGoal,
    /// The writing assistant's server.
    AssistantServer,
    AssistantModel,
    AssistantKey,
    /// What to ask the assistant.
    AssistantRequest(Task),
    /// The language of documents that don't say theirs.
    Language,
}

#[derive(Debug)]
pub struct Prompt {
    pub title: String,
    pub field: Field,
    pub hint: String,
    pub error: Option<String>,
    pub ask: Ask,
}

impl Prompt {
    fn takes_path(&self) -> bool {
        matches!(
            self.ask,
            Ask::Library | Ask::Export(_) | Ask::Import | Ask::Picture(_) | Ask::Bibliography
        )
    }
}

// ---- lists --------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Interface,
    Spelling,
    Grammar,
    Frames,
    Language,
    Quotes,
    QuoteStyle,
    Apostrophes,
    Arrows,
    Spaces,
    Ellipsis,
    Dashes,
    FocusMode,
    Typewriter,
    DailyGoal,
}

/// What choosing a row does.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    /// A row that only informs.
    Nothing,
    Act(Act),
    Open(PathBuf),
    Library(PathBuf),
    /// Moves the first into the second, a folder.
    Move(PathBuf, PathBuf),
    /// Makes a document from this template.
    Template(PathBuf),
    Target(Target),
    Heading(BlockId),
    /// Folds the links to the document, or shows them.
    Backlinks,
    Restore(Version),
    Property(String, Value),
    CalloutKind(BlockId, String),
    CodeLanguage(BlockId, String),
    Replace(Match, String),
    AddWord(String),
    IgnoreWord(String),
    /// Doesn't make this remark on this text again.
    IgnoreRemark(String, String),
    RemoveWord(String),
    Setting(Setting),
    /// The writing assistant's settings.
    AssistantSettings,
    ForgetServer,
    /// Whether the assistant decides how much the model reasons.
    Reasoning,
    /// The next alignment for a picture.
    Align(BlockId),
    /// Asks for a text.
    Ask(Box<(Ask, String)>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub label: String,
    /// At the right: a shortcut, a folder, a value.
    pub detail: String,
    /// Spaces before the label.
    pub indent: usize,
    pub pick: Pick,
}

impl Item {
    pub fn new(label: impl Into<String>, detail: impl Into<String>, pick: Pick) -> Self {
        Self {
            label: label.into(),
            detail: detail.into(),
            indent: 0,
            pick,
        }
    }
}

fn item(label: impl Into<String>, detail: impl Into<String>, pick: Pick) -> Item {
    Item::new(label, detail, pick)
}

/// A line of a comparison of two versions.
pub type DiffLine = Vec<(Tag, String)>;

#[derive(Debug)]
pub enum List {
    Palette,
    Search(Vec<Hits>),
    History {
        versions: Vec<Version>,
        /// What changed since the version of this row, and how far down it is shown.
        shown: Option<(usize, Vec<DiffLine>)>,
        scroll: usize,
    },
    CalloutKind(BlockId),
    CodeLanguage(BlockId),
    Corrections(Match, String),
    /// A mistake of grammar, and the text it is on.
    Remark(Match, String, Remark),
    Settings,
    /// The writing assistant's server.
    Assistant,
    Table(BlockId),
    Image(BlockId),
    /// Where to move a document or a folder, among the library's folders.
    Move {
        path: PathBuf,
        folders: Vec<PathBuf>,
    },
    /// What a document can be made from.
    Templates(Vec<Template>),
}

impl List {
    /// The command that opens the list, and closes it again.
    fn command(&self) -> Command {
        match self {
            List::Palette => Command::Palette,
            List::Search(_) => Command::SearchLibrary,
            List::History { .. } => Command::History,
            List::CalloutKind(_) => Command::CalloutKind,
            List::CodeLanguage(_) => Command::CodeLanguage,
            List::Corrections(..) | List::Remark(..) => Command::Corrections,
            List::Settings | List::Assistant => Command::Settings,
            List::Table(_) => Command::TableMenu,
            List::Image(_) => Command::ImageProperties,
            List::Move { .. } => Command::MoveDocument,
            List::Templates(_) => Command::NewFromTemplate,
        }
    }
}

#[derive(Debug)]
pub struct Chooser {
    pub title: String,
    pub query: Option<Field>,
    pub items: Vec<Item>,
    pub selected: usize,
    /// Said under the list: what is missing, or a hint.
    pub note: String,
    pub list: List,
}

fn on_off(on: bool) -> &'static str {
    if on { tr("on") } else { tr("off") }
}

/// The text a property's field shows; `None` when one line can't hold it.
fn property_text(value: &Value) -> Option<String> {
    match value {
        Value::Text(t) => Some(t.clone()),
        Value::List(items) if items.iter().all(|i| !i.contains(',')) => Some(items.join(", ")),
        Value::List(_) | Value::Complex => None,
    }
}

fn property_error(e: &PropError) -> &'static str {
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

fn caption_error(e: CaptionError) -> &'static str {
    match e {
        CaptionError::NoTable => tr("The table is gone."),
        CaptionError::Caption => {
            tr("A caption can't end with a backslash or with attributes in braces.")
        }
        CaptionError::Label => {
            tr("A label is tbl: and a name of letters, digits, - _ : or a point.")
        }
        CaptionError::Duplicate => tr("Another block already has this label."),
    }
}

/// What changed from `old` to `new`, line by line, with a little of what is around.
pub(crate) fn compared(old: &str, new: &str) -> Vec<DiffLine> {
    let mut out: Vec<DiffLine> = Vec::new();
    let hunks = diff::compare(old, new);
    let last = hunks.len().saturating_sub(1);
    let whole = |l: &str| vec![(Tag::Same, l.to_owned())];
    for (i, hunk) in hunks.into_iter().enumerate() {
        match hunk {
            Hunk::Same(text) => {
                let lines: Vec<&str> = text.lines().collect();
                let head = if i == 0 { 0 } else { CONTEXT };
                let tail = if i == last { 0 } else { CONTEXT };
                if lines.len() <= head + tail + 1 {
                    out.extend(lines.into_iter().map(whole));
                } else {
                    out.extend(lines[..head].iter().map(|l| whole(l)));
                    out.push(whole("⋯"));
                    out.extend(lines[lines.len() - tail..].iter().map(|l| whole(l)));
                }
            }
            Hunk::Changed(pieces) => {
                let mut line = DiffLine::new();
                for (tag, text) in pieces {
                    for part in text.split_inclusive('\n') {
                        let end = part.ends_with('\n');
                        line.push((tag, part.trim_end_matches('\n').to_owned()));
                        if end {
                            out.push(std::mem::take(&mut line));
                        }
                    }
                }
                if !line.is_empty() {
                    out.push(line);
                }
            }
        }
    }
    out
}

fn time_of(v: &Version) -> String {
    let t: DateTime<Local> = v.time().into();
    t.format("%Y-%m-%d %H:%M").to_string()
}

impl App {
    pub(crate) fn open_list(&mut self, title: &str, query: bool, list: List) {
        self.page.popup = None;
        self.overlay = Some(Overlay::List(Box::new(Chooser {
            title: title.to_owned(),
            query: query.then(Field::default),
            items: Vec::new(),
            selected: 0,
            note: String::new(),
            list,
        })));
        self.fill_list();
    }

    pub(crate) fn ask(&mut self, title: &str, text: impl Into<String>, hint: &str, ask: Ask) {
        self.page.popup = None;
        let mut field = Field::new(text);
        field.secret = ask == Ask::AssistantKey;
        self.overlay = Some(Overlay::Prompt(Prompt {
            title: title.to_owned(),
            field,
            hint: hint.to_owned(),
            error: None,
            ask,
        }));
    }

    // ---- commands -------------------------------------------------------------------------------------

    pub(crate) fn run_app(&mut self, cmd: Command, now: f64) {
        let on_document = matches!(
            cmd,
            Command::ToggleBacklinks
                | Command::KeepAsTemplate
                | Command::WordGoal
                | Command::BookLayout
                | Command::ToggleOutline
                | Command::ToggleProperties
                | Command::History
                | Command::DeleteHistory
                | Command::Export
                | Command::ExportPdf
                | Command::ExportOdt
                | Command::ExportEpub
                | Command::ExportHtml
                | Command::ExportLatex
                | Command::SourceView
        );
        if on_document && !self.has_doc() {
            self.say(tr("Open a document first."));
            return;
        }
        if let Some(place) = place_of(cmd)
            && (cmd != Command::FocusLibrary || self.library.is_some())
        {
            self.go_to_panel(place);
            return;
        }
        if matches!(
            cmd,
            Command::GoBack | Command::GoForward | Command::FocusMode | Command::TypewriterMode
        ) {
            // They are about the page.
            self.source = None;
        }
        match cmd {
            Command::SourceView => self.toggle_source(),
            Command::FocusMode | Command::TypewriterMode => {
                self.side.focused &= !self.has_doc();
                self.change_setting(match cmd {
                    Command::FocusMode => Setting::FocusMode,
                    _ => Setting::Typewriter,
                });
            }
            Command::Palette => self.open_list(tr("Commands and documents"), true, List::Palette),
            Command::SearchLibrary if self.links.index.is_none() => {
                self.say(tr("Choose a library folder first."));
            }
            Command::SearchLibrary => {
                self.links.within = self.chosen_folder();
                let title = match &self.links.within {
                    Some(f) => format!("{} “{}”", tr("Search in"), stem_of_folder(f)),
                    None => tr("Search in folder").to_owned(),
                };
                self.open_list(&title, true, List::Search(vec![]));
            }
            Command::Settings => self.open_list(tr("Settings"), false, List::Settings),
            Command::Help => self.open_manual(now),
            Command::About => self.say(format!(
                "Feuillet {}. {} https://github.com/kbarni/Feuillet",
                env!("CARGO_PKG_VERSION"),
                tr("Free software, under the GNU General Public License, version 3 or later.")
            )),
            Command::WordGoal => {
                let goal = self.page.editor.word_goal();
                let text = goal.map_or_else(String::new, |n| n.to_string());
                self.ask(
                    tr("Words to write"),
                    text,
                    tr("Empty: no goal"),
                    Ask::WordGoal,
                );
            }
            Command::DailyGoal => self.change_setting(Setting::DailyGoal),
            Command::BookLayout => {
                let said = match self.page.editor.toggle_book_layout(now) {
                    Ok(true) => tr("Exports of this document are laid out as a book."),
                    Ok(false) => tr("Exports of this document are laid out as a report."),
                    Err(e) => property_error(&e),
                };
                self.page.notice = Some(said.to_owned());
            }
            Command::History => self.open_history(),
            Command::DeleteHistory => {
                let text =
                    tr("Delete every earlier version of this document? This can't be undone.");
                let q = Question::new(text, vec![(tr("Delete them"), Answer::DeleteHistory)]);
                self.overlay = Some(Overlay::Question(q.or(tr("Cancel"))));
            }
            Command::GoBack | Command::GoForward => self.go_back(cmd == Command::GoForward, now),
            Command::NewDocument => self.new_document(now),
            Command::NewFromTemplate => self.ask_template(),
            Command::KeepAsTemplate => self.keep_as_template(),
            Command::FocusLibrary => {
                self.say(tr("Choose a library folder first."));
            }
            Command::ToggleSidebar => self.toggle_sidebar(),
            Command::ChooseLibrary => {
                let at = self.library.clone().or_else(std::env::home_dir);
                let at = at.map_or_else(String::new, |p| p.display().to_string());
                self.ask(tr("Library folder"), at, tr("Tab completes"), Ask::Library);
            }
            Command::RenameDocument
            | Command::MoveDocument
            | Command::TrashDocument
            | Command::ToggleFavourite => {
                let row = self.chosen_row();
                let row = row.filter(|p| cmd != Command::ToggleFavourite || !p.is_dir());
                let Some(path) = row else {
                    self.say(tr("Choose a document first."));
                    return;
                };
                match cmd {
                    Command::RenameDocument => {
                        self.ask(tr("New name"), stem(&path), "", Ask::Rename(path));
                    }
                    Command::MoveDocument => self.ask_place(&path),
                    Command::TrashDocument => self.ask_trash(&path, now),
                    _ => self.change_prefs(|p| p.toggle_favourite(&path)),
                }
            }
            Command::Export => self.ask_export(Format::Docx),
            Command::ExportPdf => self.ask_export(Format::Pdf),
            Command::ExportOdt => self.ask_export(Format::Odt),
            Command::ExportEpub => self.ask_export(Format::Epub),
            Command::ExportHtml => self.ask_export(Format::Html),
            Command::ExportLatex => self.ask_export(Format::Latex),
            Command::Import => {
                let hint = tr("A .docx, .odt or .html file. Tab completes");
                self.ask(tr("Import"), "", hint, Ask::Import);
            }
            _ => {}
        }
    }

    /// Commands on the text that ask something first. Returns whether `cmd` is one.
    pub(crate) fn ask_for_command(&mut self, cmd: Command) -> bool {
        let ed = &self.page.editor;
        let head = ed.selection().head;
        let block = ed.doc().get(head.block);
        let kind = block.map(|b| &b.kind);
        match cmd {
            Command::Link => {
                let (sel, url) = (ed.selection(), self.page.link_url());
                let hint = tr("Empty: no link");
                self.ask(tr("Address of the link"), url, hint, Ask::Link(sel));
            }
            Command::EquationLabel => match (kind, block.and_then(label_of)) {
                (Some(BlockKind::Math { .. }), label) => {
                    let hint = tr("Numbers the formula; empty: no label");
                    let ask = Ask::EquationLabel(head.block);
                    self.ask(
                        tr("Label of the formula"),
                        label.unwrap_or_default(),
                        hint,
                        ask,
                    );
                }
                _ => self.say(tr("The caret isn't in a formula.")),
            },
            Command::CalloutKind => match ed.callout_of(head.block) {
                Some(id) => {
                    self.open_list(tr("Kind of callout"), false, List::CalloutKind(id));
                }
                None => self.say(tr("The caret isn't in a callout.")),
            },
            Command::CodeLanguage => match kind {
                Some(BlockKind::Code { .. }) => {
                    let list = List::CodeLanguage(head.block);
                    self.open_list(tr("Language of the code"), true, list);
                }
                _ => self.say(tr("The caret isn't in a code block.")),
            },
            Command::TableMenu => match kind {
                Some(BlockKind::Table(_)) => {
                    self.open_list(tr("Table"), false, List::Table(head.block));
                }
                _ => self.say(tr("The caret isn't in a table.")),
            },
            Command::ImageProperties => match kind {
                Some(BlockKind::Image { .. }) => {
                    self.open_list(tr("Image"), false, List::Image(head.block));
                }
                _ => self.say(tr("The caret isn't on an image.")),
            },
            _ => return false,
        }
        true
    }

    fn ask_export(&mut self, format: Format) {
        let path = self.export_path(format);
        self.ask(
            tr("Export to"),
            path,
            tr("Tab completes"),
            Ask::Export(format),
        );
    }

    pub(crate) fn ask_picture(&mut self, typed: Option<(Pos, Pos)>) {
        if self.path().is_none() {
            self.say(tr(
                "Images are kept next to the document, and this one has no file yet.",
            ));
            return;
        }
        let hint = tr("Copied next to the document. Tab completes");
        self.ask(tr("Image file"), "", hint, Ask::Picture(typed));
    }

    pub(crate) fn ask_bibliography(&mut self) {
        if self.path().is_none() {
            self.say(tr("This document has no file yet."));
            return;
        }
        let hint = tr("Tab completes");
        self.ask(tr("Choose a bibliography"), "", hint, Ask::Bibliography);
    }

    /// Names the document's bibliography, and goes on to the citation.
    fn set_bibliography(&mut self, text: &str, now: f64) -> Result<(), String> {
        let file = self.typed_path(text);
        std::fs::File::open(&file).map_err(|e| e.to_string())?;
        let dir = self.path().and_then(Path::parent).map(Path::to_path_buf);
        let dir = dir.ok_or_else(|| tr("This document has no file yet.").to_owned())?;
        let library = self.library.as_deref();
        let inside = file.starts_with(&dir) || library.is_some_and(|l| file.starts_with(l));
        let name = feuillet_store::relink::between(&dir, &file).filter(|_| inside);
        let name = name.ok_or_else(|| {
            tr("The bibliography must be in the document's folder or in the library.").to_owned()
        })?;
        let value = feuillet_core::props::Value::Text(name);
        let ed = &mut self.page.editor;
        ed.set_property("bibliography", &value, now)
            .map_err(|e| e.to_string())?;
        self.page.insert_citation(now);
        Ok(())
    }

    pub(crate) fn ask_note(&mut self, label: &str) {
        let doc = self.page.editor.doc();
        let text = footnotes::definition(doc, label).map(|b| b.text.clone());
        let ask = Ask::Note(label.to_owned());
        self.ask(tr("Footnote"), text.unwrap_or_default(), "", ask);
    }

    pub(crate) fn select(&mut self, is: impl Fn(&Pick) -> bool) {
        if let Some(Overlay::List(c)) = &mut self.overlay {
            let row = c.items.iter().position(|i| is(&i.pick));
            c.selected = row.unwrap_or(c.selected);
        }
    }

    pub(crate) fn open_corrections(&mut self, at: Match, word: String) {
        let title = format!("{} “{word}”", tr("Corrections of"));
        self.open_list(&title, false, List::Corrections(at, word));
    }

    pub(crate) fn open_remark(&mut self, at: Match, text: String, remark: Remark) {
        let title = format!("{} “{text}”", tr("Corrections of"));
        self.open_list(&title, false, List::Remark(at, text, remark));
    }

    fn open_history(&mut self) {
        let versions = self
            .session
            .as_ref()
            .and_then(|s| Some(s.history()?.versions(s.path())));
        let versions = match versions {
            Some(Ok(v)) => v,
            Some(Err(e)) => {
                self.say(format!("{}: {e}", tr("The history can't be read")));
                return;
            }
            None => {
                self.say(tr("No history is kept for this document."));
                return;
            }
        };
        let list = List::History {
            versions,
            shown: None,
            scroll: 0,
        };
        self.open_list(tr("Earlier versions"), false, list);
        if let Some(e) = self.session.as_ref().and_then(|s| s.history_error()) {
            let text = format!("{}: {e}", tr("The last version couldn't be kept"));
            self.say(text);
        }
    }

    // ---- what the lists hold --------------------------------------------------------------------------

    pub(crate) fn fill_list(&mut self) {
        let Some(Overlay::List(mut c)) = self.overlay.take() else {
            return;
        };
        let query = c.query.as_ref().map_or("", |q| q.text.as_str());
        let empty = tr("Nothing found.").to_owned();
        let (items, note) = match &mut c.list {
            List::Palette => (self.palette(query), empty),
            List::Search(hits) => self.found(hits, query),
            List::History {
                versions,
                shown,
                scroll,
            } => {
                let items = versions
                    .iter()
                    .map(|v| item(time_of(v), "", Pick::Restore(*v)));
                let items: Vec<Item> = items.collect();
                c.selected = c.selected.min(items.len().saturating_sub(1));
                if shown.as_ref().is_none_or(|(i, _)| *i != c.selected) {
                    let lines = versions.get(c.selected).map(|v| self.compare_with(v));
                    *shown = lines.map(|l| (c.selected, l));
                    *scroll = 0;
                }
                let note = if items.is_empty() {
                    tr("No earlier versions yet.")
                } else {
                    tr("Enter restores the version. PgUp/PgDn scroll the changes")
                };
                (items, note.to_owned())
            }
            List::CalloutKind(id) => {
                let id = *id;
                let kinds = Family::ALL.iter().map(|f| {
                    let key = f.key().to_owned();
                    item(kind_name(&key), "", Pick::CalloutKind(id, key))
                });
                (kinds.collect(), String::new())
            }
            List::CodeLanguage(id) => (self.code_languages(*id, query), String::new()),
            List::Corrections(at, word) => self.corrections(*at, word),
            List::Remark(at, text, remark) => remark_items(*at, text, remark),
            List::Settings => self.settings_items(),
            List::Assistant => self.assistant_items(),
            List::Table(id) => (self.table_items(*id), String::new()),
            List::Image(id) => (self.image_items(*id), String::new()),
            List::Move { path, folders } => {
                let root = self.library.as_deref().unwrap_or(Path::new(""));
                let found = destinations(root, folders, path, query);
                let items = found.into_iter().map(|d| {
                    let detail = if d.new { tr("new folder") } else { "" };
                    item(d.label, detail, Pick::Move(path.clone(), d.path))
                });
                let hint = tr("Type a folder's name, or a new one");
                (items.collect(), hint.to_owned())
            }
            List::Templates(all) => {
                let none = if all.is_empty() {
                    how_to_make_one().to_owned()
                } else {
                    empty
                };
                let items = all
                    .iter()
                    .map(|t| item(t.label.as_str(), "", Pick::Template(t.path.clone())));
                (ranked(items, query, MAX_ITEMS, |i| i.label.clone()), none)
            }
        };
        // Some notes only say why a list is empty.
        let explains = matches!(c.list, List::Palette | List::Templates(_));
        c.note = if explains && !items.is_empty() {
            String::new()
        } else {
            note
        };
        c.items = items;
        c.selected = c.selected.min(c.items.len().saturating_sub(1));
        self.overlay = Some(Overlay::List(c));
    }

    fn folder_of(&self, path: &Path) -> String {
        let root = self.library.as_deref();
        let inside = root.and_then(|r| path.parent()?.strip_prefix(r).ok());
        inside.map(|p| p.display().to_string()).unwrap_or_default()
    }

    /// Commands, documents and libraries. Before anything is typed: the documents used last, the
    /// favourites first.
    fn palette(&self, query: &str) -> Vec<Item> {
        let current = self.path();
        let in_table = self.has_doc() && self.page.in_table();
        let prefs = self.prefs();
        let favourites = prefs.map_or(&[][..], |p| &p.favourites);
        let mut docs: Vec<&PathBuf> = self.side.documents().map(|e| &e.path).collect();
        docs.retain(|p| Some(p.as_path()) != current);
        let rank = |p: &PathBuf| {
            let recent = prefs.and_then(|q| q.recent.iter().position(|r| r == p));
            (!favourites.contains(p), recent.unwrap_or(usize::MAX))
        };
        docs.sort_by_key(|p| rank(p));
        let docs = docs.into_iter().map(|p| {
            let star = if favourites.contains(p) { "★ " } else { "" };
            item(
                format!("{star}{}", stem(p)),
                self.folder_of(p),
                Pick::Open(p.clone()),
            )
        });
        let commands = keys::all()
            .filter(|a| *a != Act::Core(Command::Palette))
            .filter(|a| in_table || !matches!(a, Act::Core(Command::Table(_) | Command::TableMenu)))
            .map(|a| {
                item(
                    a.name(),
                    a.shown(self.enhanced).unwrap_or_default(),
                    Pick::Act(a),
                )
            });
        let libraries = prefs.map_or(&[][..], |p| &p.libraries).iter();
        let libraries = libraries
            .filter(|l| self.library.as_ref() != Some(l))
            .map(|l| item(stem(l), tr("library"), Pick::Library(l.clone())));
        if query.trim().is_empty() {
            // Room for the commands under the documents.
            return docs.take(8).chain(commands).chain(libraries).collect();
        }
        let all = commands.chain(docs).chain(libraries);
        ranked(all, query, MAX_ITEMS, |i| match &i.pick {
            Pick::Act(_) => i.label.clone(),
            _ => format!("{} {}", i.label, i.detail),
        })
    }

    fn found(&self, hits: &[Hits], query: &str) -> (Vec<Item>, String) {
        let mut items = Vec::new();
        for h in hits {
            for &(block, start, end) in &h.matches {
                let text = h.doc.blocks.get(block).map_or("", String::as_str);
                items.push(item(
                    around(text, start),
                    h.doc.name.clone(),
                    Pick::Target(Target {
                        path: h.doc.path.clone(),
                        block,
                        start,
                        end,
                    }),
                ));
            }
        }
        let total: usize = hits.iter().map(|h| h.total).sum();
        let note = if query.trim().is_empty() {
            tr("Type what to look for in every document.").to_owned()
        } else if total == 0 {
            tr("Nothing found.").to_owned()
        } else {
            format!(
                "{} {total} · {} {}",
                tr("Matches:"),
                tr("documents:"),
                hits.len()
            )
        };
        let note = format!("{}  {note}", options_text(self.links.opts));
        (items, note)
    }

    pub(crate) fn outline(&self) -> Vec<Item> {
        let blocks = self.page.editor.doc().blocks().iter();
        blocks
            .filter_map(|b| match b.kind {
                BlockKind::Heading(level) => {
                    let text = comments::without(b);
                    let text = if text.trim().is_empty() {
                        tr("(untitled heading)").to_owned()
                    } else {
                        text.into_owned()
                    };
                    let mut i = item(text, "", Pick::Heading(b.id));
                    i.indent = 2 * usize::from(level.saturating_sub(1));
                    Some(i)
                }
                _ => None,
            })
            .collect()
    }

    pub(crate) fn backlinks(&self) -> Vec<Item> {
        let (Some(index), Some(path)) = (&self.links.index, self.path()) else {
            return Vec::new();
        };
        let links = index.backlinks(path).into_iter().map(|(d, l)| {
            let text = d.blocks.get(l.block).map_or("", String::as_str);
            let target = Target {
                path: d.path.clone(),
                block: l.block,
                start: l.start,
                end: l.end,
            };
            item(around(text, l.start), d.name.clone(), Pick::Target(target))
        });
        links.collect()
    }

    /// What changed between a version and the document as it is now.
    fn compare_with(&self, v: &Version) -> Vec<DiffLine> {
        let read = |h: &History, p: &Path| h.read(p, v).map_err(|e| e.to_string());
        let said = |text: String| vec![vec![(Tag::Same, text)]];
        let session = self.session.as_ref();
        match session.and_then(|s| Some(read(s.history()?, s.path()))) {
            Some(Ok(old)) => {
                let old = feuillet_md::write(&feuillet_md::read(&old));
                let now = feuillet_md::write(self.page.editor.doc());
                if old == now {
                    return said(tr("The same as the document now.").to_owned());
                }
                compared(&old, &now)
            }
            Some(Err(e)) => said(format!("{}: {e}", tr("This version can't be read"))),
            None => Vec::new(),
        }
    }

    /// The version on disk compared with the document, while they conflict.
    pub(crate) fn conflict_lines(&self) -> Vec<DiffLine> {
        let disk = self.session.as_ref().and_then(|s| s.conflicting());
        let Some(disk) = disk else { return Vec::new() };
        let said =
            tr("Struck out: only on disk. Underlined: only in your version. PgUp and PgDn scroll.");
        let mut lines = vec![vec![(Tag::Same, said.to_owned())], Vec::new()];
        lines.extend(compared(&disk, &feuillet_md::write(self.page.editor.doc())));
        lines.push(Vec::new());
        lines
    }

    pub(crate) fn properties(&self) -> Vec<Item> {
        let fm = self.page.editor.doc().front_matter.as_deref();
        if fm.is_some() && props::body(fm).is_none() {
            let text = tr("The properties of this file can't be edited here.");
            return vec![item(text, "", Pick::Nothing)];
        }
        let mut items: Vec<Item> = props::properties(fm)
            .into_iter()
            .map(|p| {
                let shown = property_text(&p.value);
                let shown = shown.unwrap_or_else(|| tr("(can't be edited here)").to_owned());
                item(p.key.clone(), shown, Pick::Property(p.key, p.value))
            })
            .collect();
        let add = Pick::Ask(Box::new((Ask::NewProperty, String::new())));
        items.push(item(tr("Add a property…"), "", add));
        items
    }

    fn code_languages(&self, id: BlockId, query: &str) -> Vec<Item> {
        let all = LANGUAGES
            .iter()
            .map(|l| item(*l, "", Pick::CodeLanguage(id, (*l).to_owned())));
        let none = item(tr("Plain text"), "", Pick::CodeLanguage(id, String::new()));
        let mut items = ranked(std::iter::once(none).chain(all), query, MAX_ITEMS, |i| {
            i.label.clone()
        });
        let typed = query.trim();
        let known = items.iter().any(|i| i.label == typed);
        if !typed.is_empty() && !known && !typed.contains(char::is_whitespace) {
            items.push(item(
                typed,
                tr("as typed"),
                Pick::CodeLanguage(id, typed.to_owned()),
            ));
        }
        items
    }

    fn corrections(&mut self, at: Match, word: &str) -> (Vec<Item>, String) {
        let found = self.spelling.proof.checker.as_mut();
        let found = found.map(|c| c.suggestions(word));
        let (words, note) = match found {
            Some(Suggestions::Ready(w)) if w.is_empty() => (w, tr("No corrections found.")),
            Some(Suggestions::Ready(w)) => (w, ""),
            Some(Suggestions::Pending) => (vec![], tr("Looking for corrections…")),
            None => (vec![], ""),
        };
        let mut items: Vec<Item> = words
            .into_iter()
            .map(|w| item(w.clone(), "", Pick::Replace(at, w)))
            .collect();
        let word = word.to_owned();
        items.push(item(
            tr("Add to the dictionary"),
            "",
            Pick::AddWord(word.clone()),
        ));
        items.push(item(
            tr("Ignore until Feuillet closes"),
            "",
            Pick::IgnoreWord(word),
        ));
        (items, note.to_owned())
    }

    fn settings_items(&self) -> (Vec<Item>, String) {
        let s = &self.settings;
        let t = &s.typography;
        let language = s.language.clone().unwrap_or_else(|| {
            let system = self.spelling.system.as_deref().unwrap_or("en");
            format!("{} ({system})", tr("the system's"))
        });
        let interface = s.interface.map_or(tr("the system's"), Language::name);
        let rows = [
            (
                tr("Check spelling"),
                on_off(!s.spelling_off).to_owned(),
                Setting::Spelling,
            ),
            (
                tr("Language of documents that don't say theirs"),
                language,
                Setting::Language,
            ),
            (
                tr("Quotes: \"word\" becomes “word”"),
                on_off(t.quotes).to_owned(),
                Setting::Quotes,
            ),
            (
                tr("Style of the quotes"),
                t.style.map_or_else(
                    || tr("That of the document's language").to_owned(),
                    QuoteStyle::sample,
                ),
                Setting::QuoteStyle,
            ),
            (
                tr("Apostrophes: it's becomes it’s"),
                on_off(t.apostrophes).to_owned(),
                Setting::Apostrophes,
            ),
            (
                tr("Arrows: ->, <-, <->, => and <=> become →, ←, ↔, ⇒ and ⇔"),
                on_off(t.arrows).to_owned(),
                Setting::Arrows,
            ),
            (
                tr("French: no-break spaces before : ; ! ?"),
                on_off(t.spaces).to_owned(),
                Setting::Spaces,
            ),
            (
                tr("French: ... becomes …"),
                on_off(t.ellipsis).to_owned(),
                Setting::Ellipsis,
            ),
            (
                tr("French: -- and --- become dashes"),
                on_off(t.dashes).to_owned(),
                Setting::Dashes,
            ),
            (
                Command::FocusMode.name(),
                on_off(s.focus_mode).to_owned(),
                Setting::FocusMode,
            ),
            (
                Command::TypewriterMode.name(),
                on_off(s.typewriter).to_owned(),
                Setting::Typewriter,
            ),
            (
                tr("Language of the interface"),
                interface.to_owned(),
                Setting::Interface,
            ),
            (
                tr("Check grammar, in documents in English"),
                on_off(!s.grammar_off).to_owned(),
                Setting::Grammar,
            ),
            (
                tr("Frames in the proportions of the pictures"),
                on_off(!s.frames_off).to_owned(),
                Setting::Frames,
            ),
            (
                tr("Words to write each day"),
                s.daily_goal
                    .map_or_else(|| on_off(false).to_owned(), |n| n.to_string()),
                Setting::DailyGoal,
            ),
        ];
        let mut items: Vec<Item> = rows
            .into_iter()
            .map(|(name, value, s)| item(name, value, Pick::Setting(s)))
            .collect();
        items.push(item(
            tr("Writing assistant…"),
            self.assistant_host(),
            Pick::AssistantSettings,
        ));
        items.extend(self.spelling.words.iter().map(|w| {
            let label = format!("{} “{w}”", tr("Remove from the dictionary:"));
            item(label, "", Pick::RemoveWord(w.clone()))
        }));
        (items, tr("The colours are the terminal's own.").to_owned())
    }

    fn table_items(&self, id: BlockId) -> Vec<Item> {
        let mut items: Vec<Item> = keys::all()
            .filter(|a| matches!(a, Act::Core(Command::Table(_))))
            .map(|a| {
                item(
                    a.name(),
                    a.shown(self.enhanced).unwrap_or_default(),
                    Pick::Act(a),
                )
            })
            .collect();
        if let Some(BlockKind::Table(t)) = self.page.editor.doc().get(id).map(|b| &b.kind) {
            let label = t.attrs.id.clone().unwrap_or_default();
            for (name, value, ask) in [
                (tr("Caption"), t.caption.clone(), Ask::TableCaption(id)),
                (tr("Label"), label, Ask::TableLabel(id)),
            ] {
                let pick = Pick::Ask(Box::new((ask, value.clone())));
                items.push(item(name, value, pick));
            }
        }
        items
    }

    /// A picture's alignment; anything else than left and right is shown centred.
    fn alignment(&self, id: BlockId) -> Option<&str> {
        match self.page.editor.doc().get(id).map(|b| &b.kind) {
            Some(BlockKind::Image { attrs, .. }) => attrs.get("align"),
            _ => None,
        }
    }

    fn image_items(&self, id: BlockId) -> Vec<Item> {
        let Some(BlockKind::Image { url, attrs }) = self.page.editor.doc().get(id).map(|b| &b.kind)
        else {
            return Vec::new();
        };
        let align = match self.alignment(id) {
            Some("left") => tr("Left"),
            Some("right") => tr("Right"),
            _ => tr("Centre"),
        };
        let align = item(tr("Alignment"), align, Pick::Align(id));
        let width = |a: &Attrs| a.get("width").unwrap_or_default().to_owned();
        [
            (tr("File or address"), url.clone(), Ask::ImageUrl(id)),
            (tr("Width"), width(attrs), Ask::ImageWidth(id)),
            (
                tr("Label"),
                attrs.id.clone().unwrap_or_default(),
                Ask::ImageLabel(id),
            ),
        ]
        .into_iter()
        .map(|(name, value, ask)| {
            let pick = Pick::Ask(Box::new((ask, value.clone())));
            item(name, value, pick)
        })
        .chain([align])
        .collect()
    }

    /// Takes in what came from other threads. Returns whether the open list changed.
    pub(crate) fn update_lists(&mut self) -> bool {
        let found = self.take_hits();
        let Some(Overlay::List(c)) = &mut self.overlay else {
            return false;
        };
        match (&mut c.list, found) {
            (List::Search(hits), Some(found)) => {
                *hits = found;
                c.selected = 0;
            }
            (List::Corrections(..), _) => {}
            _ => return false,
        }
        let before = c.items.clone();
        self.fill_list();
        !matches!(&self.overlay, Some(Overlay::List(c)) if c.items == before)
    }

    /// The text of the open field changed.
    pub(crate) fn overlay_changed(&mut self) {
        match &mut self.overlay {
            Some(Overlay::Prompt(p)) => p.error = None,
            Some(Overlay::List(c)) => {
                c.selected = 0;
                let query = c
                    .query
                    .as_ref()
                    .map_or_else(String::new, |q| q.text.clone());
                if let List::Search(hits) = &mut c.list {
                    if query.trim().is_empty() {
                        hits.clear();
                    }
                    self.search_library(&query);
                }
                self.fill_list();
            }
            _ => {}
        }
    }

    // ---- keys and clicks ------------------------------------------------------------------------------

    pub(crate) fn move_in_list(&mut self, rows: isize) {
        self.scroll_assistant(rows);
        if let Some(Overlay::Question(q)) = &mut self.overlay {
            q.scroll = q.scroll.saturating_add_signed(rows);
        }
        if let Some(Overlay::List(c)) = &mut self.overlay {
            let last = c.items.len().saturating_sub(1);
            c.selected = c.selected.saturating_add_signed(rows).min(last);
            if matches!(c.list, List::History { .. }) {
                self.fill_list();
            }
        }
    }

    pub(crate) fn press_in_list(&mut self, row: usize, now: f64) {
        match &mut self.overlay {
            Some(Overlay::List(c)) if row < c.items.len() => {
                // Restoring a version takes a second click: the first one shows it.
                let shows = matches!(c.list, List::History { .. }) && c.selected != row;
                c.selected = row;
                if shows {
                    self.fill_list();
                } else {
                    self.take_item(now);
                }
            }
            Some(Overlay::Assistant(run)) => {
                if let Some(Some(i)) = run.rows.get(row).copied() {
                    run.choose(i, true);
                }
            }
            Some(Overlay::Question(q)) if row < q.buttons.len() => {
                q.selected = row;
                self.answer(now);
            }
            _ => {}
        }
    }

    pub(crate) fn overlay_key(&mut self, k: &KeyEvent, now: f64) {
        let act = Act::for_key(k, false);
        if act == Some(Act::Paste) {
            self.run(Act::Paste, now);
            return;
        }
        if self.assistant_key(k, now) {
            return;
        }
        if k.code == KeyCode::Esc {
            self.overlay = None;
            return;
        }
        match &mut self.overlay {
            Some(Overlay::Question(q)) => {
                let n = q.buttons.len();
                match k.code {
                    KeyCode::Up | KeyCode::Left | KeyCode::BackTab => {
                        q.selected = (q.selected + n - 1) % n;
                    }
                    KeyCode::Down | KeyCode::Right | KeyCode::Tab => {
                        q.selected = (q.selected + 1) % n;
                    }
                    KeyCode::PageUp => q.scroll = q.scroll.saturating_sub(10),
                    KeyCode::PageDown => q.scroll = q.scroll.saturating_add(10),
                    KeyCode::Enter => self.answer(now),
                    _ => {}
                }
            }
            Some(Overlay::Prompt(p)) => match k.code {
                KeyCode::Enter => self.apply_prompt(now),
                KeyCode::Tab if p.takes_path() => self.complete_path(),
                _ => {
                    if p.field.key(k) {
                        self.overlay_changed();
                    }
                }
            },
            Some(Overlay::List(c)) => {
                if act == Some(Act::Core(c.list.command())) {
                    self.overlay = None;
                    return;
                }
                self.list_key(k, now);
            }
            Some(Overlay::Assistant(_) | Overlay::Feedback(_)) | None => {}
        }
    }

    fn list_key(&mut self, k: &KeyEvent, now: f64) {
        let Some(Overlay::List(c)) = &mut self.overlay else {
            return;
        };
        match k.code {
            KeyCode::Up => self.move_in_list(-1),
            KeyCode::Down | KeyCode::Tab => self.move_in_list(1),
            KeyCode::BackTab => self.move_in_list(-1),
            KeyCode::PageUp | KeyCode::PageDown => {
                let down = k.code == KeyCode::PageDown;
                if let List::History { shown, scroll, .. } = &mut c.list {
                    let last = shown.as_ref().map_or(0, |(_, l)| l.len().saturating_sub(1));
                    let to = scroll.saturating_add_signed(if down { 10 } else { -10 });
                    *scroll = to.min(last);
                } else {
                    self.move_in_list(if down { 10 } else { -10 });
                }
            }
            KeyCode::Home if c.query.is_none() => self.move_in_list(isize::MIN),
            KeyCode::End if c.query.is_none() => self.move_in_list(isize::MAX),
            KeyCode::Enter => self.take_item(now),
            KeyCode::Char(' ') if matches!(c.list, List::Settings) => self.take_item(now),
            KeyCode::Char(o @ ('c' | 'w'))
                if k.modifiers == KeyModifiers::ALT && matches!(c.list, List::Search(_)) =>
            {
                let opts = &mut self.links.opts;
                let on = match o {
                    'c' => &mut opts.exact,
                    _ => &mut opts.whole_word,
                };
                *on = !*on;
                self.overlay_changed();
            }
            _ => {
                if c.query.as_mut().is_some_and(|q| q.key(k)) {
                    self.overlay_changed();
                }
            }
        }
    }

    /// Does what the selected row says, and closes the list, unless more can be changed in it.
    fn take_item(&mut self, now: f64) {
        let Some(Overlay::List(c)) = &self.overlay else {
            return;
        };
        let Some(pick) = c.items.get(c.selected).map(|i| i.pick.clone()) else {
            return;
        };
        let stays = matches!(
            pick,
            Pick::Nothing | Pick::RemoveWord(_) | Pick::Restore(_) | Pick::Align(_)
        ) || matches!(&pick, Pick::Setting(s) if !matches!(s, Setting::Language | Setting::DailyGoal));
        if !stays {
            self.overlay = None;
        }
        self.take(pick, now);
    }

    /// Does what a row says, of a list or of the sidebar.
    pub(crate) fn take(&mut self, pick: Pick, now: f64) {
        if matches!(pick, Pick::Heading(_) | Pick::Target(_)) {
            // It leads to a place in the text.
            self.source = None;
            self.side.focused = false;
        }
        match pick {
            Pick::Nothing => {}
            Pick::Backlinks => {
                self.tabs.backlinks = !self.tabs.backlinks;
                self.fill_panel();
            }
            Pick::Act(a) => self.run(a, now),
            Pick::Open(path) => {
                self.open(&path, now);
            }
            Pick::Library(root) => {
                if let Err(e) = self.open_library(&root, now) {
                    self.say(format!("{} {}: {e}", tr("Can't open"), root.display()));
                }
            }
            Pick::Move(path, dir) => {
                if let Err(e) = self.move_to(&path, &dir, now) {
                    self.say(format!("{} “{}”. {e}", tr("Not moved:"), stem(&path)));
                }
            }
            Pick::Template(path) => {
                let ask = Ask::FromTemplate(path.clone());
                self.ask(tr("Name of the new document"), stem(&path), "", ask);
            }
            Pick::Target(t) => self.open_target(&t, now),
            Pick::Heading(b) => {
                self.leave_place();
                self.page.go_to_block(b);
            }
            Pick::Restore(v) => self.restore(&v, now),
            Pick::Property(key, value) => match property_text(&value) {
                Some(text) => {
                    let hint = match value {
                        Value::List(_) => tr("Separated by commas"),
                        _ => "",
                    };
                    self.ask(&key.clone(), text, hint, Ask::Property(key, value));
                }
                None => self.say(tr(
                    "This value isn't one line of text; it can't be edited here.",
                )),
            },
            Pick::CalloutKind(b, kind) => self.page.editor.set_callout_kind(b, &kind, now),
            Pick::CodeLanguage(b, l) => self.page.editor.set_code_language(b, &l, now),
            Pick::Replace(m, word) => {
                self.page.editor.replace(&[m], &word, now);
                self.page.after_edit();
            }
            Pick::AddWord(w) => self.change_words(&w, true),
            Pick::IgnoreWord(w) => {
                if let Some(c) = &mut self.spelling.proof.checker {
                    c.ignore(&w);
                }
            }
            Pick::IgnoreRemark(message, text) => {
                if let Some(g) = &mut self.spelling.proof.grammar {
                    g.ignore(&message, &text);
                }
            }
            Pick::RemoveWord(w) => {
                self.change_words(&w, false);
                self.fill_list();
            }
            Pick::Setting(s) => self.change_setting(s),
            Pick::AssistantSettings => self.open_assistant_settings(),
            Pick::ForgetServer => self.forget_server(),
            Pick::Reasoning => self.switch_reasoning(),
            Pick::Align(b) => {
                let next = match self.alignment(b) {
                    Some("left") => None,
                    Some("right") => Some("left"),
                    _ => Some("right"),
                };
                self.page.editor.set_image_attr(b, "align", next, now);
                self.fill_list();
            }
            Pick::Ask(what) => {
                let (ask, text) = *what;
                let title = match ask {
                    Ask::NewProperty => tr("Name of the property"),
                    Ask::TableCaption(_) => tr("Caption of the table"),
                    Ask::ImageUrl(_) => tr("File or address of the image"),
                    Ask::ImageWidth(_) => tr("Width of the image"),
                    Ask::AssistantServer => tr("Server address"),
                    Ask::AssistantModel => tr("Model"),
                    Ask::AssistantKey => tr("Key of the server"),
                    _ => tr("Label"),
                };
                let hint = match ask {
                    Ask::ImageWidth(_) => tr("50%, 8cm… Empty: its own size"),
                    Ask::AssistantServer => tr(
                        "Any server with an OpenAI-compatible API, on this computer or online, such as \
http://localhost:11434/v1. When you run one of the assistant's commands, the text it works on is sent to this \
server, and nothing else of your documents: not their names, their properties or the addresses of their links.",
                    ),
                    Ask::AssistantModel => tr("Its name on the server"),
                    Ask::AssistantKey => {
                        tr("Kept in the system's keyring, and sent to this server only.")
                    }
                    _ => "",
                };
                self.ask(title, text, hint, ask);
            }
        }
    }

    pub(crate) fn remove_property(&mut self, key: &str, now: f64) {
        if let Err(e) = self.page.editor.remove_property(key, now) {
            self.say(property_error(&e));
        }
        self.fill_panel();
    }

    fn change_setting(&mut self, s: Setting) {
        let t = &mut self.settings.typography;
        let rule = match s {
            Setting::Interface => {
                self.next_language();
                return;
            }
            Setting::Spelling => &mut self.settings.spelling_off,
            Setting::Grammar => &mut self.settings.grammar_off,
            Setting::Frames => &mut self.settings.frames_off,
            Setting::Quotes => &mut t.quotes,
            Setting::QuoteStyle => {
                // The next one: that of the language, then each of those there are.
                let mut all = std::iter::once(None).chain(QuoteStyle::ALL.map(Some));
                all.find(|s| *s == t.style);
                t.style = all.next().flatten();
                self.keep_settings();
                self.fill_list();
                return;
            }
            Setting::Arrows => &mut t.arrows,
            Setting::Spaces => &mut t.spaces,
            Setting::Apostrophes => &mut t.apostrophes,
            Setting::Ellipsis => &mut t.ellipsis,
            Setting::Dashes => &mut t.dashes,
            Setting::FocusMode => &mut self.settings.focus_mode,
            Setting::Typewriter => &mut self.settings.typewriter,
            Setting::DailyGoal => {
                let goal = self.settings.daily_goal;
                let text = goal.map_or_else(String::new, |n| n.to_string());
                let (title, hint) = (tr("Words to write each day"), tr("Empty: no goal"));
                self.ask(title, text, hint, Ask::DailyGoal);
                return;
            }
            Setting::Language => {
                let now = self.settings.language.clone().unwrap_or_default();
                let hint = tr("fr, en_US… Empty: the system's");
                self.ask(tr("Language"), now, hint, Ask::Language);
                return;
            }
        };
        *rule = !*rule;
        self.page.follow_caret = true;
        self.keep_settings();
        self.fill_list();
    }

    /// Puts the interface in the language after the one in use: the system's, then each of those there are.
    fn next_language(&mut self) {
        let mut all = std::iter::once(None).chain(Language::ALL.map(Some));
        all.find(|l| *l == self.settings.interface);
        self.settings.interface = all.next().flatten();
        use_language(self.settings.interface, self.spelling.system.as_deref());
        self.keep_settings();
        self.open_list(tr("Settings"), false, List::Settings);
        self.select(|p| *p == Pick::Setting(Setting::Interface));
    }

    pub(crate) fn keep_settings(&mut self) {
        let s = self.settings.clone();
        self.change_prefs(|p| {
            p.interface = s.interface;
            p.spelling_off = s.spelling_off;
            p.grammar_off = s.grammar_off;
            p.frames_off = s.frames_off;
            p.language = s.language;
            p.typography = s.typography;
            p.focus_mode = s.focus_mode;
            p.typewriter = s.typewriter;
            p.daily_goal = s.daily_goal;
            p.assistant = s.assistant;
        });
    }

    fn restore(&mut self, v: &Version, now: f64) {
        let Some(s) = &mut self.session else { return };
        let text = match s.history().map(|h| h.read(s.path(), v)) {
            Some(Ok(text)) => text,
            Some(Err(e)) => {
                self.say(format!("{}: {e}", tr("This version can't be read")));
                return;
            }
            None => return,
        };
        if s.restore(&mut self.page, &text, now) {
            self.overlay = None;
            self.say(tr("Restored. Undo goes back to the text before."));
        } else {
            let why = s.history_error().unwrap_or_default().to_owned();
            let what = tr("Not restored, because the present text can't be kept in the history");
            self.say(format!("{what}: {why}"));
        }
    }

    fn answer(&mut self, now: f64) {
        let Some(Overlay::Question(mut q)) = self.overlay.take() else {
            return;
        };
        if q.selected >= q.buttons.len() {
            return;
        }
        match q.buttons.swap_remove(q.selected).1 {
            Answer::Nothing => {}
            Answer::KeepMine => {
                if let Some(s) = &mut self.session {
                    s.keep_mine(&self.page);
                }
            }
            Answer::UseDisk => {
                if let Some(s) = &mut self.session {
                    s.use_disk(&mut self.page, now);
                }
            }
            Answer::Quit => self.quit_now(),
            Answer::Create(name) => {
                if let Some(path) = self.create_linked(&name) {
                    self.open(&path, now);
                }
            }
            Answer::Relink(docs) => self.relink(docs, now),
            Answer::DeleteHistory => {
                let deleted = self
                    .session
                    .as_ref()
                    .and_then(|s| Some(s.history()?.delete(s.path())));
                match deleted {
                    Some(Err(e)) => {
                        self.say(format!("{}: {e}", tr("Can't delete the history")));
                    }
                    _ => self.say(tr("The earlier versions are deleted.")),
                }
            }
            Answer::Trash(path) => self.trash_document(&path, now),
            Answer::Overwrite(path, format) => self.export_to(&path, format),
        }
    }

    /// Does what the prompt is for. When it can't be done, the prompt stays and says why.
    fn apply_prompt(&mut self, now: f64) {
        let Some(Overlay::Prompt(mut p)) = self.overlay.take() else {
            return;
        };
        let text = p.field.text.clone();
        if let Err(e) = self.apply(&p.ask, &text, now) {
            p.error = Some(e);
            self.overlay = Some(Overlay::Prompt(p));
        }
    }

    fn apply(&mut self, ask: &Ask, text: &str, now: f64) -> Result<(), String> {
        let ed = &mut self.page.editor;
        match ask {
            Ask::Rename(path) => return self.rename_document(path, text, now),
            Ask::FromTemplate(path) => return self.new_from_template(path, text, now),
            Ask::Link(sel) => self.page.set_link(text, *sel, now),
            Ask::Library => return self.open_library(&self.typed_path(text), now),
            Ask::Export(format) => {
                if text.trim().is_empty() {
                    return Err(tr("Type the name of the file.").to_owned());
                }
                let path = self.typed_path(text);
                if self.path() == Some(path.as_path()) {
                    return Err(tr("This is the document itself.").to_owned());
                }
                if path.is_dir() {
                    return Err(tr("This is a folder.").to_owned());
                }
                if path.exists() {
                    let what = format!("{} {}", path.display(), tr("exists already."));
                    let yes = (tr("Replace it"), Answer::Overwrite(path, *format));
                    let q = Question::new(&what, vec![yes]).or(tr("Cancel"));
                    self.overlay = Some(Overlay::Question(q));
                } else {
                    self.export_to(&path, *format);
                }
            }
            Ask::Import => return self.import_from(&self.typed_path(text), now),
            Ask::Picture(typed) => return self.add_picture(text, *typed, now),
            Ask::Bibliography => return self.set_bibliography(text, now),
            Ask::ImageUrl(b) => {
                if text.trim().is_empty() {
                    return Err(tr("An image needs a file or an address.").to_owned());
                }
                ed.set_image_url(*b, text.trim(), now);
            }
            Ask::ImageWidth(b) => {
                let mut width = text.trim().to_owned();
                if width.parse::<f32>().is_ok() {
                    width.push('%');
                }
                if !is_length(&width) {
                    return Err(tr("A width is a number with %, cm, mm, in, pt or px.").to_owned());
                }
                ed.set_image_width(*b, Some(width.as_str()).filter(|w| !w.is_empty()), now);
            }
            Ask::ImageLabel(b) => {
                return ed.set_image_label(*b, text, now).map_err(|e| {
                    let why = match e {
                        figure::LabelError::BadName => {
                            tr("A label is one word: letters, digits, - _ : and dots.")
                        }
                        figure::LabelError::Taken => tr("Another block already has this label."),
                    };
                    why.to_owned()
                });
            }
            Ask::EquationLabel(b) => {
                return ed.set_equation_label(*b, text, now).map_err(|e| {
                    let why = match e {
                        math::LabelError::Invalid => {
                            tr("Use letters, digits, - and _, without spaces.")
                        }
                        math::LabelError::Taken => tr("Another block has this label."),
                    };
                    why.to_owned()
                });
            }
            Ask::TableCaption(b) | Ask::TableLabel(b) => {
                let Some(BlockKind::Table(t)) = ed.doc().get(*b).map(|b| &b.kind) else {
                    return Err(caption_error(CaptionError::NoTable).to_owned());
                };
                let (caption, label) = match ask {
                    Ask::TableCaption(_) => {
                        (text.to_owned(), t.attrs.id.clone().unwrap_or_default())
                    }
                    _ => (t.caption.clone(), text.to_owned()),
                };
                let set = ed.set_table_caption(*b, &caption, &label, now);
                return set.map_err(|e| caption_error(e).to_owned());
            }
            Ask::Note(label) => ed.set_footnote_text(label, text, now),
            Ask::NewProperty => {
                let key = text.trim();
                let is_list = matches!(key, "tags" | "aliases" | "keywords" | "authors");
                let value = if is_list {
                    Value::List(Vec::new())
                } else {
                    Value::Text(String::new())
                };
                let added = ed.add_property(key, &value, now);
                added.map_err(|e| property_error(&e).to_owned())?;
                self.ask(key, "", "", Ask::Property(key.to_owned(), value));
            }
            Ask::Property(key, old) => {
                let value = match old {
                    Value::List(_) => {
                        let items = text.split(',').map(str::trim).filter(|s| !s.is_empty());
                        Value::List(items.map(str::to_owned).collect())
                    }
                    _ => Value::Text(text.trim().to_owned()),
                };
                let set = ed.set_property(key, &value, now);
                set.map_err(|e| property_error(&e).to_owned())?;
                self.show_property(key);
            }
            Ask::WordGoal => {
                let set = ed.set_word_goal(text, now);
                return set.map_err(|e| property_error(&e).to_owned());
            }
            Ask::DailyGoal => {
                let goal = parse_goal(text);
                if goal.is_none() && !text.trim().is_empty() {
                    return Err(property_error(&PropError::NotANumber).to_owned());
                }
                self.settings.daily_goal = goal;
                self.keep_settings();
            }
            Ask::AssistantServer | Ask::AssistantModel | Ask::AssistantKey => {
                return self.set_assistant(ask, text);
            }
            Ask::AssistantRequest(task) => return self.send_request(*task, text),
            Ask::Language => {
                let tag = text.trim();
                let valid = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
                if !tag.chars().all(valid) {
                    return Err(tr("A language is written like fr or en_US.").to_owned());
                }
                self.settings.language = Some(tag.to_owned()).filter(|t| !t.is_empty());
                self.keep_settings();
                self.open_list(tr("Settings"), false, List::Settings);
                self.select(|p| *p == Pick::Setting(Setting::Language));
            }
        }
        Ok(())
    }

    /// Copies a picture next to the document, and puts it at the caret or in place of what was typed.
    fn add_picture(
        &mut self,
        text: &str,
        typed: Option<(Pos, Pos)>,
        now: f64,
    ) -> Result<(), String> {
        let file = self.typed_path(text);
        let dir = self.path().and_then(Path::parent).map(Path::to_path_buf);
        let dir = dir.ok_or_else(|| tr("This document has no file yet.").to_owned())?;
        if !attachments::is_picture(&file) {
            return Err(tr("This file isn't a picture.").to_owned());
        }
        let url = attachments::attach_file(&dir, &file).map_err(|e| e.to_string())?;
        let attrs = Attrs::default();
        let block = NewBlock::new(BlockKind::Image { url, attrs }, "");
        let ed = &mut self.page.editor;
        match typed {
            Some((from, to)) => ed.convert_typed(from, to, BlockAction::Insert(block), now),
            None => ed.insert_block(block, now),
        }
        self.page.after_edit();
        Ok(())
    }

    /// Tab in a path: completes it as far as the names in the folder agree, and lists them.
    fn complete_path(&mut self) {
        let Some(Overlay::Prompt(p)) = &self.overlay else {
            return;
        };
        let folders_only = p.ask == Ask::Library;
        let typed = p.field.text.clone();
        let cut = typed.rfind(std::path::is_separator).map_or(0, |i| i + 1);
        let (folder, start) = typed.split_at(cut);
        let Ok(entries) = std::fs::read_dir(self.typed_path(folder)) else {
            return;
        };
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .filter(|e| !folders_only || e.path().is_dir())
            .filter_map(|e| {
                let dir = if e.path().is_dir() { "/" } else { "" };
                Some(format!("{}{dir}", e.file_name().to_str()?))
            })
            .filter(|n| n.starts_with(start) && (start.starts_with('.') || !n.starts_with('.')))
            .collect();
        names.sort();
        let Some(first) = names.first() else { return };
        let common = names.iter().fold(first.as_str(), |c, n| {
            let same = c.char_indices().zip(n.chars()).find(|((_, a), b)| a != b);
            &c[..same.map_or(c.len().min(n.len()), |((i, _), _)| i)]
        });
        let text = format!("{folder}{common}");
        let hint = if names.len() > 1 {
            names
                .iter()
                .take(12)
                .cloned()
                .collect::<Vec<_>>()
                .join("  ")
        } else {
            String::new()
        };
        if let Some(Overlay::Prompt(p)) = &mut self.overlay {
            p.field = Field::new(text);
            p.hint = hint;
            p.error = None;
        }
    }
}

/// Whether a picture's width is one: a number and a unit. Nothing is one too.
fn is_length(width: &str) -> bool {
    let units = ["%", "cm", "mm", "in", "pt", "px", "em"];
    let number = units.iter().find_map(|u| width.strip_suffix(u));
    width.is_empty()
        || number.is_some_and(|n| {
            n.trim()
                .parse::<f32>()
                .is_ok_and(|n| n > 0.0 && n.is_finite())
        })
}

/// A piece of a text on one line, from a little before char `at`.
fn around(text: &str, at: usize) -> String {
    let from = at.saturating_sub(24);
    let piece: String = text.chars().skip(from).take(160).collect();
    let line = piece.split_whitespace().collect::<Vec<_>>().join(" ");
    if from > 0 { format!("…{line}") } else { line }
}

fn stem_of_folder(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

/// What can be done about a mistake of grammar, and what it is.
fn remark_items(at: Match, text: &str, remark: &Remark) -> (Vec<Item>, String) {
    let fixes = remark.fixes.iter().map(|f| {
        let label = if f.is_empty() { tr("Take it out") } else { f };
        item(label, "", Pick::Replace(at, f.clone()))
    });
    let ignore = Pick::IgnoreRemark(remark.message.clone(), text.to_owned());
    let ignore = item(tr("Ignore until Feuillet closes"), "", ignore);
    (
        fixes.chain(std::iter::once(ignore)).collect(),
        remark.message.clone(),
    )
}
