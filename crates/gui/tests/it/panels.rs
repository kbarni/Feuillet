//! The sidebar: one tab at a time, opened and closed by its shortcut or its button, from the keyboard and
//! without losing what the other parts of the app need from a hidden panel.

use std::fs;

use egui::accesskit::Role;
use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use feuillet_gui::app::App;

type Res = Result<(), Box<dyn std::error::Error>>;
type H = Harness<'static, App>;

const SHIFTED: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::COMMAND
};

fn folder() -> Result<tempfile::TempDir, std::io::Error> {
    let dir = tempfile::tempdir()?;
    fs::write(dir.path().join("a.md"), "# Un\n\nLe mot vigne.\n")?;
    fs::create_dir(dir.path().join("Projets"))?;
    fs::write(dir.path().join("Projets/b.md"), "Une vigne, voir [[a]].\n")?;
    Ok(dir)
}

fn open(dir: &tempfile::TempDir, state: Option<&str>) -> H {
    let root = dir.path().to_path_buf();
    let mut app = App::with_library(Some(root.clone()), Some(root.join("a.md")), None);
    if let Some(name) = state {
        app.set_ui_state(root.join(name));
    }
    let mut h = Harness::builder()
        .with_size([1100.0, 700.0])
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    h.run_steps(3);
    h
}

fn key(h: &mut H, key: Key, modifiers: Modifiers) {
    h.event(Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    });
    h.run_steps(3);
}

fn type_str(h: &mut H, s: &str) {
    h.event(Event::Text(s.to_owned()));
    h.run_steps(3);
}

/// The tab on screen.
fn tab(h: &H) -> Option<String> {
    h.query_all_by_role(Role::Tab)
        .find(|n| n.accesskit_node().is_selected() == Some(true))
        .and_then(|n| n.accesskit_node().label())
}

fn wait(h: &mut H, label: &str) -> Result<(), String> {
    for _ in 0..2000 {
        h.run_steps(1);
        if h.query_by_label(label).is_some() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    Err(format!("no “{label}”"))
}

fn first_heading(h: &H) -> String {
    h.state().view.editor.doc().blocks()[0].text.clone()
}

#[test]
fn a_shortcut_opens_its_tab_and_pressed_there_again_gives_the_text_back() -> Res {
    let dir = folder()?;
    let mut h = open(&dir, None);
    assert_eq!(tab(&h).as_deref(), Some("Folder"));
    for (k, name) in [
        (Key::O, "Outline"),
        (Key::F, "Search"),
        (Key::I, "Properties"),
        (Key::E, "Folder"),
        (Key::L, "Outline"),
    ] {
        key(&mut h, k, SHIFTED);
        assert_eq!(tab(&h).as_deref(), Some(name));
        key(&mut h, k, SHIFTED);
        assert_eq!(tab(&h), None, "{name} closes");
        let before = first_heading(&h).chars().count();
        type_str(&mut h, "é");
        assert_eq!(
            first_heading(&h).chars().count(),
            before + 1,
            "after {name}"
        );
    }
    Ok(())
}

#[test]
fn from_the_text_a_shortcut_goes_to_the_open_tab() -> Res {
    let dir = folder()?;
    let mut h = open(&dir, None);
    key(&mut h, Key::O, SHIFTED);
    key(&mut h, Key::Escape, Modifiers::NONE);
    type_str(&mut h, "x");
    assert_eq!(first_heading(&h), "xUn");
    key(&mut h, Key::O, SHIFTED);
    assert_eq!(tab(&h).as_deref(), Some("Outline"), "it stays open");
    type_str(&mut h, "y");
    assert_eq!(first_heading(&h), "xUn", "the keyboard is in the outline");
    // Hiding the sidebar works from anywhere.
    key(&mut h, Key::F9, Modifiers::NONE);
    assert_eq!(tab(&h), None);
    type_str(&mut h, "y");
    assert_eq!(first_heading(&h), "xyUn");
    Ok(())
}

#[test]
fn a_click_on_the_open_tab_hides_the_panel_and_the_tabs_stay() -> Res {
    let dir = folder()?;
    let mut h = open(&dir, None);
    let click = |h: &mut H, name: &str| {
        h.get_by_role_and_label(Role::Tab, name).click();
        h.run_steps(3);
    };
    click(&mut h, "Properties");
    assert_eq!(tab(&h).as_deref(), Some("Properties"));
    click(&mut h, "Properties");
    assert_eq!(tab(&h), None);
    assert_eq!(h.query_all_by_role(Role::Tab).count(), 4);
    Ok(())
}

#[test]
fn an_empty_panel_leaves_the_keyboard_on_its_tab_not_in_the_text() -> Res {
    let dir = folder()?;
    fs::write(dir.path().join("a.md"), "Sans titre.\n")?;
    let mut h = open(&dir, None);
    key(&mut h, Key::O, SHIFTED);
    let node = h.get_by_role_and_label(Role::Tab, "Outline");
    assert!(node.accesskit_node().is_focused());
    // A heading that appears later doesn't take the keyboard from the text.
    key(&mut h, Key::Escape, Modifiers::NONE);
    type_str(&mut h, "# ");
    type_str(&mut h, "Un");
    type_str(&mut h, " titre");
    let text = first_heading(&h);
    assert!(text.contains("Un titre"), "{text}");
    Ok(())
}

#[test]
fn the_palette_lists_new_documents_while_the_folder_is_hidden() -> Res {
    let dir = folder()?;
    let state = dir.path().join("state.txt");
    fs::write(&state, "sidebar=closed\n")?;
    let mut h = open(&dir, Some("state.txt"));
    assert_eq!(tab(&h), None);
    let new = dir.path().join("Projets/zythum.md");
    fs::write(&new, "Orge.\n")?;
    // Until the folder is read again.
    h.run_steps(60);
    key(&mut h, Key::P, Modifiers::COMMAND);
    type_str(&mut h, "zythum");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(h.state().path(), Some(new.as_path()));
    Ok(())
}

#[test]
fn a_row_of_the_hidden_folder_is_not_what_rename_acts_on() -> Res {
    let dir = folder()?;
    let mut h = open(&dir, None);
    h.get_by_label("b").focus();
    h.run_steps(3);
    key(&mut h, Key::O, SHIFTED);
    key(&mut h, Key::F2, Modifiers::NONE);
    let named = |n: &str| h.query_all_by_value(n).count();
    assert!(
        named("a") > 0 && named("b") == 0,
        "the open document's name"
    );
    Ok(())
}

#[test]
fn the_sidebar_comes_back_as_it_was() -> Res {
    let dir = folder()?;
    let mut h = open(&dir, Some("cache/window.txt"));
    key(&mut h, Key::L, SHIFTED);
    let edge = |h: &H| h.state().sidebar_width();
    let from = edge(&h);
    // Drag its edge.
    let strip = h.get_by_role_and_label(Role::Tab, "Outline").rect().right() + 3.0;
    let grip = egui::pos2(strip + from - 2.0, 300.0);
    h.hover_at(grip);
    h.run_steps(2);
    h.drag_at(grip);
    h.run_steps(2);
    h.hover_at(grip + egui::vec2(70.0, 0.0));
    h.run_steps(2);
    h.drop_at(grip + egui::vec2(70.0, 0.0));
    h.run_steps(3);
    let wide = edge(&h);
    assert!(wide > from + 40.0, "{from} -> {wide}");
    drop(h);

    let mut h = open(&dir, Some("cache/window.txt"));
    assert_eq!(tab(&h).as_deref(), Some("Outline"));
    assert!((edge(&h) - wide).abs() < 2.0, "{wide} -> {}", edge(&h));
    wait(&mut h, "Linked from (1)")?;
    assert!(h.query_by_label_contains("Une vigne").is_some(), "unfolded");
    // The state is not among the documents, nor in them.
    assert_eq!(
        fs::read_to_string(dir.path().join("a.md"))?,
        "# Un\n\nLe mot vigne.\n"
    );
    Ok(())
}

#[test]
fn a_sidebar_hidden_the_first_time_stays_hidden() -> Res {
    let dir = folder()?;
    let mut h = open(&dir, Some("cache/window.txt"));
    assert_eq!(tab(&h).as_deref(), Some("Folder"));
    key(&mut h, Key::F9, Modifiers::NONE);
    drop(h);
    assert_eq!(tab(&open(&dir, Some("cache/window.txt"))), None);
    Ok(())
}

#[test]
fn searching_from_a_folder_row_stays_in_that_folder() -> Res {
    let dir = folder()?;
    let mut h = open(&dir, None);
    h.get_by_label("Projets").focus();
    h.run_steps(3);
    key(&mut h, Key::F, SHIFTED);
    type_str(&mut h, "vigne");
    wait(&mut h, "1 matches, 1 documents")?;
    h.get_by_label("Search everywhere").click();
    wait(&mut h, "2 matches, 2 documents")?;
    Ok(())
}

#[test]
fn an_outline_heading_shows_the_page_in_place_of_the_history() -> Res {
    let dir = folder()?;
    let mut h = open(&dir, None);
    key(&mut h, Key::Y, SHIFTED);
    assert!(h.query_by_label("Version history").is_some());
    key(&mut h, Key::O, SHIFTED);
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert!(h.query_by_label("Version history").is_none());
    type_str(&mut h, "x");
    assert_eq!(first_heading(&h), "xUn");
    Ok(())
}
