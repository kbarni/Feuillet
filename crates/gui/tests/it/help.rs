//! The round buttons at the bottom of the sidebar: the palette, the settings, the manual and the window about
//! the program.

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use feuillet_gui::app::App;
use feuillet_gui::commands::Command;
use feuillet_store::Prefs;

type Res = Result<(), Box<dyn std::error::Error>>;

fn open(dir: &std::path::Path) -> Result<Harness<'static, App>, std::io::Error> {
    let notes = dir.join("notes");
    std::fs::create_dir_all(&notes)?;
    std::fs::write(notes.join("a.md"), "un\n")?;
    let prefs = (dir.join("prefs.txt"), Prefs::default());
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
