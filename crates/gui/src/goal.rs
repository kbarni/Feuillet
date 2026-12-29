//! The document's word goal and the daily one: the field that sets them, and how far they are in the status
//! bar. The document's goal is a property (`word-goal: 1500`), so it is in its file; the daily one is a
//! preference, for all the documents together.

use std::path::PathBuf;

use egui::{Key, Panel, RichText, Role, Ui, WidgetInfo};
use feuillet_core::props;
use feuillet_store::{Daily, Session};

use crate::app::{App, prop_error};
use crate::files::select_all;
use crate::i18n::tr;

/// The goal, being typed.
#[derive(Debug)]
pub(crate) struct GoalEdit {
    /// The goal of each day, not of the document.
    daily: bool,
    text: String,
    error: Option<&'static str>,
    focus: bool,
}

impl App {
    /// Turns the book layout of the document's exports on or off, and says which it is: the page doesn't show it.
    pub(crate) fn toggle_book_layout(&mut self, now: f64) {
        let said = match self.view.editor.toggle_book_layout(now) {
            Ok(true) => tr("Exports of this document are laid out as a book.").to_owned(),
            Ok(false) => tr("Exports of this document are laid out as a report.").to_owned(),
            Err(e) => prop_error(&e).to_owned(),
        };
        self.set_notice(said);
    }

    /// Asks for the number of words the document should have.
    pub(crate) fn ask_goal(&mut self) {
        if !self.has_doc() {
            return;
        }
        self.edit_goal(false, self.view.editor.word_goal());
    }

    /// Asks for the number of words to write each day.
    pub(crate) fn ask_daily_goal(&mut self) {
        self.edit_goal(true, self.values.daily_goal);
    }

    fn edit_goal(&mut self, daily: bool, goal: Option<usize>) {
        self.goal = Some(GoalEdit {
            daily,
            text: goal.map_or_else(String::new, |n| n.to_string()),
            error: None,
            focus: true,
        });
    }

    /// The field for the goal, above the page.
    pub(crate) fn goal_bar(&mut self, ui: &mut Ui) {
        let Some(g) = &mut self.goal else { return };
        let (mut done, mut cancel) = (false, false);
        Panel::top("goal").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let title = match g.daily {
                    true => tr("Words to write each day"),
                    false => tr("Words to write"),
                };
                let label = ui.label(RichText::new(title).strong());
                let field = ui
                    .add(
                        egui::TextEdit::singleline(&mut g.text)
                            .hint_text(tr("Empty: no goal"))
                            .desired_width(120.0),
                    )
                    .labelled_by(label.id);
                if std::mem::take(&mut g.focus) {
                    field.request_focus();
                    select_all(ui, field.id, &g.text);
                }
                if field.changed() {
                    g.error = None;
                }
                done = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                cancel = ui.input(|i| i.key_pressed(Key::Escape));
                done |= ui.button(tr("Set the goal")).clicked();
                cancel |= ui.button(tr("Cancel")).clicked();
                if let Some(e) = g.error {
                    ui.label(RichText::new(e).color(ui.visuals().error_fg_color));
                }
            });
        });
        if done && !cancel {
            let now = ui.input(|i| i.time);
            let set = match (g.daily, props::parse_goal(&g.text)) {
                (false, _) => self.view.editor.set_word_goal(&g.text, now),
                (true, None) if !g.text.trim().is_empty() => Err(props::PropError::NotANumber),
                (true, goal) => {
                    self.values.daily_goal = goal;
                    Ok(())
                }
            };
            match set {
                Ok(()) => cancel = true,
                Err(e) => {
                    g.error = Some(prop_error(&e));
                    g.focus = true;
                }
            }
        }
        if cancel {
            self.goal = None;
            let daily = self.values.daily_goal;
            self.change_prefs(|p| p.daily_goal = daily);
            self.view.focus();
        }
    }

    /// How much of the goal is written, in the status bar.
    pub(crate) fn goal_status(&self, ui: &mut Ui, words: usize) {
        let Some(goal) = self.view.editor.word_goal() else {
            return;
        };
        let percent = props::goal_percent(words, goal);
        progress(ui, words, goal, tr("Word goal"));
        ui.label(format!("{percent} % {} {goal}", tr("of")));
    }

    /// Keeps the count of the words written today in `path`, from now on.
    pub fn set_daily(&mut self, path: PathBuf) {
        self.daily = Daily::new(path);
    }

    /// Adds what was just written to today's words. Nothing is kept without a goal.
    pub(crate) fn count_today(&mut self) {
        let written = self.session.as_mut().map_or(0, Session::take_written);
        if self.values.daily_goal.is_some() {
            // A count that can't be written is still shown.
            let _ = self.daily.add(today(), written);
        }
    }

    /// The words written today and how many there should be, in the status bar.
    pub(crate) fn daily_status(&self, ui: &mut Ui) {
        let Some(goal) = self.values.daily_goal else {
            return;
        };
        let words = self.daily.words(today());
        ui.separator();
        progress(ui, words, goal, tr("Daily goal"));
        ui.label(format!("{}: {words} {} {goal}", tr("Today"), tr("of")))
            .on_hover_text(tr("Daily goal"));
    }
}

fn today() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}

fn progress(ui: &mut Ui, words: usize, goal: usize, name: &str) {
    let part = (words as f32 / goal as f32).min(1.0);
    let bar = egui::ProgressBar::new(part)
        .desired_width(70.0)
        .desired_height(6.0)
        .fill(ui.visuals().hyperlink_color);
    ui.add(bar)
        .widget_info(|| WidgetInfo::labeled(Role::ProgressIndicator, true, name));
}
