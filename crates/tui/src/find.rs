//! Find and replace in the document (`Ctrl+F`, `Alt+R`): a bar under the page.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use feuillet_core::Pos;
use feuillet_core::find::{FindOptions, find_all};
use feuillet_core::i18n::tr;
use feuillet_core::keymap::Command;

use crate::app::App;
use crate::field::Field;

#[derive(Debug, Default)]
pub struct FindBar {
    pub query: Field,
    pub replacement: Field,
    pub opts: FindOptions,
    pub show_replace: bool,
    /// The keyboard is in the replacement.
    pub in_replacement: bool,
    /// The keyboard is in the bar, not in the page.
    pub focused: bool,
    /// What the matches were looked for with.
    key: Option<(u64, String, FindOptions)>,
}

/// The options of a search, as said beside it. `Alt+C` and `Alt+W` change them.
pub fn options_text(o: FindOptions) -> String {
    let flag = |on: bool, name: &str| format!("[{}] {name}", if on { 'x' } else { ' ' });
    format!(
        "Alt+C {}  Alt+W {}",
        flag(o.exact, tr("exact")),
        flag(o.whole_word, tr("whole word"))
    )
}

impl App {
    pub(crate) fn run_find(&mut self, cmd: Command) {
        match cmd {
            Command::FindNext | Command::FindPrevious if self.find.is_some() => {
                self.go_to_match(cmd == Command::FindNext);
            }
            _ => self.open_find(cmd == Command::Replace),
        }
    }

    fn open_find(&mut self, replace: bool) {
        let sel = self.page.editor.selection();
        let one_block = !sel.is_caret() && sel.anchor.block == sel.head.block;
        let selected = one_block
            .then(|| self.page.editor.selected_text())
            .filter(|t| t.chars().count() <= 200 && !t.contains(['\n', '\t']));
        let bar = self.find.get_or_insert_default();
        if let Some(t) = selected {
            bar.query = Field::new(t);
        }
        bar.show_replace |= replace;
        bar.in_replacement = replace && !bar.query.text.is_empty();
        bar.focused = true;
        bar.key = None;
        self.update_matches();
    }

    pub(crate) fn close_find(&mut self) {
        self.find = None;
        self.page.matches.clear();
        self.page.current_match = None;
    }

    /// Looks again when the document or the search changed.
    pub(crate) fn update_matches(&mut self) {
        let Some(bar) = &mut self.find else { return };
        let doc = self.page.editor.doc();
        let key = (doc.revision(), bar.query.text.clone(), bar.opts);
        if bar.key.as_ref() != Some(&key) {
            self.page.matches = find_all(doc, &bar.query.text, bar.opts);
            bar.key = Some(key);
        }
        let sel = self.page.editor.selection();
        self.page.current_match = self.page.matches.iter().position(|m| {
            sel.anchor == Pos::new(m.block, m.start) && sel.head == Pos::new(m.block, m.end)
        });
    }

    fn go_to_match(&mut self, forward: bool) {
        self.update_matches();
        let doc = self.page.editor.doc();
        let (start, end) = self.page.editor.selection().ordered(doc);
        let order = |p: Pos| (doc.index_of(p.block).unwrap_or(0), p.offset);
        let matches = &self.page.matches;
        let found = if forward {
            let next = |m: &&_| {
                let m: &feuillet_core::find::Match = m;
                order(Pos::new(m.block, m.start)) >= order(end)
            };
            matches.iter().find(next).or(matches.first())
        } else {
            let previous = |m: &&_| {
                let m: &feuillet_core::find::Match = m;
                order(Pos::new(m.block, m.end)) <= order(start)
            };
            matches.iter().rfind(previous).or(matches.last())
        };
        if let Some(m) = found.copied() {
            self.page.select_match(m);
        }
        self.update_matches();
    }

    /// The first match from the caret on, while the search is typed.
    fn go_from_caret(&mut self) {
        let doc = self.page.editor.doc();
        let (start, _) = self.page.editor.selection().ordered(doc);
        self.page
            .editor
            .set_selection(feuillet_core::Selection::caret(start));
        self.go_to_match(true);
    }

    fn replace_one(&mut self, now: f64) {
        self.update_matches();
        let current = self
            .page
            .current_match
            .and_then(|i| self.page.matches.get(i));
        if let (Some(m), Some(bar)) = (current.copied(), &self.find) {
            let with = bar.replacement.text.clone();
            self.page.editor.replace(&[m], &with, now);
        }
        self.go_to_match(true);
    }

    fn replace_all(&mut self, now: f64) {
        self.update_matches();
        let Some(bar) = &self.find else { return };
        let with = bar.replacement.text.clone();
        let n = self.page.matches.len();
        self.page.editor.replace(&self.page.matches, &with, now);
        self.page.after_edit();
        self.update_matches();
        self.say(format!("{} {n}", tr("Replaced:")));
    }

    /// Keys while the bar has the keyboard. Returns whether the key was used.
    pub(crate) fn find_key(&mut self, k: &KeyEvent, now: f64) -> bool {
        let Some(bar) = self.find.as_mut().filter(|b| b.focused) else {
            return false;
        };
        let alt = k.modifiers.contains(KeyModifiers::ALT);
        let shift = k.modifiers.contains(KeyModifiers::SHIFT);
        match k.code {
            KeyCode::Esc => self.close_find(),
            KeyCode::Tab | KeyCode::BackTab if bar.show_replace => {
                bar.in_replacement = !bar.in_replacement;
            }
            KeyCode::Tab | KeyCode::BackTab => {}
            KeyCode::Char('a') if alt && bar.show_replace => self.replace_all(now),
            KeyCode::Char('c') if alt => {
                bar.opts.exact = !bar.opts.exact;
                self.go_from_caret();
            }
            KeyCode::Char('w') if alt => {
                bar.opts.whole_word = !bar.opts.whole_word;
                self.go_from_caret();
            }
            KeyCode::Enter if bar.in_replacement && !alt => self.replace_one(now),
            KeyCode::Enter if !alt => self.go_to_match(!shift),
            KeyCode::Down if !alt => self.go_to_match(true),
            KeyCode::Up if !alt => self.go_to_match(false),
            _ if bar.in_replacement => return bar.replacement.key(k),
            _ => {
                let before = bar.query.text.clone();
                if !bar.query.key(k) {
                    return false;
                }
                if bar.query.text != before {
                    self.go_from_caret();
                }
            }
        }
        true
    }

    pub(crate) fn find_paste(&mut self, s: &str) -> bool {
        let Some(bar) = self.find.as_mut().filter(|b| b.focused) else {
            return false;
        };
        if bar.in_replacement {
            bar.replacement.insert(s);
        } else {
            bar.query.insert(s);
            self.go_from_caret();
        }
        true
    }
}
