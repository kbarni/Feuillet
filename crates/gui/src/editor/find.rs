//! Find and replace in the open document (`Ctrl+F`, `Ctrl+H`). The bar sits above the page; matches are
//! highlighted, and the current one is also the editor's selection, so the caret lands there when the bar
//! closes. Enter finds the next match, `Shift+Enter` the previous one, Escape closes; in the replacement
//! field, Enter replaces the current match and moves on.

use std::collections::HashMap;

use egui::{EventFilter, Key, RichText, Ui};
use feuillet_core::find::{FindOptions, Match, find_all};
use feuillet_core::{BlockId, Pos, Selection};

use super::EditorView;
use crate::commands::{Command, EguiCommand as _};
use crate::i18n::tr;

#[derive(Debug, Default)]
pub(super) struct FindBar {
    query: String,
    replacement: String,
    opts: FindOptions,
    show_replace: bool,
    /// Index of the current match in `matches`.
    current: Option<usize>,
    focus_query: bool,
    focus_replace: bool,
    /// What `matches` was computed for: document revision, query, options.
    key: Option<(u64, String, FindOptions)>,
    matches: Vec<Match>,
    /// Matches per block, for painting: (start, end, index in `matches`).
    by_block: HashMap<BlockId, Vec<(usize, usize, usize)>>,
}

impl FindBar {
    /// The matches in a block, for painting: (start, end, is the current one).
    pub(super) fn in_block(
        &self,
        block: BlockId,
    ) -> impl Iterator<Item = (usize, usize, bool)> + '_ {
        self.by_block
            .get(&block)
            .into_iter()
            .flatten()
            .map(|&(a, b, i)| (a, b, Some(i) == self.current))
    }
}

impl EditorView {
    /// Opens the find bar (with the replacement field for `replace`), starting from the selected text when
    /// it is within one block.
    pub(super) fn open_find(&mut self, replace: bool) {
        let sel = self.editor.selection();
        let selected = (!sel.is_caret() && sel.anchor.block == sel.head.block)
            .then(|| self.editor.selected_text())
            .filter(|t| !t.is_empty() && t.chars().count() <= 200 && !t.contains('\n'));
        let bar = self.find.get_or_insert_with(FindBar::default);
        if let Some(t) = selected {
            bar.query = t;
        }
        bar.show_replace |= replace;
        // Ctrl+H goes to the replacement once there is something to find.
        bar.focus_replace = replace && !bar.query.is_empty();
        bar.focus_query = !bar.focus_replace;
        bar.key = None;
    }

    pub(super) fn close_find(&mut self) {
        self.find = None;
        self.refocus = true;
    }

    /// Recomputes the matches when the document, query or options changed. Returns whether they did.
    fn refresh_matches(&mut self) -> bool {
        let rev = self.editor.doc().revision();
        let Some(bar) = &mut self.find else {
            return false;
        };
        let key = (rev, bar.query.clone(), bar.opts);
        if bar.key.as_ref() == Some(&key) {
            return false;
        }
        bar.matches = find_all(self.editor.doc(), &bar.query, bar.opts);
        bar.by_block.clear();
        for (i, m) in bar.matches.iter().enumerate() {
            bar.by_block
                .entry(m.block)
                .or_default()
                .push((m.start, m.end, i));
        }
        bar.key = Some(key);
        // The current match is the one the selection is on, if any.
        let sel = self.editor.selection();
        bar.current = bar.matches.iter().position(|m| {
            sel.anchor == Pos::new(m.block, m.start) && sel.head == Pos::new(m.block, m.end)
        });
        true
    }

    /// Selects the next (or previous) match after (or before) the selection, wrapping around.
    pub(super) fn goto_match(&mut self, forward: bool) {
        self.refresh_matches();
        let doc = self.editor.doc();
        let (start, end) = self.editor.selection().ordered(doc);
        let Some(bar) = &mut self.find else { return };
        if bar.matches.is_empty() {
            bar.current = None;
            return;
        }
        let key = |p: Pos| (doc.index_of(p.block).unwrap_or(0), p.offset);
        let n = bar.matches.len();
        let i = if forward {
            let after = key(end);
            bar.matches
                .iter()
                .position(|m| key(Pos::new(m.block, m.start)) >= after)
                .unwrap_or(0)
        } else {
            let before = key(start);
            bar.matches
                .iter()
                .rposition(|m| key(Pos::new(m.block, m.end)) <= before)
                .unwrap_or(n - 1)
        };
        self.select_match(i);
    }

    fn select_match(&mut self, i: usize) {
        let Some(bar) = &mut self.find else { return };
        let Some(m) = bar.matches.get(i).copied() else {
            return;
        };
        bar.current = Some(i);
        self.editor.set_selection(Selection {
            anchor: Pos::new(m.block, m.start),
            head: Pos::new(m.block, m.end),
        });
        self.h_pos = None;
        self.end_of_row = None;
        self.scroll_to_caret = true;
    }

    /// The first match at or after the selection's start, for find-as-you-type.
    fn select_from_caret(&mut self) {
        let doc = self.editor.doc();
        let (start, _) = self.editor.selection().ordered(doc);
        let Some(bar) = &self.find else { return };
        let key = |p: Pos| (doc.index_of(p.block).unwrap_or(0), p.offset);
        let i = bar
            .matches
            .iter()
            .position(|m| key(Pos::new(m.block, m.start)) >= key(start))
            .unwrap_or(0);
        if bar.matches.is_empty() {
            if let Some(bar) = &mut self.find {
                bar.current = None;
            }
        } else {
            self.select_match(i);
        }
    }

    fn replace_current(&mut self, now: f64) {
        self.refresh_matches();
        let Some(bar) = &self.find else { return };
        match bar.current.and_then(|i| bar.matches.get(i)).copied() {
            Some(m) => {
                let with = bar.replacement.clone();
                self.editor.replace(&[m], &with, now);
                self.goto_match(true);
            }
            None => self.goto_match(true),
        }
    }

    fn replace_all(&mut self, now: f64) {
        self.refresh_matches();
        let Some(bar) = &self.find else { return };
        let (matches, with) = (bar.matches.clone(), bar.replacement.clone());
        self.editor.replace(&matches, &with, now);
        self.scroll_to_caret = true;
    }

    /// The find commands work wherever focus is (editor or bar), so they are taken here, before the editor
    /// sees the keys.
    pub(super) fn find_shortcuts(&mut self, ui: &Ui) {
        for cmd in crate::commands::ALL.into_iter().filter(|c| c.is_find()) {
            if let Some(sc) = cmd.keys()
                && ui.input_mut(|i| i.consume_shortcut(&sc))
            {
                self.run_find_command(cmd);
            }
        }
    }

    pub(super) fn run_find_command(&mut self, cmd: Command) {
        match cmd {
            Command::Find => self.open_find(false),
            Command::Replace => self.open_find(true),
            Command::FindNext | Command::FindPrevious => {
                if self.find.is_none() {
                    self.open_find(false);
                }
                self.goto_match(cmd == Command::FindNext);
            }
            _ => {}
        }
    }

    /// The find bar, above the page.
    pub(super) fn find_bar(&mut self, ui: &mut Ui, now: f64) {
        // A changed query or option selects the first match from the caret (find as you type); an edit
        // to the document only recomputes the matches.
        let before = self
            .find
            .as_ref()
            .and_then(|b| b.key.as_ref())
            .map(|k| (k.1.clone(), k.2));
        if self.refresh_matches() {
            let now_key = self.find.as_ref().map(|b| (b.query.clone(), b.opts));
            if before != now_key {
                self.select_from_caret();
            }
        }
        let Some(bar) = &mut self.find else { return };
        let filter = EventFilter {
            tab: false,
            horizontal_arrows: true,
            vertical_arrows: false,
            escape: true,
        };
        // Enter: `Some(shift held)`, read from the key event itself.
        let enter = ui.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key {
                    key: Key::Enter,
                    pressed: true,
                    modifiers,
                    ..
                } => Some(modifiers.shift),
                _ => None,
            })
        });
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        let mut action: Option<&str> = None;
        // The panel colour, as the sidebars: the fields stand out from it, not from the page.
        egui::Frame::NONE
            .fill(ui.visuals().panel_fill)
            .inner_margin(egui::Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                // Rows in Tab order: the query, the replacement and its buttons, then navigation and
                // options.
                ui.horizontal(|ui| {
                    let label = ui.label(tr("Find"));
                    let q = ui
                        .add(
                            egui::TextEdit::singleline(&mut bar.query)
                                .desired_width(260.0)
                                .return_key(None)
                                .event_filter(filter),
                        )
                        .labelled_by(label.id);
                    if std::mem::take(&mut bar.focus_query) {
                        q.request_focus();
                    }
                    if q.has_focus() && enter.is_some() {
                        action = Some(if enter == Some(true) { "prev" } else { "next" });
                    }
                    if q.has_focus() && escape {
                        action = Some("close");
                    }
                    let count = match (bar.query.is_empty(), bar.matches.len(), bar.current) {
                        (true, _, _) => String::new(),
                        (false, 0, _) => tr("No match").to_owned(),
                        (false, n, Some(i)) => format!("{} / {n}", i + 1),
                        (false, n, None) => format!("{n} {}", tr("matches")),
                    };
                    ui.label(RichText::new(count).weak());
                });
                if bar.show_replace {
                    ui.horizontal(|ui| {
                        let label = ui.label(tr("Replace with"));
                        let r = ui
                            .add(
                                egui::TextEdit::singleline(&mut bar.replacement)
                                    .desired_width(260.0)
                                    .return_key(None)
                                    .event_filter(filter),
                            )
                            .labelled_by(label.id);
                        if std::mem::take(&mut bar.focus_replace) {
                            r.request_focus();
                        }
                        if r.has_focus() && enter.is_some() {
                            action = Some("replace");
                        }
                        if r.has_focus() && escape {
                            action = Some("close");
                        }
                        if ui.button(tr("Replace")).clicked() {
                            action = Some("replace");
                        }
                        if ui.button(tr("Replace all")).clicked() {
                            action = Some("all");
                        }
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    for (cmd, text, act) in [
                        (Command::FindPrevious, tr("Previous"), "prev"),
                        (Command::FindNext, tr("Next"), "next"),
                    ] {
                        let tip = format!(
                            "{} ({})",
                            cmd.name(),
                            cmd.shortcut_text(ui.ctx()).unwrap_or_default()
                        );
                        if ui.button(text).on_hover_text(tip).clicked() {
                            action = Some(act);
                        }
                    }
                    let mut exact = bar.opts.exact;
                    crate::theme::outline_choices(ui);
                    ui.checkbox(&mut exact, tr("Match case and accents"));
                    let mut word = bar.opts.whole_word;
                    ui.checkbox(&mut word, tr("Whole words"));
                    bar.opts = FindOptions {
                        exact,
                        whole_word: word,
                    };
                    if !bar.show_replace && ui.button(tr("Replace…")).clicked() {
                        bar.show_replace = true;
                        bar.focus_replace = true;
                    }
                    if ui
                        .button(tr("Close"))
                        .on_hover_text(tr("Close (Esc)"))
                        .clicked()
                    {
                        action = Some("close");
                    }
                });
            });
        if action.is_some() {
            // The keys the bar used must not reach the editor, which may take focus back this frame.
            ui.input_mut(|i| {
                i.events.retain(|e| {
                    !matches!(
                        e,
                        egui::Event::Key {
                            key: Key::Enter | Key::Escape,
                            pressed: true,
                            ..
                        }
                    )
                });
            });
        }
        match action {
            Some("next") => self.goto_match(true),
            Some("prev") => self.goto_match(false),
            Some("replace") => self.replace_current(now),
            Some("all") => self.replace_all(now),
            Some("close") => self.close_find(),
            _ => {}
        }
    }
}
