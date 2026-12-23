//! The outline: headings listed, the current section marked, jumping by click or keyboard.

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use feuillet_core::{BlockKind, Document};
use feuillet_gui::app::App;

/// Three sections of many paragraphs, so the later ones start off screen.
fn harness() -> Harness<'static, App> {
    let mut blocks = Vec::new();
    for (level, title) in [(1, "Introduction"), (2, "Méthodes"), (2, "Résultats")] {
        blocks.push((BlockKind::Heading(level), title.to_owned()));
        for i in 0..40 {
            blocks.push((BlockKind::Paragraph, format!("{title}, paragraphe {i}.")));
        }
    }
    let mut h = Harness::builder()
        .with_size([1000.0, 600.0])
        .build_ui_state(
            |ui, app: &mut App| app.ui(ui),
            App::new(Document::from_blocks(blocks)),
        );
    h.run();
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

fn caret_text(h: &Harness<'_, App>) -> String {
    let ed = &h.state().view.editor;
    ed.doc()
        .get(ed.selection().head.block)
        .map(|b| b.text.clone())
        .unwrap_or_default()
}

fn on_screen(h: &Harness<'_, App>) -> bool {
    let head = h.state().view.editor.selection().head;
    h.state()
        .view
        .screen_pos(head)
        .is_some_and(|p| (0.0..600.0).contains(&p.y))
}

#[test]
fn a_click_on_a_heading_moves_the_caret_there_and_scrolls() {
    let mut h = harness();
    key(&mut h, Key::O, Modifiers::COMMAND | Modifiers::SHIFT);
    let current = h.get_by_label("Introduction");
    assert_eq!(
        current.accesskit_node().is_selected(),
        Some(true),
        "the caret's section is marked"
    );

    h.get_by_label("Résultats").click();
    h.run();
    assert_eq!(caret_text(&h), "Résultats");
    assert!(on_screen(&h), "the heading is scrolled into view");
    assert_eq!(
        h.get_by_label("Résultats").accesskit_node().is_selected(),
        Some(true)
    );

    // Typing goes to the document.
    h.event(Event::Text("Les ".to_owned()));
    h.run();
    assert_eq!(caret_text(&h), "Les Résultats");
}

#[test]
fn the_outline_works_from_the_keyboard() {
    let mut h = harness();
    key(&mut h, Key::O, Modifiers::COMMAND | Modifiers::SHIFT);
    // Focus is on the current heading; Down moves to the next one, Enter jumps there.
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(caret_text(&h), "Méthodes");
    assert!(on_screen(&h));
    // From the text the shortcut goes back to the outline; pressed there, it hides it.
    key(&mut h, Key::O, Modifiers::COMMAND | Modifiers::SHIFT);
    assert!(h.query_by_label("Introduction").is_some());
    key(&mut h, Key::O, Modifiers::COMMAND | Modifiers::SHIFT);
    assert!(h.query_by_label("Introduction").is_none());
}

#[test]
fn a_heading_in_a_callout_is_current_only_inside_it() {
    let doc = feuillet_md::read(
        "# A\n\n> [!note] T\n> ## B\n>\n> dedans\n\naprès[^1]\n\n[^1]: Une note.\n",
    );
    let heads = feuillet_gui::outline::headings(&doc);
    let current: Vec<Option<&str>> = doc
        .blocks()
        .iter()
        .map(|b| {
            let i = feuillet_gui::outline::section_of(&doc, &heads, b.id)?;
            Some(heads[i].text.as_str())
        })
        .collect();
    let (a, b) = (Some("A"), Some("B"));
    assert_eq!(
        current,
        [a, a, b, b, a, None],
        "title, callout, B, inside, after, note"
    );
}
