//! The settings window, from the keyboard: the theme applies at once and is kept.

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use feuillet_core::i18n::Language;
use feuillet_gui::app::App;
use feuillet_gui::fonts;
use feuillet_gui::theme::Colours;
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
    // The other one is in the strip on the left.
    let buttons = h.get_all_by_label("Settings…");
    let right = buttons.max_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
    right.ok_or("no button")?.click();
    h.run_steps(3);
    assert!(h.query_by_label("Dark").is_some());
    Ok(())
}

#[test]
fn french_typography_follows_the_documents_language_and_its_setting() -> Res {
    let dir = tempfile::tempdir()?;
    let prefs = dir.path().join("prefs.txt");
    std::fs::write(dir.path().join("a.md"), "---\nlang: fr\n---\n\nun\n")?;
    let type_quote = |h: &mut Harness<'_, App>| {
        h.event(Event::Text("\"".to_owned()));
        h.run_steps(3);
        h.state().view.editor.doc().first().text.clone()
    };
    let mut h = open(dir.path());
    // The app's own fonts: a sign they don't have would end the test.
    let ctx = h.ctx.clone();
    h.state_mut().apply_fonts(&ctx);
    assert_eq!(type_quote(&mut h), "«\u{a0}un");
    key(&mut h, Key::Z, Modifiers::COMMAND);
    key(&mut h, Key::Z, Modifiers::COMMAND);

    key(&mut h, Key::Comma, Modifiers::COMMAND);
    h.get_by_label("Typography").click();
    h.run_steps(3);
    h.get_by_label("Style of the quotes").click();
    h.run_steps(3);
    h.get_by_label("„…“  ‚…‘").click();
    h.run_steps(3);
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert_eq!(
        type_quote(&mut h),
        "„un",
        "the style chosen, not that of French"
    );
    key(&mut h, Key::Z, Modifiers::COMMAND);
    key(&mut h, Key::Z, Modifiers::COMMAND);
    key(&mut h, Key::Comma, Modifiers::COMMAND);
    h.get_by_label_contains("Quotes:").click();
    h.run_steps(3);
    assert!(!Prefs::load(&prefs).typography.quotes);
    assert!(Prefs::load(&prefs).typography.spaces);
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert_eq!(type_quote(&mut h), "\"un");
    Ok(())
}

#[test]
fn changing_the_fonts_lays_the_page_out_again_and_is_kept() -> Res {
    let dir = tempfile::tempdir()?;
    // The spaces French has before its punctuation, in every style.
    let text = "Voilà\u{202f}! **Où\u{202f}?** *Là\u{a0}: «\u{a0}œuf\u{a0}»*\n";
    std::fs::write(dir.path().join("a.md"), text)?;
    let mut h = open(dir.path());
    let ctx = h.ctx.clone();
    h.state_mut().apply_fonts(&ctx);
    h.run_steps(3);
    for name in [
        fonts::REGULAR,
        fonts::BOLD,
        fonts::ITALIC,
        fonts::BOLD_ITALIC,
    ] {
        let id = egui::FontId::new(16.0, egui::FontFamily::Name(name.into()));
        let all = "Éàœ«»’…–—\u{a0}\u{202f}€→";
        assert!(ctx.fonts_mut(|f| f.has_glyphs(&id, all)), "{name}");
    }
    let end = |h: &Harness<'_, App>| {
        let view = &h.state().view;
        let b = view.editor.doc().first();
        view.screen_pos(feuillet_core::Pos::new(b.id, b.text.chars().count()))
    };
    let own = end(&h);
    key(&mut h, Key::Comma, Modifiers::COMMAND);
    h.get_by_label("The system's").click();
    h.run_steps(3);
    assert_ne!(end(&h), own);
    assert!(Prefs::load(&dir.path().join("prefs.txt")).system_fonts);
    h.get_by_label_contains("Source Serif").click();
    h.run_steps(3);
    assert_eq!(end(&h), own);
    Ok(())
}

/// The colour the text `what` is painted in.
fn painted(h: &Harness<'_, App>, what: &str) -> Option<egui::Color32> {
    h.output().shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == what => {
            t.galley.job.sections.first().map(|s| s.format.color)
        }
        _ => None,
    })
}

#[test]
fn going_from_one_dark_theme_to_another_changes_the_text_already_laid_out() -> Res {
    let dir = tempfile::tempdir()?;
    std::fs::write(dir.path().join("a.md"), "un\n\ndeux\n")?;
    let mut h = open(dir.path());
    let ctx = h.ctx.clone();
    for theme in [Theme::Dark, Theme::Midnight, Theme::Cocoa] {
        h.state_mut().set_theme(theme);
        h.state().apply_theme(&ctx);
        h.run_steps(3);
        let expected = Colours::of(theme, egui::Theme::Dark).text;
        assert_eq!(painted(&h, "deux"), Some(expected), "{theme:?}");
    }
    Ok(())
}

/// The language is the whole process's, so this test runs again in a process of its own.
#[test]
fn the_language_chosen_applies_at_once_and_is_kept() -> Res {
    const ALONE: &str = "FEUILLET_TEST_ALONE";
    if std::env::var_os(ALONE).is_none() {
        let name = "settings::the_language_chosen_applies_at_once_and_is_kept";
        let run = std::process::Command::new(std::env::current_exe()?)
            .args(["--exact", name])
            .env(ALONE, "1")
            .output()?;
        let said = String::from_utf8_lossy(&run.stdout);
        assert!(run.status.success() && said.contains("1 passed"), "{said}");
        return Ok(());
    }
    let dir = tempfile::tempdir()?;
    std::fs::write(dir.path().join("a.md"), "un\n")?;
    let mut h = open(dir.path());
    key(&mut h, Key::Comma, Modifiers::COMMAND);
    h.get_by_label("Language of the interface").focus();
    h.run_steps(3);
    key(&mut h, Key::Space, Modifiers::NONE);
    h.get_by_label("Français").click();
    h.run_steps(5);
    assert!(h.query_by_label("Langue de l’interface").is_some());
    let kept = Prefs::load(&dir.path().join("prefs.txt")).interface;
    assert_eq!(kept, Some(Language::French));
    Ok(())
}
