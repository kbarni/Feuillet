use egui::{Event, ImeEvent, Key, Modifiers, PointerButton, Pos2};
use egui_kittest::Harness;
use feuillet_core::{BlockKind, Document, Pos};
use feuillet_gui::app::App;

fn harness(lines: &[&str]) -> Harness<'static, App> {
    let doc = Document::from_blocks(
        lines
            .iter()
            .map(|l| (BlockKind::Paragraph, (*l).to_owned())),
    );
    let mut h = Harness::builder()
        .with_size([800.0, 600.0])
        .build_ui_state(|ui, app: &mut App| app.ui(ui), App::new(doc));
    h.run();
    h
}

fn texts(h: &Harness<'_, App>) -> Vec<String> {
    h.state()
        .view
        .editor
        .doc()
        .blocks()
        .iter()
        .map(|b| b.text.clone())
        .collect()
}

fn pos(h: &Harness<'_, App>, block: usize, offset: usize) -> Pos {
    Pos::new(h.state().view.editor.doc().blocks()[block].id, offset)
}

fn screen(h: &Harness<'_, App>, block: usize, offset: usize) -> Pos2 {
    h.state()
        .view
        .screen_pos(pos(h, block, offset))
        .unwrap_or_default()
}

fn press(h: &Harness<'_, App>, at: Pos2, pressed: bool) {
    h.event(Event::PointerMoved(at));
    h.event(Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
}

#[test]
fn typing_french_with_an_input_method_across_blocks() {
    let mut h = harness(&["", "fin"]);
    h.event(Event::Text("Été, ".to_owned()));
    // Composing "ê" with an input method: preedit first, then the committed character.
    h.event(Event::Ime(ImeEvent::Preedit {
        text: "^".to_owned(),
        active_range_chars: None,
    }));
    h.run();
    assert_eq!(
        texts(&h)[0],
        "Été, ",
        "preedit text must not enter the document"
    );
    h.event(Event::Ime(ImeEvent::Commit("ê".to_owned())));
    h.event(Event::Text("tre".to_owned()));
    h.key_press(Key::Enter);
    h.event(Event::Text("« ça » ".to_owned()));
    h.run();
    assert_eq!(texts(&h), ["Été, être", "« ça » ", "fin"]);
}

#[test]
fn dragging_across_three_blocks_and_deleting_joins_them() {
    let mut h = harness(&["Première ligne", "deuxième", "troisième ligne"]);
    let (from, to) = (screen(&h, 0, 8), screen(&h, 2, 9));
    press(&h, from, true);
    h.run();
    h.event(Event::PointerMoved(to));
    h.run();
    press(&h, to, false);
    h.run();
    h.key_press(Key::Backspace);
    h.run();
    assert_eq!(texts(&h), ["Première ligne"]);
}

#[test]
fn shift_down_extends_the_selection_into_the_next_block() {
    let mut h = harness(&["abc", "def", "ghi"]);
    h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowDown);
    h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowDown);
    h.run();
    h.key_press(Key::Delete);
    h.run();
    assert_eq!(
        texts(&h).len(),
        1,
        "the selection should have reached the third block"
    );
}

#[test]
fn undo_after_typing_restores_the_text() {
    let mut h = harness(&["mot"]);
    h.key_press(Key::End);
    h.event(Event::Text("s".to_owned()));
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert_eq!(texts(&h), ["mot"]);
}

/// Writes a screenshot of the sample document to `$FEUILLET_SHOT` (a PNG path), for looking at the
/// rendering. Does nothing without the variable.
#[test]
fn screenshot_of_the_sample() {
    let Ok(path) = std::env::var("FEUILLET_SHOT") else {
        return;
    };
    let mut h = Harness::builder()
        .with_size([1000.0, 760.0])
        .with_theme(egui::Theme::Light)
        .wgpu()
        .build_ui_state(
            |ui, app: &mut App| app.ui(ui),
            App::new(feuillet_gui::sample::document(1000)),
        );
    h.run();
    // Select from the middle of the first paragraph into the next block, to show a cross-block selection.
    let (from, to) = (screen(&h, 2, 20), screen(&h, 3, 30));
    press(&h, from, true);
    h.run();
    h.event(Event::PointerMoved(to));
    h.run();
    press(&h, to, false);
    h.run();
    match h.render() {
        Ok(img) => img
            .save(&path)
            .unwrap_or_else(|e| eprintln!("cannot save {path}: {e}")),
        Err(e) => eprintln!("cannot render: {e}"),
    }
}
