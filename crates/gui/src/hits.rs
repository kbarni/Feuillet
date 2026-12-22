//! A list of places in documents, grouped by document, with the text around each: what the search and
//! backlinks panels show. Arrows move between places (keyboard focus), Enter or a click opens one.

use std::path::PathBuf;

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, EventFilter, Id, Key, Modifiers, RichText, Stroke, TextStyle, Ui};

use crate::theme::Tokens;

/// Chars of context before a place, few enough that the place itself stays in a narrow panel.
const BEFORE: usize = 24;
const AFTER: usize = 60;

/// A place in a document: chars `start..end` of block number `block`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub path: PathBuf,
    pub block: usize,
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub place: Place,
    before: String,
    hit: String,
    after: String,
}

impl Row {
    /// The place with the text around it, without line breaks. `shown` stands for the place's own text.
    pub fn new(place: Place, text: &str, shown: Option<String>) -> Row {
        let line = |c: char| if c.is_whitespace() { ' ' } else { c };
        let (start, end) = (place.start, place.end);
        let from = start.saturating_sub(BEFORE);
        let mut chars = text.chars().map(line).skip(from);
        let mut before: String = chars.by_ref().take(start - from).collect();
        // Start at a whole word.
        if from > 0 {
            before = match before.split_once(' ') {
                Some((_, rest)) => format!("…{rest}"),
                None => format!("…{before}"),
            };
        }
        let hit: String = chars.by_ref().take(end - start).collect();
        let mut after: String = chars.by_ref().take(AFTER).collect();
        if chars.next().is_some() {
            after.push('…');
        }
        Row {
            place,
            before: before.trim_start().to_owned(),
            hit: shown.unwrap_or(hit),
            after,
        }
    }

    fn job(&self, ui: &Ui, tokens: &Tokens) -> LayoutJob {
        let font = TextStyle::Body.resolve(ui.style());
        // The button gives this text its colour, which changes with focus.
        let plain = TextFormat::simple(font, Color32::PLACEHOLDER);
        // Underlined as well as coloured, so the match doesn't rely on colour.
        let hit = TextFormat {
            background: tokens.find_match,
            color: tokens.text,
            underline: Stroke::new(1.0, tokens.text),
            ..plain.clone()
        };
        let mut job = LayoutJob::default();
        job.append(&self.before, 0.0, plain.clone());
        job.append(&self.hit, 0.0, hit);
        job.append(&self.after, 0.0, plain);
        job
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    /// Shown after the name: the folder, the number of places.
    pub detail: String,
    pub rows: Vec<Row>,
}

/// The list's keyboard state.
#[derive(Debug, Default)]
pub struct HitList {
    /// Give focus to this row on the next frame.
    focus: Option<usize>,
}

impl HitList {
    /// Moves keyboard focus to the first row on the next frame.
    pub fn focus_first(&mut self) {
        self.focus = Some(0);
    }

    /// Shows the groups. Returns the place chosen, and whether Up was pressed on the first row (to go back
    /// to what is above the list).
    pub fn show(
        &mut self,
        ui: &mut Ui,
        tokens: &Tokens,
        groups: &[Group],
    ) -> (Option<Place>, bool) {
        let mut chosen = None;
        let mut leave = false;
        let focus = self.focus.take();
        let count: usize = groups.iter().map(|g| g.rows.len()).sum();
        let arrows = EventFilter {
            vertical_arrows: true,
            ..EventFilter::default()
        };
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                let mut n = 0;
                for g in groups {
                    ui.horizontal(|ui| {
                        ui.add(egui::Label::new(RichText::new(&g.name).strong()).truncate());
                        ui.add(
                            egui::Label::new(RichText::new(&g.detail).color(tokens.muted))
                                .truncate(),
                        );
                    });
                    for row in &g.rows {
                        let job = row.job(ui, tokens);
                        let r = ui.add(egui::Button::selectable(false, job));
                        ui.ctx().accesskit_node_builder(r.id, |node| {
                            node.set_role(egui::accesskit::Role::ListItem);
                        });
                        if focus == Some(n) {
                            r.request_focus();
                            r.scroll_to_me(None);
                        }
                        if r.has_focus() {
                            ui.memory_mut(|m| m.set_focus_lock_filter(r.id, arrows));
                            let pressed =
                                |key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
                            if pressed(Key::ArrowDown) && n + 1 < count {
                                self.focus = Some(n + 1);
                            } else if pressed(Key::ArrowUp) {
                                match n.checked_sub(1) {
                                    Some(up) => self.focus = Some(up),
                                    None => leave = true,
                                }
                            }
                        }
                        if r.clicked() {
                            chosen = Some(row.place.clone());
                        }
                        n += 1;
                    }
                    ui.add_space(6.0);
                }
            });
        if self.focus.is_some() {
            ui.ctx().request_repaint();
        }
        (chosen, leave)
    }
}

/// A panel's title with a button that closes it. Returns whether it was pressed.
pub fn title(ui: &mut Ui, name: &str) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        ui.strong(name);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            close = ui.button(crate::i18n::tr("Close")).clicked();
        });
    });
    ui.separator();
    close
}

/// The id of a panel's list, to keep two lists apart.
pub fn list_id(panel: &str) -> Id {
    Id::unique(("feuillet-hits", panel))
}
