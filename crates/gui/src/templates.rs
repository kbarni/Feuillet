//! The window that makes a document from a template: first the templates of the library, then the name of the
//! new document. Arrows move, Enter chooses, Escape closes.

use std::path::Path;

use chrono::Local;
use egui::{Align2, Area, EventFilter, Frame, Key, Order, RichText, Ui, vec2};
use feuillet_core::find::{FindOptions, Query};
use feuillet_store::moves::{To, trouble};
use feuillet_store::templates::{self, Template};

use crate::app::App;
use crate::files::{select_all, stem};
use crate::i18n::tr;

/// The distance from the top of the window.
const TOP: f32 = 60.0;

#[derive(Debug)]
pub(crate) struct TemplateWindow {
    all: Vec<Template>,
    /// The one chosen: its name is asked for.
    chosen: Option<Template>,
    /// What is typed: a part of a template's name, then the document's.
    typed: String,
    selected: usize,
    error: Option<String>,
    focus: bool,
}

enum Choice {
    Close,
    Template(Template),
    Make,
}

impl App {
    /// Asks which template to make a document from.
    pub(crate) fn ask_template(&mut self) {
        let Some(root) = self.library_root() else {
            self.set_notice(tr("Choose a library folder first.").to_owned());
            return;
        };
        self.template = Some(TemplateWindow {
            all: templates::templates(&root),
            chosen: None,
            typed: String::new(),
            selected: 0,
            error: None,
            focus: true,
        });
    }

    pub(crate) fn show_template_window(&mut self, ui: &Ui) {
        let Some(mut window) = self.template.take() else {
            return;
        };
        match window.show(ui) {
            None => self.template = Some(window),
            Some(Choice::Close) => self.view.focus(),
            Some(Choice::Template(t)) => {
                window.typed = stem(&t.path);
                window.chosen = Some(t);
                window.focus = true;
                self.template = Some(window);
                ui.ctx().request_repaint();
            }
            Some(Choice::Make) => {
                let Some(t) = &window.chosen else { return };
                match self.new_from_template(&t.path, window.typed.trim()) {
                    // A message takes the focus.
                    Ok(()) if !self.has_notice() => self.view.focus(),
                    Ok(()) => {}
                    Err(e) => {
                        window.error = Some(e);
                        window.focus = true;
                        self.template = Some(window);
                    }
                }
            }
        }
    }

    /// Makes the document `name` from a template at the top of the library, and opens it.
    pub fn new_from_template(&mut self, template: &Path, name: &str) -> Result<(), String> {
        let Some(root) = self.library_root() else {
            return Err(tr("Choose a library folder first.").to_owned());
        };
        if self.path() == Some(template) {
            // With what was just typed in it.
            self.flush(0.0);
        }
        let made = templates::create(&root, template, name, Local::now().naive_local());
        let made = made.map_err(|e| trouble(&e, template, To::Name(name)))?;
        self.refresh_library();
        self.links.refresh();
        if self.open(&made.path) && made.links_left {
            self.set_notice(templates::links_left_text().to_owned());
        }
        Ok(())
    }

    /// Keeps a copy of the open document in the folder of templates.
    pub fn keep_as_template(&mut self) {
        let Some(path) = self.document_path() else {
            self.set_notice(tr("Open a document first.").to_owned());
            return;
        };
        let Some(root) = self.library_root() else {
            self.set_notice(tr("Choose a library folder first.").to_owned());
            return;
        };
        let text = feuillet_md::write(self.view.editor.doc());
        match templates::keep(&root, &path, text) {
            Ok(made) => {
                self.refresh_library();
                self.links.refresh();
                let mut said = templates::kept_text(&made);
                if made.links_left {
                    said = format!("{said} {}", templates::links_left_text());
                }
                self.set_notice(said);
            }
            Err(e) => self.set_notice(format!("{} {e}", tr("The template wasn't saved:"))),
        }
    }
}

impl TemplateWindow {
    /// The templates whose name holds what is typed.
    fn found(&self) -> Vec<Template> {
        let typed = self.typed.trim();
        let query = Query::new(typed, FindOptions::default());
        let holds = |t: &&Template| typed.is_empty() || !query.find_in(&t.label).is_empty();
        self.all.iter().filter(holds).cloned().collect()
    }

    fn show(&mut self, ui: &Ui) -> Option<Choice> {
        let naming = self.chosen.is_some();
        let found = if naming { Vec::new() } else { self.found() };
        self.selected = self.selected.min(found.len().saturating_sub(1));
        // The key or the click that opened the window is not for it.
        let fresh = std::mem::take(&mut self.focus);
        let pressed = |key| !fresh && ui.input(|i| i.key_pressed(key));
        let (down, up) = (pressed(Key::ArrowDown), pressed(Key::ArrowUp));
        let n = found.len();
        if n > 0 && down != up {
            self.selected = (self.selected + if down { 1 } else { n - 1 }) % n;
        }
        let mut choice = None;
        let area = Area::new(egui::Id::unique("feuillet-templates"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_TOP, vec2(0.0, TOP))
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(420.0);
                    let (title, hint) = if naming {
                        (tr("Name of the new document"), "")
                    } else {
                        (
                            tr("New document from a template"),
                            tr("Type a template's name"),
                        )
                    };
                    let label = ui.label(RichText::new(title).strong());
                    let field = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.typed)
                                .id_salt(naming)
                                .hint_text(hint)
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
                    if fresh {
                        field.request_focus();
                        select_all(ui, field.id, &self.typed);
                    }
                    if field.changed() {
                        self.selected = 0;
                        self.error = None;
                    }
                    if let Some(e) = &self.error {
                        ui.colored_label(ui.visuals().error_fg_color, e);
                    }
                    if naming {
                        ui.horizontal(|ui| {
                            if ui.button(tr("Create")).clicked() {
                                choice = Some(Choice::Make);
                            }
                            if ui.button(tr("Cancel")).clicked() {
                                choice = Some(Choice::Close);
                            }
                        });
                        return;
                    }
                    ui.separator();
                    if found.is_empty() {
                        let none = if self.all.is_empty() {
                            templates::how_to_make_one()
                        } else {
                            tr("Nothing found.")
                        };
                        ui.label(RichText::new(none).weak());
                    }
                    crate::popup::list(ui, TOP, 360.0).show(ui, |ui| {
                        for (i, t) in found.iter().enumerate() {
                            let r = ui.selectable_label(i == self.selected, &t.label);
                            if i == self.selected && (down || up) {
                                r.scroll_to_me(None);
                            }
                            if r.clicked() {
                                choice = Some(Choice::Template(t.clone()));
                            }
                        }
                    });
                });
            });
        if choice.is_some() {
            return choice;
        }
        // On a button, Enter is the button's.
        let in_field = ui.memory(|m| m.focused()).is_none() || ui.ctx().text_edit_focused();
        if pressed(Key::Enter) && in_field {
            if naming {
                return Some(Choice::Make);
            }
            let t = found.get(self.selected);
            return t.cloned().map(Choice::Template);
        }
        let left = !fresh && area.response.clicked_elsewhere();
        (pressed(Key::Escape) || left).then_some(Choice::Close)
    }
}
