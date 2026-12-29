//! The sidebar's tabs: the folder, the outline with the links below, the properties.

use super::*;
use feuillet_core::i18n::Language;

const DOC: &str = "# Un\n\ntexte\n\n## Deux\n\nfin\n";

fn wide() -> Result<Bench, Box<dyn Error>> {
    let files = [("a.md", DOC), ("Projets/b.md", "texte, voir [[a#Deux]]\n")];
    let mut b = Bench::sized(&files, 110, 24)?;
    b.until(|b| b.app.is_indexed());
    Ok(b)
}

/// What the sidebar's columns show.
fn side(b: &Bench) -> String {
    let rows = b.screen();
    let cut = |l: &str| l.chars().take(28).collect::<String>() + "\n";
    rows.lines().map(cut).collect()
}

#[test]
fn the_outline_stays_beside_the_text_and_goes_to_a_heading() -> Res {
    let mut b = wide()?;
    assert!(side(&b).contains("Projets"));
    b.alt('o');
    assert!(
        side(&b).contains("• Un") || side(&b).contains("•Un"),
        "{}",
        b.screen()
    );
    b.key(KeyCode::Down);
    b.key(KeyCode::Enter);
    // The keyboard is in the text, at the heading, and the outline is still there.
    b.type_text("x");
    assert_eq!(b.text(), DOC.replace("Deux", "xDeux"));
    assert!(side(&b).contains("xDeux"), "{}", b.screen());
    // From the text, the key goes to it; from it, the key closes it.
    b.alt('o');
    b.alt('o');
    assert!(!side(&b).contains("Outline"), "{}", b.screen());
    b.type_text("y");
    assert!(b.text().contains("xyDeux"));
    Ok(())
}

#[test]
fn sections_move_from_the_outline() -> Res {
    let mut b = Bench::sized(&[("a.md", "# Un\n\n# Deux\n\nfin\n")], 110, 24)?;
    b.alt('o');
    b.press(KeyCode::Down, ALT);
    assert_eq!(b.text(), "# Deux\n\nfin\n\n# Un\n");
    // The row moved with its section.
    b.press(KeyCode::Up, ALT);
    assert_eq!(b.text(), "# Un\n\n# Deux\n\nfin\n");
    Ok(())
}

#[test]
fn the_links_to_the_document_open_from_below_the_outline() -> Res {
    let mut b = wide()?;
    b.alt('o');
    assert!(side(&b).contains("Linked from (1)"), "{}", b.screen());
    assert!(!side(&b).contains("b: "), "folded at first");
    b.alt('l');
    assert!(side(&b).contains("b: "), "{}", b.screen());
    b.key(KeyCode::Enter);
    assert_eq!(b.open(), Some(b.path("Projets/b.md").as_path()));
    assert_eq!(b.app.page.editor.selected_text(), "[[a#Deux]]");
    Ok(())
}

#[test]
fn tab_goes_round_the_tabs_and_a_click_chooses_one() -> Res {
    let mut b = wide()?;
    b.alt('e');
    b.key(KeyCode::Tab);
    assert!(side(&b).contains("Linked from"));
    b.key(KeyCode::Tab);
    assert!(side(&b).contains("Add a property"));
    b.key(KeyCode::Tab);
    assert!(side(&b).contains("Projets"));
    b.key(KeyCode::BackTab);
    assert!(side(&b).contains("Add a property"));
    let (x, y) = b.find("Outline")?;
    b.click(x, y);
    assert!(side(&b).contains("Linked from"));
    b.key(KeyCode::Esc);
    b.type_text("x");
    assert!(b.text().starts_with("# xUn"), "{}", b.text());
    Ok(())
}

#[test]
fn a_narrow_window_shows_the_sidebar_only_with_the_keyboard_in_it() -> Res {
    let mut b = Bench::new(&[("a.md", DOC)])?;
    assert!(!b.shows("Folder"));
    b.alt('o');
    assert!(b.shows("Linked from"), "{}", b.screen());
    b.key(KeyCode::Esc);
    assert!(!b.shows("Linked from"));
    b.key(KeyCode::F(9));
    assert!(b.shows("Linked from"));
    b.key(KeyCode::F(9));
    assert!(!b.shows("Linked from"));
    b.type_text("x");
    assert!(b.text().starts_with("# xUn"));
    Ok(())
}

#[test]
fn the_page_takes_the_place_of_a_hidden_sidebar_and_it_stays_hidden() -> Res {
    let mut b = wide()?;
    let state = b.dir.path().join("cache/terminal.txt");
    b.app.set_ui_state(state.clone());
    let (before, _) = b.find("texte")?;
    b.key(KeyCode::F(9));
    assert!(b.find("texte")?.0 < before);
    b.app = App::new(Some(b.root.clone()), Some(&b.path("a.md")), None, None);
    b.app.set_ui_state(state);
    b.draw();
    assert!(!b.shows("Projets"), "{}", b.screen());
    Ok(())
}

#[test]
fn renaming_from_another_tab_is_about_the_open_document() -> Res {
    let mut b = wide()?;
    b.alt('e');
    b.key(KeyCode::Home);
    b.key(KeyCode::Down);
    b.alt('o');
    b.key(KeyCode::F(2));
    b.ctrl('u');
    b.type_text("Zoé");
    b.key(KeyCode::Enter);
    assert_eq!(b.open(), Some(b.path("Zoé.md").as_path()));
    assert!(b.path("Projets/b.md").exists());
    Ok(())
}

#[test]
fn a_search_from_a_folder_row_stays_in_it() -> Res {
    let mut b = wide()?;
    b.alt('e');
    b.key(KeyCode::Home);
    b.alt('f');
    b.type_text("texte");
    b.until(|b| b.shows("documents: 1"));
    b.key(KeyCode::Esc);
    b.key(KeyCode::Esc);
    b.alt('f');
    b.type_text("texte");
    b.until(|b| b.shows("documents: 2"));
    Ok(())
}

#[test]
fn a_hidden_sidebar_says_how_to_have_it_back_and_comes_with_a_click() -> Res {
    for (w, beside) in [(110, true), (80, false)] {
        let mut b = Bench::sized(&[("a.md", DOC)], w, 24)?;
        if beside {
            assert!(!b.shows("F9 sidebar"));
            let (x, y) = b.find("‹")?;
            b.click(x, y);
        }
        assert!(
            !b.shows("Folder") && b.shows("F9 sidebar"),
            "{}",
            b.screen()
        );
        let (x, y) = b.find("›")?;
        b.click(x, y);
        assert!(
            b.shows("Folder") && !b.shows("F9 sidebar"),
            "{}",
            b.screen()
        );
        assert_eq!(b.text(), DOC);
    }
    Ok(())
}

/// The language is the whole process's, so this test runs again in a process of its own.
#[test]
fn the_interface_changes_language_from_the_settings() -> Res {
    const ALONE: &str = "FEUILLET_TEST_ALONE";
    if std::env::var_os(ALONE).is_none() {
        let name = "panel::the_interface_changes_language_from_the_settings";
        let run = std::process::Command::new(std::env::current_exe()?)
            .args(["--exact", name])
            .env(ALONE, "1")
            .output()?;
        let said = String::from_utf8_lossy(&run.stdout);
        assert!(run.status.success() && said.contains("1 passed"), "{said}");
        return Ok(());
    }
    let mut b = Bench::sized(&[("a.md", "un\n")], 110, 24)?;
    let to_language = |b: &mut Bench| (0..11).for_each(|_| b.key(KeyCode::Down));
    b.command("Settings…");
    to_language(&mut b);
    // From the system's language to English, then to each of the others.
    b.key(KeyCode::Enter);
    for language in Language::ALL.into_iter().skip(1) {
        b.key(KeyCode::Enter);
        let settings = language.translation("Settings").ok_or("no translation")?;
        assert!(b.shows(settings), "{language:?}: {}", b.screen());
        assert!(b.shows(language.name()), "{language:?}: {}", b.screen());
        b.key(KeyCode::Esc);
        // Every tab's name has room at the top of the sidebar.
        for tab in ["Folder", "Outline", "Properties"] {
            let tab = language.translation(tab).ok_or("no translation")?;
            let first = b.screen().lines().next().unwrap_or_default().to_owned();
            let side = first.split('│').next().unwrap_or_default();
            assert!(side.contains(tab), "{language:?}: {tab} is cut in {side:?}");
        }
        b.command(language.translation("Settings…").ok_or("no translation")?);
        to_language(&mut b);
    }
    // After the last one, the system's again.
    b.key(KeyCode::Enter);
    assert!(b.shows("Settings"), "{}", b.screen());
    Ok(())
}
