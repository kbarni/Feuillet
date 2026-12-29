use egui::{Event, ImeEvent, Key, Modifiers, PointerButton, Pos2};
use egui_kittest::Harness;
use feuillet_core::{BlockKind, Document, Pos};
use feuillet_gui::app::App;
use feuillet_store::Theme;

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
/// rendering, or of the Markdown file `$FEUILLET_SHOT_MD`, with its folder as the library, in the theme
/// `$FEUILLET_SHOT_THEME` (its name in the preferences) and with the settings open if
/// `$FEUILLET_SHOT_SETTINGS` is set. `$FEUILLET_SHOT_KEYS` are letters pressed with Ctrl+Shift, to open a tab of
/// the sidebar (`O` for the outline). `$FEUILLET_SHOT_HEIGHT` is the window's height, and with
/// `$FEUILLET_SHOT_PLAIN` nothing is selected. `$FEUILLET_SHOT_LANGUAGE` is the interface's (`fr`).
/// With `$FEUILLET_SHOT_MAP` the mind map is open. Does nothing without the first variable.
#[test]
fn screenshot_of_the_sample() {
    let Ok(path) = std::env::var("FEUILLET_SHOT") else {
        return;
    };
    let language = std::env::var("FEUILLET_SHOT_LANGUAGE").ok();
    feuillet_gui::i18n::use_language(None, language.as_deref());
    let height = std::env::var("FEUILLET_SHOT_HEIGHT").ok();
    let height = height.and_then(|h| h.parse().ok()).unwrap_or(760.0);
    let mut h = Harness::builder()
        .with_size([1000.0, height])
        .with_theme(egui::Theme::Light)
        .wgpu()
        .build_ui_state(
            |ui, app: &mut App| app.ui(ui),
            match std::env::var("FEUILLET_SHOT_MD") {
                // Opened as a file, so its pictures are found.
                Ok(md) => {
                    let md = std::path::PathBuf::from(md);
                    App::with_library(md.parent().map(Into::into), Some(md), None)
                }
                Err(_) => App::new(feuillet_gui::sample::document(1000)),
            },
        );
    let ctx = h.ctx.clone();
    h.state_mut().apply_fonts(&ctx);
    let wanted = std::env::var("FEUILLET_SHOT_THEME").unwrap_or_default();
    if let Some(theme) = Theme::ALL.into_iter().find(|t| t.key() == wanted) {
        h.state_mut().set_theme(theme);
    }
    h.state().apply_theme(&ctx);
    h.run();
    // Pictures are read in the background.
    std::thread::sleep(std::time::Duration::from_millis(500));
    h.run();
    h.run();
    if std::env::var("FEUILLET_SHOT_PLAIN").is_err() {
        // Select from inside the formatted paragraph into the next block, to show a cross-block selection.
        let (from, to) = (screen(&h, 1, 20), screen(&h, 2, 10));
        press(&h, from, true);
        h.run();
        h.event(Event::PointerMoved(to));
        h.run();
        press(&h, to, false);
        h.run();
    }
    if std::env::var("FEUILLET_SHOT_SETTINGS").is_ok() {
        h.key_press_modifiers(Modifiers::COMMAND, Key::Comma);
        h.run();
    }
    if std::env::var("FEUILLET_SHOT_MAP").is_ok() {
        h.key_press_modifiers(Modifiers::COMMAND, Key::M);
        h.run();
        h.run();
    }
    for c in std::env::var("FEUILLET_SHOT_KEYS")
        .unwrap_or_default()
        .chars()
    {
        if let Some(key) = Key::from_name(&c.to_string()) {
            h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, key);
            h.run();
        }
    }
    match h.render() {
        Ok(img) => img
            .save(&path)
            .unwrap_or_else(|e| eprintln!("cannot save {path}: {e}")),
        Err(e) => eprintln!("cannot render: {e}"),
    }
}

#[test]
fn end_on_a_wrapped_line_keeps_the_caret_on_that_line() {
    let long = "Une phrase assez longue pour être coupée en plusieurs lignes à cette largeur de fenêtre, \
                et encore un peu plus pour être sûr qu'elle passe à la ligne.";
    let mut h = Harness::builder().with_size([420.0, 400.0]).build_ui_state(
        |ui, app: &mut App| app.ui(ui),
        App::new(Document::from_blocks([(
            BlockKind::Paragraph,
            long.to_owned(),
        )])),
    );
    h.run();
    let start = screen(&h, 0, 0);
    h.key_press(Key::End);
    h.run();
    let head = h.state().view.editor.selection().head;
    let end = h.state().view.screen_pos(head).unwrap_or_default();
    assert!(
        head.offset > 0 && head.offset < long.chars().count(),
        "End should stop at the wrap"
    );
    assert!(
        (end.y - start.y).abs() < 1.0,
        "caret should stay on the first line"
    );
    assert!(end.x > start.x);
}

#[test]
fn blocks_text_and_selection_are_exposed_to_screen_readers() {
    use egui::Role;
    use egui_kittest::kittest::{NodeT as _, Queryable as _};

    let doc = Document::from_blocks([
        (BlockKind::Heading(2), "Résultats".to_owned()),
        (BlockKind::Paragraph, "La vigne a souffert.".to_owned()),
        (
            BlockKind::ListItem {
                ordered: false,
                checked: Some(true),
            },
            "Relever les sondes".to_owned(),
        ),
    ]);
    let mut h = Harness::builder()
        .with_size([800.0, 600.0])
        .build_ui_state(|ui, app: &mut App| app.ui(ui), App::new(doc));
    h.run();

    let heading = h.get_by_role(Role::Heading);
    assert_eq!(
        heading.accesskit_node().level(),
        Some(1),
        "H2 is level 1 (zero-based)"
    );
    let item = h.get_by_role(Role::ListItem);
    assert_eq!(
        item.accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::True)
    );
    h.get_by_value("La vigne a souffert.");

    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    let editor = h.get_by_label("Document");
    let selected = editor
        .accesskit_node()
        .text_selection()
        .map(|r| r.text())
        .unwrap_or_default();
    assert!(
        selected.contains("Résultats") && selected.contains("sondes"),
        "got {selected:?}"
    );
}

#[test]
fn a_note_to_self_is_typed_from_its_shortcut_and_enter_goes_on_after_it() {
    let mut h = harness(&["un"]);
    let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;
    h.key_press_modifiers(ctrl_shift, Key::N);
    h.run_steps(3);
    h.event(Event::Text("à voir".to_owned()));
    h.run_steps(3);
    h.key_press(Key::Enter);
    h.run_steps(3);
    h.event(Event::Text(".".to_owned()));
    h.run_steps(3);
    let all = texts(&h);
    assert_eq!(all.len(), 1, "Enter doesn't cut the note: {all:?}");
    let text = &all[0];
    let without =
        feuillet_core::comments::without(h.state().view.editor.doc().first()).into_owned();
    assert!(text.contains("<!-- à voir -->"), "{text}");
    assert_eq!(without.replace(' ', "").len(), 3, "{without}");
}
