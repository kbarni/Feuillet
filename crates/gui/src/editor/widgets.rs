//! What the callouts, code blocks and footnotes add to the page: controls drawn over it, small popovers, and
//! the commands and keys that go with them. Each kind has its own file; this one holds what they share.

use egui::{Context, Id, Key, Modifiers, Pos2, Rect, Ui};
use feuillet_core::containers::callout;
use feuillet_core::i18n::tr;
use feuillet_core::{BlockId, BlockKind};

use super::EditorView;
use super::footnote::NoteEdit;
use super::picker::Picker;
use crate::commands::Command;
use crate::theme::Tokens;

/// What an open picker changes.
#[derive(Debug)]
pub(super) enum Choice {
    CalloutKind(BlockId),
    Language(BlockId),
}

#[derive(Debug, Default)]
pub(super) struct Widgets {
    /// Where controls were drawn in the last frame: presses there are theirs, not the text's.
    pub controls: Vec<Rect>,
    pub picker: Option<(Choice, Picker)>,
    pub note: Option<NoteEdit>,
}

impl Widgets {
    pub fn at(&self, p: Pos2) -> bool {
        self.controls.iter().any(|r| r.contains(p))
    }

    /// Whether a popover that takes the keyboard is open.
    pub fn is_open(&self) -> bool {
        self.picker.is_some() || self.note.is_some()
    }

    /// Closes the open popover. Returns whether there was one.
    pub fn close(&mut self) -> bool {
        let open = self.is_open();
        self.picker = None;
        self.note = None;
        open
    }
}

impl EditorView {
    /// The controls of the blocks on screen, and the open popovers. After the page's own response, so they
    /// get the pointer over it.
    pub(super) fn block_widgets(&mut self, ui: &mut Ui, id: Id, tokens: &Tokens) {
        self.widgets.controls.clear();
        self.callout_widgets(ui, id, tokens);
        self.code_widgets(ui, id, tokens);
        self.footnote_widgets(ui, id, tokens);
        self.footnote_popover(ui, id, tokens);
        self.show_picker(ui, id, tokens);
    }

    /// Indices of the blocks in the visible part of the page.
    pub(super) fn on_screen(&self, ui: &Ui) -> Vec<usize> {
        let clip = ui.clip_rect();
        let (top, bottom) = (clip.top() - self.origin.y, clip.bottom() - self.origin.y);
        let blocks = self.layout.blocks();
        let first = blocks.partition_point(|b| b.top + b.height < top);
        (first..blocks.len())
            .take_while(|&i| blocks[i].top <= bottom)
            .filter(|&i| !blocks[i].hidden)
            .collect()
    }

    fn show_picker(&mut self, ui: &Ui, id: Id, tokens: &Tokens) {
        let Some((choice, picker)) = self.widgets.picker.take() else {
            return;
        };
        self.widgets.picker = match choice {
            Choice::CalloutKind(b) => self.show_kind_picker(ui, id, b, picker, tokens),
            Choice::Language(b) => self.show_language_picker(ui, id, b, picker),
        };
    }

    /// Runs the commands that need the view: folding, pickers, popovers, the clipboard. Returns whether
    /// `cmd` is one of them.
    pub(super) fn run_block_command(&mut self, ctx: &Context, cmd: Command, now: f64) -> bool {
        match cmd {
            Command::ToggleFold => self.toggle_fold(),
            Command::CalloutKind => self.open_kind_picker(ctx),
            Command::ToggleCollapsible => self.toggle_collapsible(now),
            Command::CodeLanguage => self.open_language_picker(ctx),
            Command::CopyCode => self.copy_code(ctx),
            Command::Footnote => self.insert_footnote(now),
            Command::Comment => {
                if self.editor.insert_comment(now) {
                    self.after_edit();
                } else {
                    self.notice = Some(tr("A note can't go here.").to_owned());
                }
            }
            Command::EditFootnote => self.edit_footnote_at_caret(),
            Command::FollowFootnote => self.follow_footnote(),
            Command::DeleteUnusedFootnotes => self.delete_unused_footnotes(now),
            _ => return false,
        }
        true
    }

    /// Keys these blocks use before the text does. Returns true when the key was used.
    pub(super) fn block_key(&mut self, key: Key, m: Modifiers, now: f64) -> bool {
        if !m.is_none() || !self.editor.selection().is_caret() {
            return false;
        }
        match key {
            // With the caret inside a reference, not right after it: there, Enter splits the paragraph.
            Key::Enter => self.edit_footnote_inside(),
            Key::ArrowDown => {
                let doc = self.editor.doc();
                let head = self.editor.selection().head;
                let last = doc.last();
                let end = last.id == head.block && head.offset == last.char_len();
                if !(end && last.kind.is_source()) {
                    return false;
                }
                self.editor.leave_source(now);
                self.after_edit();
                true
            }
            _ => false,
        }
    }
}

/// The kind of block a command puts around or in place of the selection.
pub(super) fn is_toggle(kind: &BlockKind) -> bool {
    matches!(
        kind,
        BlockKind::Callout {
            folded: Some(_),
            ..
        }
    )
}

/// The callout the commands make.
pub fn new_callout(toggle: bool) -> BlockKind {
    callout("note", toggle)
}
