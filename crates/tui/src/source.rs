//! The document as the Markdown of its file (`Alt+S`), in place of the page: to read, select and copy. The
//! syntax is dimmed. It can't be typed in: edits go through the page (CLAUDE.md, rule 12).

use crossterm::event::{KeyCode, KeyEvent};
use feuillet_core::i18n::tr;
use feuillet_core::keymap::Command;
use feuillet_core::{BlockKind, Document, Editor, NewBlock, Pos, Selection};
use feuillet_md::source;

use crate::app::App;
use crate::keys::Act;
use crate::page::Page;

/// The open view. It is a page of its own, whose only block is the text of the file.
#[derive(Debug)]
pub struct Source {
    pub page: Page,
    /// The document's revision and the saved one it was written at.
    at: (u64, Option<u64>),
    /// The chars that are syntax, in order.
    marks: Vec<(usize, usize)>,
}

impl Source {
    pub fn is_syntax(&self, offset: usize) -> bool {
        let next = self.marks.partition_point(|(_, end)| *end <= offset);
        self.marks
            .get(next)
            .is_some_and(|(start, _)| *start <= offset)
    }
}

/// [`source::markers`], in chars.
fn marks(text: &str) -> Vec<(usize, usize)> {
    let (mut byte, mut char) = (0, 0);
    let mut to = |b: usize| {
        char += text[byte..b].chars().count();
        byte = b;
        char
    };
    source::markers(text)
        .into_iter()
        .map(|r| (to(r.start), to(r.end)))
        .collect()
}

impl App {
    /// Shows the source, or the page again.
    pub(crate) fn toggle_source(&mut self) {
        self.side.focused = false;
        if self.source.take().is_none() {
            self.close_find();
            self.page.popup = None;
            self.source = Some(self.write_source());
        }
    }

    fn source_revision(&self) -> (u64, Option<u64>) {
        let saved = self.session.as_ref().map(|s| s.saved_rev());
        (self.page.editor.doc().revision(), saved)
    }

    /// The text of the file, as it is there, or as it will be once the last edits are saved. The caret is
    /// where the page's block starts.
    fn write_source(&self) -> Source {
        let doc = self.page.editor.doc();
        let saved = self.session.as_ref().and_then(|s| s.saved_text(&self.page));
        let text = saved.map_or_else(|| feuillet_md::write(doc), |t| t.replace("\r\n", "\n"));
        let block = doc.index_of(self.page.editor.selection().head.block);
        let at = source::block_start(doc, block.unwrap_or(0), &text);
        let caret = text[..at].chars().count();
        let marks = marks(&text);
        let block = NewBlock::new(BlockKind::Raw, text);
        let mut page = Page::new(Editor::new(Document::from_blocks([block])));
        page.read_only = true;
        page.go_to(Pos::new(page.editor.doc().first().id, caret));
        page.centre_caret();
        Source {
            page,
            at: self.source_revision(),
            marks,
        }
    }

    /// Writes the source again after a change (one read from the disk, a property): the reader stays where
    /// they were.
    pub(crate) fn update_source(&mut self) {
        let Some(old) = &self.source else { return };
        if old.at == self.source_revision() {
            return;
        }
        let (sel, scroll) = (old.page.editor.selection(), old.page.scroll);
        let seen = old.page.on_screen(sel.head).is_some();
        let mut new = self.write_source();
        let block = new.page.editor.doc().first();
        let at = |p: Pos| Pos::new(block.id, p.offset.min(block.char_len()));
        let sel = Selection {
            anchor: at(sel.anchor),
            head: at(sel.head),
        };
        new.page.editor.set_selection(sel);
        new.page.stay_at(scroll, seen);
        self.source = Some(new);
    }

    /// The page the mouse and the arrows act on.
    pub(crate) fn shown_page(&mut self) -> &mut Page {
        match &mut self.source {
            Some(s) => &mut s.page,
            None => &mut self.page,
        }
    }

    pub(crate) fn say_read_only(&mut self) {
        self.say(tr(
            "The source is only to read and copy. Escape goes back to the page.",
        ));
    }

    /// Keys while the source has the keyboard.
    pub(crate) fn source_key(&mut self, k: &KeyEvent, act: Option<Act>, now: f64) {
        match (act, k.code) {
            (Some(a @ (Act::Copy | Act::Save)), _) => self.run(a, now),
            (Some(a @ Act::Core(c)), _) if c.is_app() || c.is_find() || c == Command::SelectAll => {
                self.run(a, now);
            }
            (Some(_), _) => self.say_read_only(),
            (None, KeyCode::Esc) => self.source = None,
            (
                None,
                KeyCode::Up
                | KeyCode::Down
                | KeyCode::Left
                | KeyCode::Right
                | KeyCode::PageUp
                | KeyCode::PageDown
                | KeyCode::Home
                | KeyCode::End,
            ) => {
                self.shown_page().key(k, now);
            }
            (None, _) => self.say_read_only(),
        }
    }

    /// Before a command runs. Returns whether it was one on the source itself; the commands on the document
    /// show the page, as they change it.
    pub(crate) fn run_on_source(&mut self, act: Act) -> bool {
        let Some(s) = &mut self.source else {
            return false;
        };
        match act {
            Act::Copy => {
                let text = s.page.editor.selected_text();
                if !text.is_empty() {
                    self.clipboard.copy(text);
                }
                return true;
            }
            Act::Core(Command::SelectAll) => {
                s.page.editor.select_all();
                return true;
            }
            Act::Save | Act::Quit => {}
            Act::Core(c) if c.is_app() => {}
            _ => self.source = None,
        }
        false
    }
}
