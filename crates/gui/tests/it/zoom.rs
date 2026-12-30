//! The zoom: the document is shown larger or smaller, the interface stays.

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use feuillet_gui::app::App;
use feuillet_store::Prefs;

type Res = Result<(), Box<dyn std::error::Error>>;

fn key(h: &mut Harness<'_, App>, key: Key, modifiers: Modifiers) {
    h.event(Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    });
    h.run_steps(4);
}

fn open(dir: &std::path::Path) -> Harness<'static, App> {
    let prefs = dir.join("prefs.txt");
    let app = App::with_library(
        Some(dir.to_path_buf()),
        Some(dir.join("a.md")),
        Some((prefs.clone(), Prefs::load(&prefs))),
    );
    let mut h = Harness::builder()
        .with_size([1000.0, 600.0])
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    h.run_steps(4);
    h
}

fn percent(dir: &std::path::Path) -> u16 {
    Prefs::load(&dir.join("prefs.txt")).zoom.percent()
}

/// Where the caret is on the screen, as told to the input method.
fn caret(h: &Harness<'_, App>) -> Option<egui::Rect> {
    h.output().platform_output.ime.map(|i| i.cursor_rect)
}

#[test]
fn the_keys_zoom_the_document_and_not_the_interface() -> Res {
    let dir = tempfile::tempdir()?;
    std::fs::write(dir.path().join("a.md"), "un\n")?;
    let mut h = open(dir.path());
    let normal = caret(&h).ok_or("no caret")?.height();
    let settings = h.get_by_label("Zoom 100 %").rect().height();

    // Plus alone (the number pad), with Shift, and the key it is on without Shift.
    let shift = Modifiers::COMMAND | Modifiers::SHIFT;
    let mut last = 100;
    for (k, m) in [
        (Key::Plus, Modifiers::COMMAND),
        (Key::Plus, shift),
        (Key::Equals, Modifiers::COMMAND),
    ] {
        key(&mut h, k, m);
        let now = percent(dir.path());
        assert!(now > last, "{k:?} {m:?}: {now}");
        assert!(h.query_by_label(&format!("Zoom {now} %")).is_some());
        last = now;
    }
    assert!(caret(&h).ok_or("no caret")?.height() > normal);
    assert_eq!(h.ctx.zoom_factor(), 1.0);
    let label = format!("Zoom {last} %");
    assert_eq!(h.get_by_label(&label).rect().height(), settings);

    // The next start has it; the button goes back, and the text keeps the keyboard.
    let mut h = open(dir.path());
    h.get_by_label(&label).click();
    h.run_steps(4);
    assert_eq!(percent(dir.path()), 100);
    assert_eq!(caret(&h).ok_or("no caret")?.height(), normal);
    h.event(Event::Text("Et ".to_owned()));
    h.run_steps(3);
    assert_eq!(h.state().view.editor.doc().first().text, "Et un");

    key(&mut h, Key::Minus, Modifiers::COMMAND);
    assert!(percent(dir.path()) < 100);
    assert!(caret(&h).ok_or("no caret")?.height() < normal);
    key(&mut h, Key::Num0, Modifiers::COMMAND);
    assert_eq!(percent(dir.path()), 100);

    // It stops at each end.
    for (k, up) in [(Key::Minus, false), (Key::Plus, true)] {
        for _ in 0..20 {
            key(&mut h, k, Modifiers::COMMAND);
        }
        let end = percent(dir.path());
        key(&mut h, k, Modifiers::COMMAND);
        assert_eq!(percent(dir.path()), end);
        assert_eq!(end > 100, up);
    }
    Ok(())
}

#[test]
fn what_is_read_stays_in_place() -> Res {
    let dir = tempfile::tempdir()?;
    let text: String = (0..200).map(|i| format!("Paragraphe {i}\n\n")).collect();
    std::fs::write(dir.path().join("a.md"), text)?;
    let mut h = open(dir.path());
    // The caret in view, far down the document.
    for _ in 0..80 {
        key(&mut h, Key::ArrowDown, Modifiers::NONE);
    }
    let before = caret(&h).ok_or("no caret")?.center().y;
    assert!(h.state().view.scroll() > 600.0);
    for k in [Key::Plus, Key::Plus, Key::Minus, Key::Minus, Key::Minus] {
        key(&mut h, k, Modifiers::COMMAND);
        let now = caret(&h).ok_or("no caret")?.center().y;
        assert!((now - before).abs() < 2.0, "{k:?}: {before} -> {now}");
    }
    key(&mut h, Key::Num0, Modifiers::COMMAND);

    // The caret out of view: the text at the top stays.
    let at = h.state().view.scroll() / 2.0;
    h.state_mut().view.scroll_to(at);
    h.run_steps(4);
    key(&mut h, Key::Plus, Modifiers::COMMAND);
    key(&mut h, Key::Plus, Modifiers::COMMAND);
    // The same place whatever the zoom, but for the margins.
    let now = h.state().view.scroll();
    assert!((now - at).abs() < 20.0, "{at} -> {now}");
    Ok(())
}
