//! A small list to pick from, next to a block: type to filter, arrows, Enter, Escape. Used for the kind of a
//! callout and the language of a code block.

use egui::{Area, Context, EventFilter, Frame, Id, Key, Order, Pos2, RichText, Ui};
use feuillet_core::slash;

use crate::i18n::tr;

/// An entry: what is shown, and other words that find it.
#[derive(Clone, Debug)]
pub struct Entry {
    pub label: String,
    pub keywords: Vec<String>,
}

#[derive(Debug)]
pub struct Picker {
    label: &'static str,
    entries: Vec<Entry>,
    query: String,
    /// Position in the filtered list.
    selected: usize,
    focus_pending: bool,
    /// The pass it opened in: the click that opened it is outside it.
    opened: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Picked {
    Entry(usize),
    /// What was typed, when nothing in the list matches it.
    Typed(String),
    Closed,
}

impl Picker {
    pub fn new(ctx: &Context, label: &'static str, entries: Vec<Entry>, selected: usize) -> Self {
        Self {
            label,
            entries,
            query: String::new(),
            selected,
            focus_pending: true,
            opened: ctx.cumulative_pass_nr(),
        }
    }

    fn matches(&self) -> Vec<usize> {
        let mut found: Vec<(u32, usize)> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| {
                let words: Vec<&str> = e.keywords.iter().map(String::as_str).collect();
                slash::score(&self.query, &e.label, &words).map(|s| (s, i))
            })
            .collect();
        found.sort_unstable();
        found.into_iter().map(|(_, i)| i).collect()
    }

    /// Shows the list under `at`; `icon` draws what goes before an entry's name.
    pub fn show(
        &mut self,
        ctx: &Context,
        id: Id,
        at: Pos2,
        icon: impl Fn(&mut Ui, usize),
    ) -> Option<Picked> {
        let found = self.matches();
        let n = found.len();
        self.selected = self.selected.min(n.saturating_sub(1));
        let pressed = |k| ctx.input(|i| i.key_pressed(k));
        let (down, up) = (pressed(Key::ArrowDown), pressed(Key::ArrowUp));
        if n > 0 && down {
            self.selected = (self.selected + 1) % n;
        } else if n > 0 && up {
            self.selected = (self.selected + n - 1) % n;
        }
        let reveal = down || up || self.focus_pending;
        let mut picked = None;
        let area = Area::new(id)
            .order(Order::Foreground)
            .fixed_pos(at)
            .constrain(true)
            .show(ctx, |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(220.0);
                    let label = ui.label(RichText::new(self.label).weak());
                    let field = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.query)
                                .hint_text(tr("Type to filter"))
                                .desired_width(f32::INFINITY)
                                .return_key(None)
                                .event_filter(EventFilter {
                                    tab: false,
                                    horizontal_arrows: true,
                                    vertical_arrows: true,
                                    escape: true,
                                }),
                        )
                        .labelled_by(label.id);
                    if std::mem::take(&mut self.focus_pending) {
                        field.request_focus();
                    }
                    if field.changed() {
                        self.selected = 0;
                    }
                    if found.is_empty() {
                        ui.label(RichText::new(tr("Nothing found.")).weak());
                    }
                    egui::ScrollArea::vertical()
                        .max_height(280.0)
                        .show(ui, |ui| {
                            for (row, &i) in found.iter().enumerate() {
                                let on = row == self.selected;
                                ui.horizontal(|ui| {
                                    icon(ui, i);
                                    let r = ui.selectable_label(on, &self.entries[i].label);
                                    if on && reveal {
                                        r.scroll_to_me(None);
                                    }
                                    if r.clicked() {
                                        picked = Some(Picked::Entry(i));
                                    }
                                });
                            }
                        });
                });
            });
        if picked.is_some() {
            return picked;
        }
        if pressed(Key::Enter) {
            return Some(match found.get(self.selected) {
                Some(i) => Picked::Entry(*i),
                None => Picked::Typed(self.query.trim().to_owned()),
            });
        }
        let outside =
            area.response.clicked_elsewhere() && ctx.cumulative_pass_nr() > self.opened + 1;
        (pressed(Key::Escape) || outside).then_some(Picked::Closed)
    }
}
