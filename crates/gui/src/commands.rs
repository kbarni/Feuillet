//! Editor commands with their names and shortcuts. The keyboard handler, the toolbar's tooltips and (in
//! M2) the palette all read this one table, so a shortcut shown is the shortcut that works.

use egui::{Key, KeyboardShortcut, Modifiers};
use feuillet_core::{Align, BlockKind, Editor, Mark, TableAction, table_edit};

use crate::editor::new_callout;
use crate::i18n::tr;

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
    /// The selection as an inline formula, or back.
    InlineMath,
    InsertFormula,
    /// Opens the label popover; handled by the view.
    EquationLabel,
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
    FocusLibrary,
    ChooseLibrary,
    /// These three act on the sidebar's row with the focus, or on the open document.
    RenameDocument,
    TrashDocument,
    ToggleFavourite,
    Settings,
    ToggleOutline,
    ToggleProperties,
    History,
    DeleteHistory,
    Export,
    ExportPdf,
    ExportOdt,
    ExportEpub,
    ExportHtml,
    ExportLatex,
    Import,
}

pub const ALL: [Command; 99] = [
    Command::SearchLibrary,
    Command::ToggleBacklinks,
    Command::GoBack,
    Command::GoForward,
    Command::FollowLink,
    Command::CopyBlockLink,
    Command::ToggleOutline,
    Command::ToggleProperties,
    Command::History,
    Command::DeleteHistory,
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
    Command::Palette,
    Command::NewDocument,
    Command::FocusLibrary,
    Command::ChooseLibrary,
    Command::RenameDocument,
    Command::TrashDocument,
    Command::ToggleFavourite,
    Command::Settings,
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
    Command::Table(TableAction::Align(Align::None)),
    Command::Table(TableAction::Align(Align::Left)),
    Command::Table(TableAction::Align(Align::Center)),
    Command::Table(TableAction::Align(Align::Right)),
];

/// Extra keys for a command, besides its main shortcut (not shown).
const ALIASES: [(Command, KeyboardShortcut); 2] = [
    (
        Command::Redo,
        KeyboardShortcut::new(Modifiers::COMMAND, Key::Y),
    ),
    // The key of the full stop on a French keyboard, where Shift makes it one.
    (
        Command::Corrections,
        KeyboardShortcut::new(Modifiers::COMMAND, Key::Semicolon),
    ),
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
            Command::InlineMath => tr("Inline formula"),
            Command::InsertFormula => tr("Insert formula"),
            Command::EquationLabel => tr("Equation label…"),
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
            Command::Corrections => tr("Correct the spelling of this word…"),
            Command::NextMistake => tr("Next spelling mistake"),
            Command::FollowLink => tr("Follow link"),
            Command::CopyBlockLink => tr("Copy link to this block"),
            Command::SearchLibrary => tr("Search the library"),
            Command::ToggleBacklinks => tr("Show or hide the documents that link here"),
            Command::GoBack => tr("Go back"),
            Command::GoForward => tr("Go forward"),
            Command::Palette => tr("Search commands and documents"),
            Command::NewDocument => tr("New document"),
            Command::FocusLibrary => tr("Go to the library"),
            Command::Settings => tr("Settings…"),
            Command::ChooseLibrary => tr("Open another library folder…"),
            Command::RenameDocument => tr("Rename the document…"),
            Command::TrashDocument => tr("Move the document to the trash"),
            Command::ToggleFavourite => tr("Add the document to favourites or remove it"),
            Command::ToggleOutline => tr("Show or hide the outline"),
            Command::ToggleProperties => tr("Show or hide the properties"),
            Command::History => tr("Version history"),
            Command::DeleteHistory => tr("Delete this document's history…"),
            Command::Export => tr("Export as Word document (.docx)…"),
            Command::ExportPdf => tr("Export as PDF…"),
            Command::ExportOdt => tr("Export as OpenDocument text (.odt)…"),
            Command::ExportEpub => tr("Export as e-book (.epub)…"),
            Command::ExportHtml => tr("Export as web page (.html)…"),
            Command::ExportLatex => tr("Export as LaTeX (.tex)…"),
            Command::Import => tr("Import a document (.docx, .odt, .html)…"),
        }
    }

    pub fn shortcut(self) -> Option<KeyboardShortcut> {
        let ctrl = Modifiers::COMMAND;
        let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let ctrl_alt = Modifiers::COMMAND | Modifiers::ALT;
        let k = KeyboardShortcut::new;
        Some(match self {
            Command::Undo => k(ctrl, Key::Z),
            Command::Redo => k(ctrl_shift, Key::Z),
            Command::SelectAll => k(ctrl, Key::A),
            Command::Bold => k(ctrl, Key::B),
            Command::Italic => k(ctrl, Key::I),
            Command::Underline => k(ctrl, Key::U),
            Command::Strike => k(ctrl_shift, Key::X),
            Command::Code => k(ctrl, Key::E),
            Command::Highlight => k(ctrl_shift, Key::H),
            Command::Link => k(ctrl, Key::K),
            Command::Paragraph => k(ctrl_alt, Key::Num0),
            Command::Heading(1) => k(ctrl_alt, Key::Num1),
            Command::Heading(2) => k(ctrl_alt, Key::Num2),
            Command::Heading(_) => k(ctrl_alt, Key::Num3),
            Command::BulletList => k(ctrl_shift, Key::Num8),
            Command::NumberedList => k(ctrl_shift, Key::Num7),
            Command::Checklist => k(ctrl_shift, Key::Num9),
            Command::Quote => k(ctrl_shift, Key::Period),
            Command::InlineMath => k(ctrl_shift, Key::M),
            Command::ToggleFold => k(ctrl_shift, Key::T),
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
            | Command::InsertImage
            | Command::ImageProperties
            | Command::InsertTable
            | Command::TableMenu => return None,
            Command::Table(action) => match action {
                TableAction::NextCell => k(Modifiers::NONE, Key::Tab),
                TableAction::PreviousCell => k(Modifiers::SHIFT, Key::Tab),
                TableAction::MoveColumnLeft => k(Modifiers::ALT | Modifiers::SHIFT, Key::ArrowLeft),
                TableAction::MoveColumnRight => {
                    k(Modifiers::ALT | Modifiers::SHIFT, Key::ArrowRight)
                }
                _ => return None,
            },
            Command::ToggleChecked => k(ctrl, Key::Enter),
            Command::Indent => k(Modifiers::NONE, Key::Tab),
            Command::Outdent => k(Modifiers::SHIFT, Key::Tab),
            Command::LineBreak => k(Modifiers::SHIFT, Key::Enter),
            Command::PastePlain => k(ctrl_shift, Key::V),
            Command::MoveUp => k(Modifiers::ALT, Key::ArrowUp),
            Command::MoveDown => k(Modifiers::ALT, Key::ArrowDown),
            Command::MoveSectionUp => k(Modifiers::ALT | Modifiers::SHIFT, Key::ArrowUp),
            Command::MoveSectionDown => k(Modifiers::ALT | Modifiers::SHIFT, Key::ArrowDown),
            Command::DuplicateBlocks => k(ctrl_shift, Key::D),
            Command::DeleteBlocks => k(ctrl_shift, Key::K),
            Command::Find => k(ctrl, Key::F),
            Command::Replace => k(ctrl, Key::H),
            Command::FindNext => k(Modifiers::NONE, Key::F3),
            Command::FindPrevious => k(Modifiers::SHIFT, Key::F3),
            Command::Corrections => k(ctrl, Key::Period),
            Command::NextMistake => k(Modifiers::NONE, Key::F7),
            Command::FollowLink => k(Modifiers::ALT, Key::Enter),
            Command::CopyBlockLink => return None,
            Command::SearchLibrary => k(ctrl_shift, Key::F),
            Command::ToggleBacklinks => k(ctrl_shift, Key::L),
            // On macOS, Option+arrow moves by words.
            Command::GoBack if cfg!(target_os = "macos") => k(ctrl, Key::OpenBracket),
            Command::GoForward if cfg!(target_os = "macos") => k(ctrl, Key::CloseBracket),
            Command::GoBack => k(Modifiers::ALT, Key::ArrowLeft),
            Command::GoForward => k(Modifiers::ALT, Key::ArrowRight),
            Command::Palette => k(ctrl, Key::P),
            Command::NewDocument => k(ctrl, Key::N),
            Command::FocusLibrary => k(ctrl_shift, Key::E),
            Command::Settings => k(ctrl, Key::Comma),
            Command::ChooseLibrary => k(ctrl, Key::O),
            Command::RenameDocument => k(Modifiers::NONE, Key::F2),
            Command::TrashDocument | Command::ToggleFavourite => return None,
            Command::ToggleOutline => k(ctrl_shift, Key::O),
            Command::ToggleProperties => k(ctrl_shift, Key::I),
            Command::History => k(ctrl_shift, Key::Y),
            Command::Import
            | Command::DeleteHistory
            | Command::ExportPdf
            | Command::ExportOdt
            | Command::ExportEpub
            | Command::ExportHtml
            | Command::Export
            | Command::ExportLatex => return None,
        })
    }

    /// The command for a key press, if any.
    pub fn for_key(key: Key, modifiers: Modifiers) -> Option<Command> {
        let hit =
            |s: &KeyboardShortcut| s.logical_key == key && modifiers.matches_exact(s.modifiers);
        ALL.into_iter()
            .find(|c| c.shortcut().is_some_and(|s| hit(&s)))
            .or_else(|| ALIASES.iter().find(|(_, s)| hit(s)).map(|(c, _)| *c))
    }

    /// The shortcut as shown to the user, e.g. "Ctrl+B".
    pub fn shortcut_text(self, ctx: &egui::Context) -> Option<String> {
        self.shortcut().map(|s| ctx.format_shortcut(&s))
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
                | Command::FocusLibrary
                | Command::ChooseLibrary
                | Command::RenameDocument
                | Command::TrashDocument
                | Command::ToggleFavourite
                | Command::Settings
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
                | Command::Import
        )
    }

    /// Runs the command on the editor. Returns false for the commands the view handles itself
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
            Command::Callout => ed.wrap_in_callout(new_callout(false), now),
            Command::Toggle => ed.wrap_in_callout(new_callout(true), now),
            Command::Unwrap => ed.unwrap_callout(now),
            Command::CodeBlock => ed.turn_into_code(now),
            Command::InlineMath => ed.toggle_inline_math(now),
            Command::InsertFormula => ed.insert_block(feuillet_core::math::formula(), now),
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
            _ => return false,
        }
        true
    }
}
