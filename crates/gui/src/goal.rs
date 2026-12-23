//! The document's word goal: the field that sets it, and how far it is in the status bar. The goal is a
//! property of the document (`word-goal: 1500`), so it is in its file.

use egui::{Key, Panel, RichText, Role, Ui, WidgetInfo};
use feuillet_core::props;

use crate::app::{App, prop_error};
use crate::files::select_all;
use crate::i18n::tr;

/// The goal, being typed.
#[derive(Debug)]
pub(crate) struct GoalEdit {
    text: String,
    error: Option<&'static str>,
    focus: bool,
}

impl App {
    /// Asks for the number of words the document should have.
    pub(crate) fn ask_goal(&mut self) {
        if !self.has_doc() {
            return;
        }
        let goal = self.view.editor.word_goal();
        self.goal = Some(GoalEdit {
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
                let label = ui.label(RichText::new(tr("Words to write")).strong());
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
            match self.view.editor.set_word_goal(&g.text, now) {
                Ok(()) => cancel = true,
                Err(e) => {
                    g.error = Some(prop_error(&e));
                    g.focus = true;
                }
            }
        }
        if cancel {
            self.goal = None;
            self.view.focus();
        }
    }

    /// How much of the goal is written, in the status bar.
    pub(crate) fn goal_status(&self, ui: &mut Ui, words: usize) {
        let Some(goal) = self.view.editor.word_goal() else {
            return;
        };
        let percent = props::goal_percent(words, goal);
        let part = (words as f32 / goal as f32).min(1.0);
        let bar = egui::ProgressBar::new(part)
            .desired_width(70.0)
            .desired_height(6.0)
            .fill(ui.visuals().hyperlink_color);
        let text = format!("{percent} % {} {goal}", tr("of"));
        ui.add(bar)
            .widget_info(|| WidgetInfo::labeled(Role::ProgressIndicator, true, tr("Word goal")));
        ui.label(text);
    }
}
