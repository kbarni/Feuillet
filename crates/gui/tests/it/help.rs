//! The round buttons at the bottom of the sidebar: the palette, the settings, the manual and the window about
//! the program, with its check for a newer version.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use feuillet_gui::app::App;
use feuillet_gui::commands::Command;
use feuillet_gui::update::CheckError;
use feuillet_store::Prefs;

type Res = Result<(), Box<dyn std::error::Error>>;

fn open(dir: &std::path::Path) -> Result<Harness<'static, App>, std::io::Error> {
    let notes = dir.join("notes");
    std::fs::create_dir_all(&notes)?;
    std::fs::write(notes.join("a.md"), "un\n")?;
    let path = dir.join("prefs.txt");
    let prefs = Prefs::load(&path);
    let prefs = (path, prefs);
    let mut app = App::with_library(Some(notes.clone()), Some(notes.join("a.md")), Some(prefs));
    app.set_manual(dir.join("Feuillet manual"));
    let mut h = Harness::builder()
        .with_size([1000.0, 700.0])
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    h.run_steps(3);
    Ok(h)
}

fn click(h: &mut Harness<'_, App>, cmd: Command) {
    // The status bar has a button for the settings too, before it or after it.
    let left = h
        .get_all_by_label(cmd.name())
        .min_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
    if let Some(b) = left {
        b.click();
    }
    h.run_steps(3);
}

fn escape(h: &mut Harness<'_, App>) {
    h.event(Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(3);
}

#[test]
fn help_opens_the_manual_and_the_users_folder_is_still_the_one_remembered() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = open(dir.path())?;
    click(&mut h, Command::Help);
    let manual = dir.path().join("Feuillet manual");
    assert_eq!(h.state().path(), Some(&*manual.join("Feuillet manual.md")));
    let kept = std::fs::read_to_string(dir.path().join("prefs.txt"))?;
    assert!(
        kept.contains("notes") && !kept.contains("Feuillet manual"),
        "{kept}"
    );
    Ok(())
}

#[test]
fn each_window_opens_from_its_button_and_escape_gives_the_text_the_keyboard_back() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = open(dir.path())?;
    for (cmd, shown) in [
        (Command::About, env!("CARGO_PKG_VERSION")),
        (Command::Settings, "Language of the interface"),
    ] {
        click(&mut h, cmd);
        assert!(h.query_by_label_contains(shown).is_some(), "{cmd:?}");
        escape(&mut h);
        assert!(h.query_by_label_contains(shown).is_none(), "{cmd:?}");
        h.event(Event::Text("x".to_owned()));
        h.run_steps(3);
    }
    let text = &h.state().view.editor.doc().first().text;
    assert_eq!(text.matches('x').count(), 2, "{text}");
    Ok(())
}

/// The app with an answer of GitHub's ready, and how many times it was asked.
fn with_updates(
    dir: &std::path::Path,
    off: bool,
    answer: Result<String, CheckError>,
) -> Result<(Harness<'static, App>, Arc<AtomicUsize>), std::io::Error> {
    let prefs = Prefs {
        updates_off: off,
        ..Prefs::default()
    };
    prefs.save(&dir.join("prefs.txt"))?;
    let mut h = open(dir)?;
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    h.state_mut().set_updates(Arc::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
        answer.clone()
    }));
    let ctx = h.ctx.clone();
    h.state_mut().check_updates_at_start(&ctx);
    Ok((h, asked))
}

/// Runs frames until `text` is shown: the answer comes from a thread.
fn wait_for(h: &mut Harness<'_, App>, text: &str) -> bool {
    (0..200).any(|_| {
        h.run_steps(1);
        let shown = h.query_all_by_label_contains(text).next().is_some();
        if !shown {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        shown
    })
}

#[test]
fn a_newer_version_is_shown_at_start_and_the_text_keeps_the_keyboard() -> Res {
    let dir = tempfile::tempdir()?;
    let answer = r#"{"tag_name":"v999.0.0"}"#.to_owned();
    let (mut h, _) = with_updates(dir.path(), false, Ok(answer))?;
    assert!(wait_for(&mut h, "999.0.0"));
    h.event(Event::Text("x".to_owned()));
    h.run_steps(3);
    assert!(h.state().view.editor.doc().first().text.contains('x'));
    Ok(())
}

#[test]
fn turned_off_nothing_is_asked_until_the_user_asks_and_a_failure_is_said() -> Res {
    let dir = tempfile::tempdir()?;
    let (mut h, asked) = with_updates(dir.path(), true, Err(CheckError::RateLimited))?;
    h.run_steps(5);
    assert_eq!(asked.load(Ordering::SeqCst), 0);
    click(&mut h, Command::About);
    h.get_by_label(Command::CheckUpdates.name()).click();
    assert!(wait_for(&mut h, "Try again later"));
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    Ok(())
}

#[test]
fn the_check_at_startup_is_on_until_the_settings_turn_it_off() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = open(dir.path())?;
    click(&mut h, Command::Settings);
    h.get_by_label("Check for updates at startup").click();
    h.run_steps(3);
    assert!(!Prefs::default().updates_off);
    assert!(Prefs::load(&dir.path().join("prefs.txt")).updates_off);
    Ok(())
}
