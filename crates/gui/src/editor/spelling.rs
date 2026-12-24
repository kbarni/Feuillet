//! Mistakes in the page: a wavy line under misspelled words and dots under those of grammar, corrections on
//! `Ctrl+.` or a right click, and `F7` to go to the next one. Only what is on screen is checked, by
//! [`feuillet_proof::Proof`] on threads of its own; the app lends it to the view for each frame.

use std::collections::HashMap;

use egui::{
    Area, EventFilter, Frame, Id, Key, Modifiers, Order, Pos2, Rect, Stroke, Ui, pos2, vec2,
};
use feuillet_core::find::Match;
use feuillet_core::{BlockId, Pos, Selection};
use feuillet_proof::{Found, Proof, Remark, Suggestions};

use super::{EditorView, parts};
use crate::commands::Command;
use crate::i18n::tr;
use crate::spelling::trouble;
use crate::theme::Tokens;

/// Blocks looked up ahead when going to the next mistake.
const AHEAD: usize = 100;

type Generation = (Option<u64>, Option<u64>);

#[derive(Debug, Default)]
pub(crate) struct Spelling {
    pub proof: Proof,
    /// The mistakes of the blocks shown, for a block revision and a generation of the checkers.
    found: HashMap<BlockId, (u64, Generation, Found)>,
    menu: Option<Menu>,
    seek: Option<Seek>,
    /// A spelling command to run when the checker is there.
    asked: Option<Command>,
    /// A word the user wants in the dictionary, for the app to keep.
    pub added: Option<String>,
}

/// The open list of corrections.
#[derive(Debug)]
struct Menu {
    at: Match,
    /// The text there.
    word: String,
    /// What is wrong, when it isn't the spelling.
    remark: Option<Remark>,
    /// The document it was opened for, and the pass.
    revision: u64,
    opened: u64,
    /// The suggestions are there (the first one has been given the focus).
    ready: bool,
    /// The row to give the keyboard focus to.
    focus: Option<usize>,
}

/// A search for the next mistake, which can wait for words to be looked up.
#[derive(Clone, Copy, Debug)]
struct Seek {
    /// What it started from: it stops if the user does something else.
    from: (u64, Selection),
    block: usize,
    offset: usize,
    /// Blocks gone through.
    done: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    /// Says something; choosing it does nothing.
    Note(String),
    Fix(String),
    /// The correction is to take the text out.
    TakeOut,
    Add,
    Ignore,
}

impl Spelling {
    /// The corrections are shown.
    pub fn is_open(&self) -> bool {
        self.menu.is_some()
    }
}

impl EditorView {
    /// Lends the checkers to the view, or takes them back.
    pub(crate) fn swap_proof(&mut self, proof: &mut Proof) {
        std::mem::swap(&mut self.spelling.proof, proof);
    }

    /// The misspelled words known in a block shown, as char ranges.
    pub fn misspelled(&self, block: BlockId) -> &[(usize, usize)] {
        self.spelling
            .found
            .get(&block)
            .map_or(&[], |(_, _, m)| m.words.as_slice())
    }

    /// The other mistakes known in a block shown.
    pub fn remarks(&self, block: BlockId) -> &[Remark] {
        self.spelling
            .found
            .get(&block)
            .map_or(&[], |(_, _, m)| m.remarks.as_slice())
    }

    /// The mistakes known in a block shown, as char ranges, and what is wrong when it isn't the spelling.
    fn mistakes(&self, block: BlockId) -> impl Iterator<Item = ((usize, usize), Option<&Remark>)> {
        let words = self.misspelled(block).iter().map(|w| (*w, None));
        let remarks = self.remarks(block).iter();
        words.chain(remarks.map(|r| ((r.start, r.end), Some(r))))
    }

    pub(super) fn ask_spelling(&mut self, cmd: Command) {
        self.spelling.asked = Some(cmd);
    }

    /// Looks up the block at `i`, unless it was since it last changed.
    fn check_block(&mut self, i: usize) -> Found {
        let Some(b) = self.editor.doc().blocks().get(i) else {
            return Found::default();
        };
        let proof = &mut self.spelling.proof;
        let now = (b.rev, proof.generation());
        match self.spelling.found.get(&b.id) {
            Some((rev, generation, m)) if (*rev, *generation) == now => m.clone(),
            _ => {
                let m = proof.check(b);
                self.spelling.found.insert(b.id, (now.0, now.1, m.clone()));
                m
            }
        }
    }

    /// Checks the blocks shown (`top` to `bottom`, in document coordinates), and runs what was asked.
    pub(super) fn update_spelling(&mut self, ui: &Ui, top: f32, bottom: f32) {
        let asked = self.spelling.asked.take();
        if !self.spelling.proof.is_on() {
            self.spelling.found.clear();
            self.spelling.menu = None;
            self.spelling.seek = None;
            if asked.is_some() {
                self.notice = Some(tr("Spelling isn't checked.").to_owned());
            }
            return;
        }
        // Blocks deleted since.
        if self.spelling.found.len() > 2 * self.editor.doc().len() + AHEAD {
            self.spelling.found.clear();
        }
        let blocks = self.layout.blocks();
        let first = blocks.partition_point(|b| b.top + b.height < top);
        let shown: Vec<usize> = (first..blocks.len())
            .take_while(|&i| blocks[i].top <= bottom)
            .filter(|&i| !blocks[i].hidden)
            .collect();
        for i in shown {
            self.check_block(i);
        }
        if let Some(cmd) = asked {
            // Without a dictionary there is still the grammar.
            let checker = self.spelling.proof.checker.as_ref();
            let trouble = checker
                .filter(|_| !self.spelling.proof.has_grammar())
                .and_then(trouble);
            if trouble.is_some() {
                self.notice = trouble;
            } else if cmd == Command::NextMistake {
                self.start_seek();
            } else {
                self.open_spelling_menu(ui, self.editor.selection().head);
            }
        }
        self.continue_seek();
    }

    // ---- the next mistake -----------------------------------------------------------------------------

    fn start_seek(&mut self) {
        let doc = self.editor.doc();
        let sel = self.editor.selection();
        let (_, end) = sel.ordered(doc);
        self.spelling.menu = None;
        self.spelling.seek = doc.index_of(end.block).map(|block| Seek {
            from: (doc.revision(), sel),
            block,
            offset: end.offset,
            done: 0,
        });
    }

    fn continue_seek(&mut self) {
        let Some(mut seek) = self.spelling.seek.take() else {
            return;
        };
        if seek.from != (self.editor.doc().revision(), self.editor.selection()) {
            return;
        }
        let n = self.editor.doc().len();
        // The first block comes again at the end, for what is before the caret.
        while seek.done <= n {
            let i = (seek.block + seek.done) % n;
            let m = self.check_block(i);
            if !m.complete {
                for ahead in 1..AHEAD.min(n) {
                    self.check_block((i + ahead) % n);
                }
                // The checker asks for a repaint when it has answers.
                self.spelling.seek = Some(seek);
                return;
            }
            let from = if seek.done == 0 { seek.offset } else { 0 };
            if let Some((a, b)) = m.next(from) {
                let id = self.editor.doc().blocks()[i].id;
                self.editor.set_selection(Selection {
                    anchor: Pos::new(id, a),
                    head: Pos::new(id, b),
                });
                self.after_edit();
                self.refocus = true;
                let remark = m.remarks.into_iter().find(|r| r.start == a);
                self.notice = remark.map(|r| r.message).or(self.notice.take());
                return;
            }
            seek.done += 1;
        }
        let nothing = if self.spelling.proof.has_grammar() {
            tr("No mistakes found.")
        } else {
            tr("No spelling mistakes found.")
        };
        self.notice = Some(nothing.to_owned());
    }

    // ---- corrections ----------------------------------------------------------------------------------

    fn open_spelling_menu(&mut self, ui: &Ui, at: Pos) {
        let hit = self
            .mistakes(at.block)
            .find(|((a, b), _)| (*a..=*b).contains(&at.offset))
            .map(|(range, remark)| (range, remark.cloned()));
        let (Some(((start, end), remark)), Some(b)) = (hit, self.editor.doc().get(at.block)) else {
            let nothing = if self.spelling.proof.has_grammar() {
                tr("There is no mistake at the caret.")
            } else {
                tr("There is no spelling mistake at the caret.")
            };
            self.notice = Some(nothing.to_owned());
            return;
        };
        self.spelling.menu = Some(Menu {
            at: Match {
                block: b.id,
                start,
                end,
            },
            word: b.text.chars().skip(start).take(end - start).collect(),
            remark,
            revision: self.editor.doc().revision(),
            opened: ui.ctx().cumulative_pass_nr(),
            ready: false,
            focus: Some(0),
        });
    }

    /// A right click on a mistake opens its corrections.
    pub(super) fn spelling_click(&mut self, ui: &Ui, response: &egui::Response) {
        if !response.secondary_clicked() {
            return;
        }
        let Some(pos) = response.interact_pointer_pos() else {
            return;
        };
        let local = pos - self.origin.to_vec2();
        let hit = self.hit(local);
        let Some((_, placed)) = self.placed(hit) else {
            return;
        };
        let at = local - vec2(placed.x, placed.top);
        let on = self.mistakes(hit.block).any(|((a, b), _)| {
            let within = placed.parts.iter().filter(|p| p.start <= a && b <= p.end);
            within
                .flat_map(|p| parts::selection_rects(p, a, b, None))
                .any(|r| r.contains(at))
        });
        if on {
            self.editor.set_selection(Selection::caret(hit));
            self.open_spelling_menu(ui, hit);
        }
    }

    /// The list of corrections, under the word. Its rows have the keyboard focus: arrows, Enter, Escape.
    pub(super) fn spelling_menu(&mut self, ui: &Ui) {
        let Some(mut menu) = self.spelling.menu.take() else {
            return;
        };
        if menu.revision != self.editor.doc().revision() {
            return;
        }
        let mut rows = if let Some(remark) = &menu.remark {
            if !std::mem::replace(&mut menu.ready, true) {
                menu.focus = Some(1);
            }
            let fixes = remark.fixes.iter().map(|f| match f.as_str() {
                "" => Row::TakeOut,
                f => Row::Fix(f.to_owned()),
            });
            let note = Row::Note(remark.message.clone());
            std::iter::once(note).chain(fixes).collect()
        } else {
            let Some(checker) = &mut self.spelling.proof.checker else {
                return;
            };
            match checker.suggestions(&menu.word) {
                Suggestions::Pending => vec![Row::Note(tr("Looking for corrections…").to_owned())],
                Suggestions::Ready(list) => {
                    if !std::mem::replace(&mut menu.ready, true) {
                        menu.focus = Some(0);
                    }
                    if list.is_empty() {
                        vec![Row::Note(tr("No correction found").to_owned())]
                    } else {
                        list.into_iter().map(Row::Fix).collect()
                    }
                }
            }
        };
        let own = rows.len();
        if menu.remark.is_none() {
            rows.push(Row::Add);
        }
        rows.push(Row::Ignore);
        let Some(caret) = self.caret_rect(Pos::new(menu.at.block, menu.at.start)) else {
            return;
        };
        let at = caret.left_bottom() + self.origin.to_vec2() + vec2(0.0, 4.0);
        let focus = menu.focus.take();
        let mut chosen = None;
        let area = Area::new(Id::unique("feuillet-spelling-menu"))
            .order(Order::Foreground)
            .fixed_pos(at)
            .constrain(true)
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(180.0);
                    ui.set_max_width(360.0);
                    for (i, row) in rows.iter().enumerate() {
                        if i == own {
                            ui.separator();
                        }
                        let text = match row {
                            // What is wrong is to be read; the others only say there is nothing.
                            Row::Note(t) if menu.remark.is_some() => t.into(),
                            Row::Note(t) => egui::RichText::new(t).weak(),
                            Row::Fix(w) => egui::RichText::new(w).strong(),
                            Row::TakeOut => egui::RichText::new(tr("Take it out")).strong(),
                            Row::Add => tr("Add to the dictionary").into(),
                            Row::Ignore => tr("Ignore until Feuillet closes").into(),
                        };
                        let r = ui.add(egui::Button::new(text).frame_when_inactive(false));
                        if focus == Some(i) {
                            r.request_focus();
                        }
                        if r.has_focus() {
                            let filter = EventFilter {
                                vertical_arrows: true,
                                ..EventFilter::default()
                            };
                            ui.memory_mut(|m| m.set_focus_lock_filter(r.id, filter));
                            let pressed = |k| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
                            if pressed(Key::ArrowDown) {
                                menu.focus = Some((i + 1) % rows.len());
                            } else if pressed(Key::ArrowUp) {
                                menu.focus = Some((i + rows.len() - 1) % rows.len());
                            }
                        }
                        if r.clicked() {
                            chosen = Some(row.clone());
                        }
                    }
                });
            });
        if menu.focus.is_some() {
            ui.ctx().request_repaint();
        }
        let outside =
            area.response.clicked_elsewhere() && ui.ctx().cumulative_pass_nr() > menu.opened + 1;
        match chosen {
            Some(fix @ (Row::Fix(_) | Row::TakeOut)) => {
                let with = match fix {
                    Row::Fix(with) => with,
                    _ => String::new(),
                };
                let now = ui.input(|i| i.time);
                self.editor.replace(&[menu.at], &with, now);
                self.after_edit();
            }
            Some(Row::Add) => self.spelling.added = Some(menu.word),
            Some(Row::Ignore) => {
                let proof = &mut self.spelling.proof;
                if let Some(remark) = &menu.remark {
                    if let Some(grammar) = &mut proof.grammar {
                        grammar.ignore(&remark.message, &menu.word);
                    }
                } else if let Some(checker) = &mut proof.checker {
                    checker.ignore(&menu.word);
                }
            }
            Some(Row::Note(_)) | None => {
                if outside || ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.refocus = true;
                } else {
                    self.spelling.menu = Some(menu);
                }
                return;
            }
        }
        self.refocus = true;
        ui.ctx().request_repaint();
    }

    // ---- painting -------------------------------------------------------------------------------------

    /// The lines under the mistakes of the block drawn at `at`. The word being typed has none.
    pub(super) fn paint_misspelled(
        &self,
        painter: &egui::Painter,
        b: &super::layout::Placed,
        at: Pos2,
        tokens: &Tokens,
    ) {
        let sel = self.editor.selection();
        for ((from, to), remark) in self.mistakes(b.id) {
            if sel.is_caret() && sel.head == Pos::new(b.id, to) && self.spelling.menu.is_none() {
                continue;
            }
            for p in b.parts.iter().filter(|p| p.start <= from && to <= p.end) {
                for r in parts::selection_rects(p, from, to, None) {
                    let r = r.translate(at.to_vec2());
                    if remark.is_some() {
                        dots(painter, r, tokens);
                    } else {
                        wave(painter, r, tokens);
                    }
                }
            }
        }
    }
}

/// A wavy line at the bottom of `r`.
fn wave(painter: &egui::Painter, r: Rect, tokens: &Tokens) {
    const STEP: f32 = 2.0;
    let y = r.bottom() - 2.5;
    let n = (r.width() / STEP).ceil().max(1.0) as usize;
    let points = (0..=n)
        .map(|i| {
            let x = (r.left() + i as f32 * STEP).min(r.right());
            pos2(x, if i % 2 == 0 { y + 1.0 } else { y - 1.0 })
        })
        .collect();
    painter.add(egui::Shape::line(
        points,
        Stroke::new(1.2, tokens.misspelled),
    ));
}

/// Dots at the bottom of `r`: their shape tells them from a misspelled word, not only their colour.
fn dots(painter: &egui::Painter, r: Rect, tokens: &Tokens) {
    const STEP: f32 = 4.0;
    let n = (r.width() / STEP).floor().max(1.0) as usize;
    for i in 0..n {
        let x = r.left() + (i as f32 + 0.5) * r.width() / n as f32;
        painter.circle_filled(pos2(x, r.bottom() - 2.5), 1.2, tokens.grammar);
    }
}
