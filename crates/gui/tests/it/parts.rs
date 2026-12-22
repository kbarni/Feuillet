//! Text laid out in parts (table cells) and inline elements drawn differently from their source.

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use feuillet_core::{Pos, Selection};
use feuillet_gui::app::App;

const DOC: &str = "# Titre {#sec:t}

Avant[^note] et @tbl:t, fin.

> [!note]- Replié
> Caché.

| a | b |
|---|---|
| c | d |

: {#tbl:t}

[^note]: La note.
";

fn harness() -> Harness<'static, App> {
    let mut h = Harness::builder().with_size([800.0, 600.0]).build_ui_state(
        |ui, app: &mut App| app.ui(ui),
        App::new(feuillet_md::read(DOC)),
    );
    h.run();
    h
}

fn caret(h: &mut Harness<'_, App>, block: usize, offset: usize) {
    let id = h.state().view.editor.doc().blocks()[block].id;
    h.state_mut()
        .view
        .editor
        .set_selection(Selection::caret(Pos::new(id, offset)));
    h.run();
}

fn at(h: &Harness<'_, App>) -> (usize, usize) {
    let ed = &h.state().view.editor;
    let head = ed.selection().head;
    (
        ed.doc().index_of(head.block).unwrap_or(usize::MAX),
        head.offset,
    )
}

fn key(h: &mut Harness<'_, App>, key: Key) {
    h.event(Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    h.run();
}

fn x(h: &Harness<'_, App>, block: usize, offset: usize) -> f32 {
    let view = &h.state().view;
    let id = view.editor.doc().blocks()[block].id;
    view.screen_pos(Pos::new(id, offset))
        .map_or(f32::NAN, |p| p.x)
}

#[test]
fn an_element_shows_its_source_only_while_the_caret_is_on_it() {
    let mut h = harness();
    caret(&mut h, 1, 0);
    let away = x(&h, 1, 12) - x(&h, 1, 5);
    caret(&mut h, 1, 8);
    let on = x(&h, 1, 12) - x(&h, 1, 5);
    assert!(on > away * 2.0, "source {on} wide, note number {away} wide");
}

#[test]
fn down_and_up_go_through_the_cells_of_a_column() {
    let mut h = harness();
    // Second column of the header row: "a\tb\nc\td".
    caret(&mut h, 4, 2);
    key(&mut h, Key::ArrowDown);
    assert_eq!(at(&h), (4, 6));
    key(&mut h, Key::ArrowUp);
    key(&mut h, Key::ArrowUp);
    // Above the table: the folded callout's title, not what it hides.
    assert_eq!(at(&h).0, 2);
}

#[test]
fn moving_the_caret_into_a_folded_callout_opens_it() {
    let mut h = harness();
    let top = |h: &Harness<'_, App>| {
        let view = &h.state().view;
        let id = view.editor.doc().blocks()[4].id;
        view.screen_pos(Pos::new(id, 0)).map_or(f32::NAN, |p| p.y)
    };
    let folded = top(&h);
    caret(&mut h, 3, 0);
    assert!(top(&h) > folded, "the callout's text takes room again");
}

#[test]
fn enter_at_the_end_of_a_line_with_elements_splits_at_the_right_place() {
    let mut h = harness();
    caret(&mut h, 1, 0);
    key(&mut h, Key::End);
    assert_eq!(at(&h), (1, 28));
}
