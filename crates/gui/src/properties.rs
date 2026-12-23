//! The properties in the sidebar (`Ctrl+Shift+I`): the document's front matter as named fields. A field's change
//! is applied when it loses focus or on Enter (one undo step); Escape cancels it. Values the fields can't
//! show (nested maps, multi-line text) are listed and changed with "Edit as YAML". The panel only sends
//! commands: the text of the front matter is rewritten by `feuillet_core::props`.

use std::collections::HashMap;

use egui::{Key, RichText, TextEdit, Ui};
use feuillet_core::props::{self, Property, Value};

use crate::i18n::tr;

/// What the user changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Set(String, Value),
    Add(String, Value),
    Remove(String),
    /// The text between the `---` lines.
    Yaml(String),
}

#[derive(Debug, Default)]
pub struct Properties {
    /// Text being typed in a field, by property, until it is applied or cancelled.
    drafts: HashMap<String, String>,
    new_key: String,
    /// The YAML text while "Edit as YAML" is open.
    yaml: Option<String>,
    error: Option<String>,
    /// Field to give keyboard focus to on the next frame: a property's value, or (`None`) the first field.
    focus_pending: Option<Option<String>>,
}

/// Keys that hold a list when added.
fn is_list_key(key: &str) -> bool {
    matches!(key, "tags" | "aliases" | "keywords" | "authors")
}

/// The text a field shows, or `None` when the value can't be edited in a field. A list item holding a
/// comma would split on the way back, so such lists are edited as YAML.
fn field_text(value: &Value) -> Option<String> {
    match value {
        Value::Text(t) => Some(t.clone()),
        Value::List(items) if items.iter().all(|i| !i.contains(',')) => Some(items.join(", ")),
        Value::List(_) | Value::Complex => None,
    }
}

fn parse_field(old: &Value, text: &str) -> Value {
    match old {
        Value::List(_) => Value::List(
            text.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect(),
        ),
        _ => Value::Text(text.trim().to_owned()),
    }
}

impl Properties {
    /// Moves keyboard focus into the panel on the next frame.
    pub fn focus(&mut self) {
        self.focus_pending = Some(None);
    }

    /// Shows why the last change was refused.
    pub fn refuse(&mut self, why: String) {
        self.error = Some(why);
    }

    /// The last change worked: leave the YAML editor and clear the error.
    pub fn applied(&mut self, change: &Change) {
        self.error = None;
        match change {
            Change::Yaml(_) => self.yaml = None,
            Change::Add(key, _) => {
                self.new_key.clear();
                self.focus_pending = Some(Some(key.clone()));
            }
            Change::Set(..) | Change::Remove(_) => {}
        }
    }

    pub fn show(&mut self, ui: &mut Ui, front_matter: Option<&str>) -> Option<Change> {
        ui.strong(tr("Properties"));
        ui.separator();
        let mut change = None;
        let focus = self.focus_pending.take();

        if let Some(text) = &mut self.yaml {
            let name = ui.label(tr("Properties as YAML"));
            let r = ui
                .add(
                    TextEdit::multiline(text)
                        .code_editor()
                        .desired_rows(6)
                        .desired_width(f32::INFINITY),
                )
                .labelled_by(name.id);
            if focus.is_some() {
                r.request_focus();
            }
            let text = text.clone();
            let (apply, cancel) = ui
                .horizontal(|ui| {
                    (
                        ui.button(tr("Apply")).clicked(),
                        ui.button(tr("Cancel")).clicked(),
                    )
                })
                .inner;
            if apply {
                change = Some(Change::Yaml(text));
            } else if cancel {
                self.yaml = None;
                self.error = None;
            }
            self.show_error(ui);
            return change;
        }

        let recognised = front_matter.is_none() || props::body(front_matter).is_some();
        if !recognised {
            ui.label(RichText::new(tr("The properties of this file can't be edited here.")).weak());
            return None;
        }
        let list = props::properties(front_matter);
        if list.is_empty() {
            ui.label(RichText::new(tr("No properties yet.")).weak());
        }
        let mut first_field = focus == Some(None);
        // Each value is below its name: beside it, there is no room in a sidebar.
        for Property { key, value } in &list {
            ui.push_id(key, |ui| {
                let name = ui
                    .horizontal(|ui| {
                        let name = ui.label(key);
                        let right = egui::Layout::right_to_left(egui::Align::Center);
                        let remove = ui
                            .with_layout(right, |ui| ui.small_button(tr("Remove")))
                            .inner;
                        let label = format!("{} {key}", tr("Remove"));
                        ui.ctx()
                            .accesskit_node_builder(remove.id, |n| n.set_label(label));
                        if remove.clicked() {
                            change = Some(Change::Remove(key.clone()));
                        }
                        name
                    })
                    .inner;
                match field_text(value) {
                    Some(shown) => {
                        let draft = self.drafts.entry(key.clone()).or_insert(shown.clone());
                        let mut edit = TextEdit::singleline(draft).desired_width(f32::INFINITY);
                        if matches!(value, Value::List(_)) {
                            edit = edit.hint_text(tr("comma, separated"));
                        }
                        let r = ui.add(edit).labelled_by(name.id);
                        let wanted = matches!(&focus, Some(Some(k)) if k == key);
                        if wanted || std::mem::take(&mut first_field) {
                            r.request_focus();
                        }
                        if r.lost_focus() {
                            let cancelled = ui.input(|i| i.key_pressed(Key::Escape));
                            let text = self.drafts.remove(key).unwrap_or_default();
                            if !cancelled && text != shown {
                                change = Some(Change::Set(key.clone(), parse_field(value, &text)));
                            }
                        } else if !r.has_focus() {
                            // Not being edited: follow the document (undo, external changes).
                            self.drafts.remove(key);
                        }
                    }
                    None => {
                        ui.label(RichText::new(tr("(edit as YAML)")).weak().italics());
                    }
                }
                ui.add_space(4.0);
            });
        }

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let r = ui.add(
                TextEdit::singleline(&mut self.new_key)
                    .hint_text(tr("New property"))
                    .desired_width(140.0),
            );
            ui.ctx()
                .accesskit_node_builder(r.id, |n| n.set_label(tr("New property")));
            if std::mem::take(&mut first_field) {
                r.request_focus();
            }
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let add = ui.add_enabled(
                !self.new_key.trim().is_empty(),
                egui::Button::new(tr("Add")),
            );
            if (enter || add.clicked()) && !self.new_key.trim().is_empty() {
                let key = self.new_key.trim().to_owned();
                let value = if is_list_key(&key) {
                    Value::List(Vec::new())
                } else {
                    Value::Text(String::new())
                };
                change = Some(Change::Add(key, value));
            }
        });
        if ui.button(tr("Edit as YAML")).clicked() {
            self.yaml = Some(props::body(front_matter).unwrap_or_default());
            self.focus_pending = Some(None);
        }
        self.show_error(ui);
        change
    }

    fn show_error(&self, ui: &mut Ui) {
        if let Some(e) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
    }
}
