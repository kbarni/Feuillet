//! The properties panel: fields change the front matter, one undo step each; the rest stays as it was.

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use feuillet_core::{BlockKind, Document};
use feuillet_gui::app::App;

const FM: &str = "---\ntitle: Essai\n# un commentaire\nauthor:\n  name: X\n---\n\n";

fn harness() -> Harness<'static, App> {
    let mut doc = Document::from_blocks([(BlockKind::Paragraph, "Texte".to_owned())]);
    doc.front_matter = Some(FM.to_owned());
    let mut h = Harness::builder()
        .with_size([1000.0, 600.0])
        .build_ui_state(|ui, app: &mut App| app.ui(ui), App::new(doc));
    h.run();
    key(&mut h, Key::I, Modifiers::COMMAND | Modifiers::SHIFT);
    h
}

fn key(h: &mut Harness<'_, App>, key: Key, modifiers: Modifiers) {
    h.event(Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    });
    h.run();
}

fn type_str(h: &mut Harness<'_, App>, s: &str) {
    h.event(Event::Text(s.to_owned()));
    h.run();
}

fn fm(h: &Harness<'_, App>) -> Option<String> {
    h.state().view.editor.doc().front_matter.clone()
}

#[test]
fn a_field_change_applies_on_enter_and_undoes_in_one_step() {
    let mut h = harness();
    // Focus is in the first field (title); select all and type over it, with accents.
    key(&mut h, Key::A, Modifiers::COMMAND);
    type_str(&mut h, "Été : bilan");
    assert_eq!(fm(&h).as_deref(), Some(FM), "nothing applied while typing");
    key(&mut h, Key::Enter, Modifiers::NONE);
    let expected = FM.replace("title: Essai", "title: \"Été : bilan\"");
    assert_eq!(fm(&h), Some(expected));
    // Back in the text, undo restores the old title.
    key(&mut h, Key::Escape, Modifiers::NONE);
    key(&mut h, Key::Z, Modifiers::COMMAND);
    assert_eq!(fm(&h).as_deref(), Some(FM));
}

#[test]
fn escape_cancels_a_field_change() {
    let mut h = harness();
    type_str(&mut h, " brouillon");
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert_eq!(fm(&h).as_deref(), Some(FM));
    h.run();
    assert!(
        h.query_by_value("Essai brouillon").is_none(),
        "the field shows the document again"
    );
}

#[test]
fn tags_are_added_as_a_list_and_properties_can_be_removed() {
    let mut h = harness();
    h.get_by_label("New property").click();
    h.run();
    type_str(&mut h, "tags");
    key(&mut h, Key::Enter, Modifiers::NONE);
    // Focus moves to the new field.
    type_str(&mut h, "vigne, sol");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(
        fm(&h),
        Some(FM.replace("  name: X\n", "  name: X\ntags:\n  - vigne\n  - sol\n"))
    );
    h.get_by_label("Remove title").click();
    h.run();
    let now = fm(&h).unwrap_or_default();
    assert!(!now.contains("title"));
    assert!(
        now.contains("# un commentaire\nauthor:\n  name: X\n"),
        "the rest is kept: {now}"
    );
}

#[test]
fn yaml_that_would_end_the_front_matter_is_refused() {
    let mut h = harness();
    h.get_by_label("Edit as YAML").click();
    h.run();
    key(&mut h, Key::A, Modifiers::COMMAND);
    type_str(&mut h, "a: 1\n---\nb: 2");
    h.get_by_label("Apply").click();
    h.run();
    assert_eq!(fm(&h).as_deref(), Some(FM));
    assert!(
        h.query_by_label_contains("would end the properties")
            .is_some()
    );
}
