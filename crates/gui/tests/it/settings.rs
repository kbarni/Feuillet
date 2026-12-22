//! The settings window, from the keyboard: the theme applies at once and is kept.

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use feuillet_gui::app::App;
use feuillet_store::{Prefs, Theme};

type Res = Result<(), Box<dyn std::error::Error>>;

fn key(h: &mut Harness<'_, App>, key: Key, modifiers: Modifiers) {
    h.event(Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    });
    h.run_steps(3);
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
    let ctx = h.ctx.clone();
    h.state().apply_theme(&ctx);
    h.run_steps(3);
    h
}

#[test]
fn the_theme_chosen_applies_at_once_and_is_kept() -> Res {
    let dir = tempfile::tempdir()?;
    std::fs::write(dir.path().join("a.md"), "un\n")?;
    let mut h = open(dir.path());
    // Whatever the system is, choose the other one.
    let was_dark = h.ctx.theme() == egui::Theme::Dark;
    let (theme, downs) = if was_dark {
        (Theme::Light, 1)
    } else {
        (Theme::Dark, 2)
    };
    key(&mut h, Key::Comma, Modifiers::COMMAND);
    for _ in 0..downs {
        key(&mut h, Key::ArrowDown, Modifiers::NONE);
    }
    key(&mut h, Key::Space, Modifiers::NONE);
    assert_ne!(h.ctx.theme() == egui::Theme::Dark, was_dark);
    assert_eq!(Prefs::load(&dir.path().join("prefs.txt")).theme, theme);

    // Escape closes the window and typing goes to the text again.
    assert!(h.query_by_label("Same as the system").is_some());
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert!(h.query_by_label("Same as the system").is_none());
    h.event(Event::Text("Et ".to_owned()));
    h.run_steps(3);
    assert_eq!(h.state().view.editor.doc().first().text, "Et un");

    // The next start has it too.
    let h = open(dir.path());
    assert_ne!(h.ctx.theme() == egui::Theme::Dark, was_dark);
    Ok(())
}

#[test]
fn the_button_in_the_status_bar_opens_the_settings() -> Res {
    let dir = tempfile::tempdir()?;
    std::fs::write(dir.path().join("a.md"), "un\n")?;
    let mut h = open(dir.path());
    h.get_by_label("Settings…").click();
    h.run_steps(3);
    assert!(h.query_by_label("Dark").is_some());
    Ok(())
}
