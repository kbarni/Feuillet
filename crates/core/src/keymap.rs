//! Every command with its name and shortcut. The keyboard handlers, tooltips and palettes of the front ends
//! all read this one table, so a shortcut shown is the shortcut that works. Keys have their own type here:
//! each front end translates them to its toolkit's.

use crate::containers::callout;
use crate::i18n::tr;
use crate::{Align, BlockKind, Editor, Mark, TableAction, math, table_edit};

/// The keys shortcuts use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// A letter (upper case), a digit or a punctuation mark.
    Char(char),
    /// `F1` to `F12`.
    F(u8),
    Enter,
    Tab,
    Up,
    Down,
    Left,
    Right,
}

/// A key with its modifiers. `ctrl` is the Command key on a Mac.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: Key,
}

impl Shortcut {
    pub const fn plain(key: Key) -> Self {
        Self {
            ctrl: false,
            alt: false,
            shift: false,
            key,
        }
    }

    pub const fn ctrl(key: Key) -> Self {
        Self {
            ctrl: true,
            ..Self::plain(key)
        }
    }

    pub const fn alt(key: Key) -> Self {
        Self {
            alt: true,
            ..Self::plain(key)
        }
    }

    pub const fn shift(self) -> Self {
        Self {
            shift: true,
            ..self
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Undo,
    Redo,
    SelectAll,
    Bold,
    Italic,
    Underline,
    Strike,
    Code,
    Highlight,
    /// Opens the link popover; handled by the view.
    Link,
    Paragraph,
    Heading(u8),
    BulletList,
    NumberedList,
    Checklist,
    Quote,
    Divider,
    /// Puts the selected blocks in a callout, or takes a callout's content out of it.
    Callout,
    Toggle,
    Unwrap,
    /// Callouts, code blocks and footnotes: handled by the view (`editor/widgets.rs`).
    ToggleFold,
    CalloutKind,
    ToggleCollapsible,
    CodeBlock,
    CodeLanguage,
    CopyCode,
    Footnote,
    EditFootnote,
    FollowFootnote,
    DeleteUnusedFootnotes,
    /// A note to self, that isn't exported.
    Comment,
    /// The selection as an inline formula, or back.
    InlineMath,
    InsertFormula,
    /// Opens the label popover; handled by the view.
    EquationLabel,
    /// Starts a citation and lists the works of the bibliography; handled by the view.
    InsertCitation,
    /// Asks for picture files; handled by the view.
    InsertImage,
    /// Opens the popover of the caret's picture; handled by the view.
    ImageProperties,
    InsertTable,
    /// Works on the table the caret is in.
    Table(TableAction),
    /// Opens the table menu; handled by the view.
    TableMenu,
    ToggleChecked,
    Indent,
    Outdent,
    LineBreak,
    /// Pastes the clipboard as plain text; handled by the view.
    PastePlain,
    MoveUp,
    MoveDown,
    MoveSectionUp,
    MoveSectionDown,
    DuplicateBlocks,
    DeleteBlocks,
    /// Find and replace in the document; handled by the view.
    Find,
    Replace,
    FindNext,
    FindPrevious,
    /// Corrections of the word at the caret, and the next misspelled word; handled by the view.
    Corrections,
    NextMistake,
    /// The writing assistant corrects the selection or the block; handled by the app.
    AssistantCorrect,
    AssistantReformulate,
    AssistantDevelop,
    /// It asks for the language first.
    AssistantTranslate,
    /// The user says in their own words what to change, or asks something about the text.
    AssistantChange,
    AssistantQuestion,
    /// It reads the whole document, and changes nothing.
    AssistantFeedback,
    /// Follow the link at the caret, copy a link to its block; handled by the view.
    FollowLink,
    CopyBlockLink,
    /// App commands, handled by the app.
    SearchLibrary,
    ToggleBacklinks,
    GoBack,
    GoForward,
    Palette,
    NewDocument,
    /// A document made from one of the folder of templates, and the open one kept as a template there.
    NewFromTemplate,
    KeepAsTemplate,
    FocusLibrary,
    ChooseLibrary,
    /// These act on the sidebar's row with the focus (a document or, but for the last, a folder), or on the
    /// open document.
    RenameDocument,
    MoveDocument,
    TrashDocument,
    ToggleFavourite,
    Settings,
    /// Opens the manual that comes with the program, as a library.
    Help,
    About,
    /// Looks for a newer version of the program (the desktop app only).
    CheckUpdates,
    /// How the page is shown while writing: the block being written stands out, its line stays in the middle.
    FocusMode,
    TypewriterMode,
    /// The size the document is shown in (the desktop app only: a terminal has its own).
    ZoomIn,
    ZoomOut,
    ZoomReset,
    /// The document as the Markdown of its file, to read.
    SourceView,
    /// The document as a mind map ([`crate::map`]), and what only the map has: a new idea next to the chosen
    /// one or under it, and the idea moved under the one above it or out of the one it is under.
    MapView,
    IdeaBeside,
    IdeaUnder,
    IdeaIn,
    IdeaOut,
    /// Asks for the number of words the document should have ([`crate::props::WORD_GOAL`]).
    WordGoal,
    /// Lays the exports of the document out as a book, or as a report again ([`crate::props::LAYOUT`]).
    BookLayout,
    ManuscriptLayout,
    /// A table of contents in the exports as a book.
    BookContents,
    /// Asks for the number of words to write each day.
    DailyGoal,
    /// These go to a tab of the sidebar, as `SearchLibrary`, `ToggleBacklinks` and `FocusLibrary` do
    /// ([`crate::sidebar`]).
    ToggleOutline,
    ToggleProperties,
    ToggleSidebar,
    History,
    DeleteHistory,
    /// Prints the document as its PDF export looks (the desktop app only).
    Print,
    Export,
    ExportPdf,
    ExportOdt,
    ExportEpub,
    ExportHtml,
    ExportLatex,
    Import,
}

pub const ALL: [Command; 134] = [
    Command::SearchLibrary,
    Command::ToggleBacklinks,
    Command::GoBack,
    Command::GoForward,
    Command::FollowLink,
    Command::CopyBlockLink,
    Command::ToggleOutline,
    Command::ToggleProperties,
    Command::ToggleSidebar,
    Command::History,
    Command::DeleteHistory,
    Command::Print,
    Command::Export,
    Command::ExportPdf,
    Command::ExportOdt,
    Command::ExportEpub,
    Command::ExportHtml,
    Command::ExportLatex,
    Command::Import,
    Command::Find,
    Command::Replace,
    Command::FindNext,
    Command::FindPrevious,
    Command::Corrections,
    Command::NextMistake,
    Command::AssistantCorrect,
    Command::AssistantReformulate,
    Command::AssistantDevelop,
    Command::AssistantTranslate,
    Command::AssistantChange,
    Command::AssistantQuestion,
    Command::AssistantFeedback,
    Command::Palette,
    Command::NewDocument,
    Command::NewFromTemplate,
    Command::KeepAsTemplate,
    Command::FocusLibrary,
    Command::ChooseLibrary,
    Command::RenameDocument,
    Command::MoveDocument,
    Command::TrashDocument,
    Command::ToggleFavourite,
    Command::Settings,
    Command::Help,
    Command::About,
    Command::CheckUpdates,
    Command::FocusMode,
    Command::TypewriterMode,
    Command::ZoomIn,
    Command::ZoomOut,
    Command::ZoomReset,
    Command::SourceView,
    Command::MapView,
    Command::IdeaBeside,
    Command::IdeaUnder,
    Command::IdeaIn,
    Command::IdeaOut,
    Command::WordGoal,
    Command::DailyGoal,
    Command::BookLayout,
    Command::ManuscriptLayout,
    Command::BookContents,
    Command::Undo,
    Command::Redo,
    Command::SelectAll,
    Command::Bold,
    Command::Italic,
    Command::Underline,
    Command::Strike,
    Command::Code,
    Command::Highlight,
    Command::Link,
    Command::Paragraph,
    Command::Heading(1),
    Command::Heading(2),
    Command::Heading(3),
    Command::BulletList,
    Command::NumberedList,
    Command::Checklist,
    Command::Quote,
    Command::Divider,
    Command::Callout,
    Command::Toggle,
    Command::Unwrap,
    Command::ToggleFold,
    Command::CalloutKind,
    Command::ToggleCollapsible,
    Command::CodeBlock,
    Command::CodeLanguage,
    Command::CopyCode,
    Command::Footnote,
    Command::EditFootnote,
    Command::FollowFootnote,
    Command::DeleteUnusedFootnotes,
    Command::Comment,
    Command::InsertCitation,
    Command::InlineMath,
    Command::InsertFormula,
    Command::EquationLabel,
    Command::InsertImage,
    Command::ImageProperties,
    Command::MoveUp,
    Command::MoveDown,
    Command::MoveSectionUp,
    Command::MoveSectionDown,
    Command::DuplicateBlocks,
    Command::DeleteBlocks,
    Command::ToggleChecked,
    Command::Indent,
    Command::Outdent,
    Command::LineBreak,
    Command::PastePlain,
    Command::InsertTable,
    Command::TableMenu,
    // After Indent and Outdent, which Tab finds first and which do the same in a table.
    Command::Table(TableAction::NextCell),
    Command::Table(TableAction::PreviousCell),
    Command::Table(TableAction::RowAbove),
    Command::Table(TableAction::RowBelow),
    Command::Table(TableAction::DeleteRow),
    Command::Table(TableAction::MoveRowUp),
    Command::Table(TableAction::MoveRowDown),
    Command::Table(TableAction::ColumnLeft),
    Command::Table(TableAction::ColumnRight),
    Command::Table(TableAction::DeleteColumn),
    Command::Table(TableAction::MoveColumnLeft),
    Command::Table(TableAction::MoveColumnRight),
    Command::Table(TableAction::SortAscending),
    Command::Table(TableAction::SortDescending),
    Command::Table(TableAction::MergeCells),
    Command::Table(TableAction::SplitCells),
    Command::Table(TableAction::Align(Align::None)),
    Command::Table(TableAction::Align(Align::Left)),
    Command::Table(TableAction::Align(Align::Center)),
    Command::Table(TableAction::Align(Align::Right)),
];

/// Extra keys for a command, besides its main shortcut (not shown).
pub const ALIASES: [(Command, Shortcut); 8] = [
    (Command::Redo, Shortcut::ctrl(Key::Char('Y'))),
    // The key of the full stop on a French keyboard, where Shift makes it one.
    (Command::Corrections, Shortcut::ctrl(Key::Char(';'))),
    // The key of the slash there: Shift makes it one, and systems differ on which of the two they report.
    (Command::SourceView, Shortcut::ctrl(Key::Char('/')).shift()),
    (Command::SourceView, Shortcut::ctrl(Key::Char(':'))),
    // The plus is on the key of the equals sign, with Shift, on French and English keyboards alike.
    (Command::ZoomIn, Shortcut::ctrl(Key::Char('+')).shift()),
    (Command::ZoomIn, Shortcut::ctrl(Key::Char('='))),
    (Command::ZoomIn, Shortcut::ctrl(Key::Char('=')).shift()),
    // Digits are typed with Shift on a French keyboard.
    (Command::ZoomReset, Shortcut::ctrl(Key::Char('0')).shift()),
];

impl Command {
    pub fn name(self) -> &'static str {
        match self {
            Command::Undo => tr("Undo"),
            Command::Redo => tr("Redo"),
            Command::SelectAll => tr("Select all"),
            Command::Bold => tr("Bold"),
            Command::Italic => tr("Italic"),
            Command::Underline => tr("Underline"),
            Command::Strike => tr("Strikethrough"),
            Command::Code => tr("Inline code"),
            Command::Highlight => tr("Highlight"),
            Command::Link => tr("Link…"),
            Command::Paragraph => tr("Turn into text"),
            Command::Heading(1) => tr("Turn into heading 1"),
            Command::Heading(2) => tr("Turn into heading 2"),
            Command::Heading(_) => tr("Turn into heading 3"),
            Command::BulletList => tr("Turn into bulleted list"),
            Command::NumberedList => tr("Turn into numbered list"),
            Command::Checklist => tr("Turn into checklist"),
            Command::Quote => tr("Turn into quote"),
            Command::Divider => tr("Insert divider"),
            Command::Callout => tr("Put in a callout"),
            Command::Toggle => tr("Put in a toggle"),
            Command::Unwrap => tr("Take out of the callout"),
            Command::ToggleFold => tr("Fold or unfold the toggle"),
            Command::CalloutKind => tr("Change the kind of callout…"),
            Command::ToggleCollapsible => tr("Make the callout a toggle or not"),
            Command::CodeBlock => tr("Turn into code block"),
            Command::CodeLanguage => tr("Change the language of the code…"),
            Command::CopyCode => tr("Copy the code block"),
            Command::Footnote => tr("Insert footnote"),
            Command::EditFootnote => tr("Edit the footnote"),
            Command::FollowFootnote => tr("Go to the footnote or back to the text"),
            Command::DeleteUnusedFootnotes => tr("Delete unused footnotes"),
            Command::Comment => tr("Insert a note to self (not exported)"),
            Command::InlineMath => tr("Inline formula"),
            Command::InsertFormula => tr("Insert formula"),
            Command::EquationLabel => tr("Equation label…"),
            Command::InsertCitation => tr("Insert citation…"),
            Command::InsertImage => tr("Insert image…"),
            Command::ImageProperties => tr("Image properties…"),
            Command::InsertTable => tr("Insert table"),
            Command::TableMenu => tr("Table options…"),
            Command::Table(action) => match action {
                TableAction::NextCell => tr("Go to next cell"),
                TableAction::PreviousCell => tr("Go to previous cell"),
                TableAction::RowAbove => tr("Insert row above"),
                TableAction::RowBelow => tr("Insert row below"),
                TableAction::ColumnLeft => tr("Insert column left"),
                TableAction::ColumnRight => tr("Insert column right"),
                TableAction::DeleteRow => tr("Delete row"),
                TableAction::DeleteColumn => tr("Delete column"),
                TableAction::MoveRowUp => tr("Move row up"),
                TableAction::MoveRowDown => tr("Move row down"),
                TableAction::MoveColumnLeft => tr("Move column left"),
                TableAction::MoveColumnRight => tr("Move column right"),
                TableAction::SortAscending => tr("Sort table by this column, ascending"),
                TableAction::SortDescending => tr("Sort table by this column, descending"),
                TableAction::MergeCells => tr("Merge the selected cells"),
                TableAction::SplitCells => tr("Split the merged cell"),
                TableAction::Align(Align::None) => tr("Default column alignment"),
                TableAction::Align(Align::Left) => tr("Align column left"),
                TableAction::Align(Align::Center) => tr("Center column"),
                TableAction::Align(Align::Right) => tr("Align column right"),
            },
            Command::ToggleChecked => tr("Check or uncheck"),
            Command::Indent => tr("Indent"),
            Command::Outdent => tr("Outdent"),
            Command::LineBreak => tr("Line break"),
            Command::PastePlain => tr("Paste as plain text"),
            Command::MoveUp => tr("Move block up"),
            Command::MoveDown => tr("Move block down"),
            Command::MoveSectionUp => tr("Move section up"),
            Command::MoveSectionDown => tr("Move section down"),
            Command::DuplicateBlocks => tr("Duplicate block"),
            Command::DeleteBlocks => tr("Delete block"),
            Command::Find => tr("Find in document"),
            Command::Replace => tr("Find and replace"),
            Command::FindNext => tr("Next match"),
            Command::FindPrevious => tr("Previous match"),
            Command::Corrections => tr("Correct this mistake…"),
            Command::NextMistake => tr("Next mistake"),
            Command::AssistantCorrect => tr("Correct grammar and spelling (writing assistant)"),
            Command::AssistantReformulate => tr("Reformulate (writing assistant)"),
            Command::AssistantDevelop => tr("Develop this idea (writing assistant)"),
            Command::AssistantTranslate => tr("Translate… (writing assistant)"),
            Command::AssistantChange => tr("Ask for a change… (writing assistant)"),
            Command::AssistantQuestion => tr("Ask a question… (writing assistant)"),
            Command::AssistantFeedback => tr("Give feedback on the document (writing assistant)"),
            Command::FollowLink => tr("Follow link"),
            Command::CopyBlockLink => tr("Copy link to this block"),
            Command::SearchLibrary => tr("Search in folder"),
            Command::ToggleBacklinks => tr("Show the documents that link here"),
            Command::GoBack => tr("Go back"),
            Command::GoForward => tr("Go forward"),
            Command::Palette => tr("Search commands and documents"),
            Command::NewDocument => tr("New document"),
            Command::NewFromTemplate => tr("New document from a template…"),
            Command::KeepAsTemplate => tr("Save a copy as a template"),
            Command::FocusLibrary => tr("Show the folder's documents"),
            Command::Settings => tr("Settings…"),
            Command::Help => tr("Open the manual"),
            Command::About => tr("About Feuillet"),
            Command::CheckUpdates => tr("Check for updates"),
            Command::FocusMode => tr("Focus mode: only the current block stands out"),
            Command::TypewriterMode => tr("Typewriter mode: the current line stays in the middle"),
            Command::ZoomIn => tr("Zoom in: larger text"),
            Command::ZoomOut => tr("Zoom out: smaller text"),
            Command::ZoomReset => tr("Zoom back to 100 %"),
            Command::SourceView => tr("Show the Markdown source or go back"),
            Command::MapView => tr("Show the mind map or go back"),
            Command::IdeaBeside => tr("Mind map: add an idea beside this one"),
            Command::IdeaUnder => tr("Mind map: add an idea under this one"),
            Command::IdeaIn => tr("Mind map: put the idea under the one above it"),
            Command::IdeaOut => tr("Mind map: move the idea out, beside the one it is under"),
            Command::WordGoal => tr("Set a word goal…"),
            Command::DailyGoal => tr("Set a daily goal…"),
            Command::BookLayout => tr("Lay out exports as a book, or as a report again"),
            Command::ManuscriptLayout => {
                tr("Lay out exports as a manuscript for publishers, or as a report again")
            }
            Command::BookContents => {
                tr("Put a table of contents in exports as a book, or take it out")
            }
            Command::ChooseLibrary => tr("Open another library folder…"),
            Command::RenameDocument => tr("Rename the document or folder…"),
            Command::MoveDocument => tr("Move the document or folder to another folder…"),
            Command::TrashDocument => tr("Move the document or folder to the trash"),
            Command::ToggleFavourite => tr("Add the document to favourites or remove it"),
            Command::ToggleOutline => tr("Show the outline"),
            Command::ToggleProperties => tr("Show the properties"),
            Command::ToggleSidebar => tr("Show or hide the sidebar"),
            Command::History => tr("Version history"),
            Command::DeleteHistory => tr("Delete this document's history…"),
            Command::Print => tr("Print…"),
            Command::Export => tr("Export as Word document (.docx)…"),
            Command::ExportPdf => tr("Export as PDF…"),
            Command::ExportOdt => tr("Export as OpenDocument text (.odt)…"),
            Command::ExportEpub => tr("Export as e-book (.epub)…"),
            Command::ExportHtml => tr("Export as web page (.html)…"),
            Command::ExportLatex => tr("Export as LaTeX (.tex)…"),
            Command::Import => tr("Import a document (.docx, .odt, .html)…"),
        }
    }

    pub fn shortcut(self) -> Option<Shortcut> {
        let ctrl = |c| Shortcut::ctrl(Key::Char(c));
        let ctrl_shift = |c| ctrl(c).shift();
        let ctrl_alt = |c| Shortcut {
            alt: true,
            ..ctrl(c)
        };
        let (plain, alt) = (Shortcut::plain, Shortcut::alt);
        Some(match self {
            Command::Undo => ctrl('Z'),
            Command::Redo => ctrl_shift('Z'),
            Command::SelectAll => ctrl('A'),
            Command::Bold => ctrl('B'),
            Command::Italic => ctrl('I'),
            Command::Underline => ctrl('U'),
            Command::Strike => ctrl_shift('X'),
            Command::Code => ctrl('E'),
            Command::Highlight => ctrl_shift('H'),
            Command::Link => ctrl('K'),
            Command::Paragraph => ctrl_alt('0'),
            Command::Heading(1) => ctrl_alt('1'),
            Command::Heading(2) => ctrl_alt('2'),
            Command::Heading(_) => ctrl_alt('3'),
            Command::BulletList => ctrl_shift('8'),
            Command::NumberedList => ctrl_shift('7'),
            Command::Checklist => ctrl_shift('9'),
            Command::Quote => ctrl_shift('.'),
            Command::InlineMath => ctrl_shift('M'),
            Command::Comment => ctrl_shift('N'),
            Command::ToggleFold => ctrl_shift('T'),
            Command::Divider
            | Command::Callout
            | Command::Toggle
            | Command::Unwrap
            | Command::CalloutKind
            | Command::ToggleCollapsible
            | Command::CodeBlock
            | Command::CodeLanguage
            | Command::CopyCode
            | Command::Footnote
            | Command::EditFootnote
            | Command::FollowFootnote
            | Command::DeleteUnusedFootnotes
            | Command::InsertFormula
            | Command::EquationLabel
            | Command::InsertCitation
            | Command::InsertImage
            | Command::ImageProperties
            | Command::InsertTable
            | Command::TableMenu => return None,
            Command::Table(action) => match action {
                TableAction::NextCell => plain(Key::Tab),
                TableAction::PreviousCell => plain(Key::Tab).shift(),
                TableAction::MoveColumnLeft => alt(Key::Left).shift(),
                TableAction::MoveColumnRight => alt(Key::Right).shift(),
                _ => return None,
            },
            Command::ToggleChecked => Shortcut::ctrl(Key::Enter),
            Command::Indent => plain(Key::Tab),
            Command::Outdent => plain(Key::Tab).shift(),
            Command::LineBreak => plain(Key::Enter).shift(),
            Command::PastePlain => ctrl_shift('V'),
            Command::MoveUp => alt(Key::Up),
            Command::MoveDown => alt(Key::Down),
            Command::MoveSectionUp => alt(Key::Up).shift(),
            Command::MoveSectionDown => alt(Key::Down).shift(),
            Command::DuplicateBlocks => ctrl_shift('D'),
            Command::DeleteBlocks => ctrl_shift('K'),
            Command::Find => ctrl('F'),
            Command::Replace => ctrl('H'),
            Command::FindNext => plain(Key::F(3)),
            Command::FindPrevious => plain(Key::F(3)).shift(),
            Command::Corrections => ctrl('.'),
            Command::NextMistake => plain(Key::F(7)),
            Command::AssistantCorrect => ctrl_shift('G'),
            Command::AssistantChange => ctrl_shift('A'),
            Command::AssistantReformulate
            | Command::AssistantDevelop
            | Command::AssistantTranslate
            | Command::AssistantQuestion
            | Command::AssistantFeedback => return None,
            Command::FollowLink => alt(Key::Enter),
            Command::CopyBlockLink => return None,
            Command::SearchLibrary => ctrl_shift('F'),
            Command::ToggleBacklinks => ctrl_shift('L'),
            // On macOS, Option+arrow moves by words.
            Command::GoBack if cfg!(target_os = "macos") => ctrl('['),
            Command::GoForward if cfg!(target_os = "macos") => ctrl(']'),
            Command::GoBack => alt(Key::Left),
            Command::GoForward => alt(Key::Right),
            Command::Palette => ctrl('P'),
            Command::NewDocument => ctrl('N'),
            Command::NewFromTemplate | Command::KeepAsTemplate => return None,
            Command::FocusLibrary => ctrl_shift('E'),
            Command::Settings => ctrl(','),
            Command::Help => plain(Key::F(1)),
            Command::About | Command::CheckUpdates => return None,
            Command::FocusMode => plain(Key::F(8)),
            Command::TypewriterMode => plain(Key::F(8)).shift(),
            Command::ZoomIn => ctrl('+'),
            Command::ZoomOut => ctrl('-'),
            Command::ZoomReset => ctrl('0'),
            Command::SourceView => ctrl('/'),
            Command::MapView => ctrl('M'),
            // These work in the map only ([`Command::is_idea`]).
            Command::IdeaBeside => plain(Key::Enter),
            Command::IdeaUnder => plain(Key::Tab),
            Command::IdeaIn => alt(Key::Right).shift(),
            Command::IdeaOut => alt(Key::Left).shift(),
            Command::WordGoal
            | Command::DailyGoal
            | Command::BookLayout
            | Command::ManuscriptLayout
            | Command::BookContents => return None,
            Command::ChooseLibrary => ctrl('O'),
            Command::RenameDocument => plain(Key::F(2)),
            Command::MoveDocument | Command::TrashDocument | Command::ToggleFavourite => {
                return None;
            }
            Command::ToggleOutline => ctrl_shift('O'),
            Command::ToggleProperties => ctrl_shift('I'),
            Command::ToggleSidebar => plain(Key::F(9)),
            Command::History => ctrl_shift('Y'),
            Command::Import
            | Command::Print
            | Command::DeleteHistory
            | Command::ExportPdf
            | Command::ExportOdt
            | Command::ExportEpub
            | Command::ExportHtml
            | Command::Export
            | Command::ExportLatex => return None,
        })
    }

    /// The mark a formatting command toggles.
    pub fn mark(self) -> Option<Mark> {
        Some(match self {
            Command::Bold => Mark::Bold,
            Command::Italic => Mark::Italic,
            Command::Underline => Mark::Underline,
            Command::Strike => Mark::Strike,
            Command::Code => Mark::Code,
            Command::Highlight => Mark::Highlight,
            _ => return None,
        })
    }

    /// Whether this is a find command: they work while the find bar has focus too.
    pub fn is_find(self) -> bool {
        matches!(
            self,
            Command::Find | Command::Replace | Command::FindNext | Command::FindPrevious
        )
    }

    /// Whether this is a command of the writing assistant.
    pub fn is_assistant(self) -> bool {
        matches!(
            self,
            Command::AssistantCorrect
                | Command::AssistantReformulate
                | Command::AssistantDevelop
                | Command::AssistantTranslate
                | Command::AssistantChange
                | Command::AssistantQuestion
                | Command::AssistantFeedback
        )
    }

    /// Whether this is a command only the mind map has: its shortcut means something else on the page.
    pub fn is_idea(self) -> bool {
        matches!(
            self,
            Command::IdeaBeside | Command::IdeaUnder | Command::IdeaIn | Command::IdeaOut
        )
    }

    /// Whether the app runs this command, rather than the editor.
    pub fn is_app(self) -> bool {
        matches!(
            self,
            Command::Palette
                | Command::SearchLibrary
                | Command::ToggleBacklinks
                | Command::GoBack
                | Command::GoForward
                | Command::NewDocument
                | Command::NewFromTemplate
                | Command::KeepAsTemplate
                | Command::FocusLibrary
                | Command::ChooseLibrary
                | Command::RenameDocument
                | Command::MoveDocument
                | Command::TrashDocument
                | Command::ToggleFavourite
                | Command::Settings
                | Command::Help
                | Command::About
                | Command::CheckUpdates
                | Command::FocusMode
                | Command::TypewriterMode
                | Command::ZoomIn
                | Command::ZoomOut
                | Command::ZoomReset
                | Command::SourceView
                | Command::MapView
                | Command::WordGoal
                | Command::DailyGoal
                | Command::BookLayout
                | Command::ManuscriptLayout
                | Command::BookContents
                | Command::ToggleOutline
                | Command::ToggleProperties
                | Command::ToggleSidebar
                | Command::History
                | Command::DeleteHistory
                | Command::Print
                | Command::Export
                | Command::ExportPdf
                | Command::ExportOdt
                | Command::ExportEpub
                | Command::ExportHtml
                | Command::ExportLatex
                | Command::Import
        )
    }

    /// Runs the command on the editor. Returns false for the commands the front end handles itself
    /// ([`Command::Link`], [`Command::PastePlain`]).
    pub fn run(self, ed: &mut Editor, now: f64) -> bool {
        if let Some(mark) = self.mark() {
            ed.toggle_mark(mark, now);
            return true;
        }
        let list = |ordered, checked| BlockKind::ListItem { ordered, checked };
        match self {
            Command::Undo => ed.undo(),
            Command::Redo => ed.redo(),
            Command::SelectAll => ed.select_all(),
            Command::Paragraph => ed.set_kind(BlockKind::Paragraph, now),
            Command::Heading(n) => ed.set_kind(BlockKind::Heading(n), now),
            Command::BulletList => ed.set_kind(list(false, None), now),
            Command::NumberedList => ed.set_kind(list(true, None), now),
            Command::Checklist => ed.set_kind(list(false, Some(false)), now),
            Command::Quote => ed.set_kind(BlockKind::Quote, now),
            Command::Divider => ed.insert_divider(now),
            Command::Callout => ed.wrap_in_callout(callout("note", false), now),
            Command::Toggle => ed.wrap_in_callout(callout("note", true), now),
            Command::Unwrap => ed.unwrap_callout(now),
            Command::CodeBlock => ed.turn_into_code(now),
            Command::InlineMath => ed.toggle_inline_math(now),
            Command::InsertFormula => ed.insert_block(math::formula(), now),
            Command::MoveUp => ed.move_blocks(true, now),
            Command::MoveDown => ed.move_blocks(false, now),
            Command::MoveSectionUp => ed.move_section(None, true, now),
            Command::MoveSectionDown => ed.move_section(None, false, now),
            Command::DuplicateBlocks => ed.duplicate_blocks(now),
            Command::DeleteBlocks => ed.delete_blocks(now),
            Command::ToggleChecked => ed.toggle_checked(now),
            Command::InsertTable => ed.insert_block(table_edit::new_table(3, 3), now),
            Command::Table(action) => return ed.table_action(action, now),
            // In a table, Tab goes through the cells.
            Command::Indent => {
                if !ed.table_action(TableAction::NextCell, now) {
                    ed.indent(1, now);
                }
            }
            Command::Outdent => {
                if !ed.table_action(TableAction::PreviousCell, now) {
                    ed.indent(-1, now);
                }
            }
            Command::LineBreak => ed.line_break(now),
            Command::Comment => return ed.insert_comment(now),
            _ => return false,
        }
        true
    }
}
