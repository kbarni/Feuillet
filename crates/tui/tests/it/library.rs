use super::*;

use feuillet_store::session::Status;

#[test]
fn a_document_changed_elsewhere_is_never_overwritten_without_asking() -> Res {
    let mut b = Bench::new(&[("a.md", "moi\n")])?;
    b.type_text("X");
    std::fs::write(b.path("a.md"), "un autre texte\n")?;
    b.wait(30.0);
    assert_eq!(b.app.status(), Some(Status::Conflict));
    assert_eq!(b.file("a.md"), "un autre texte\n");
    assert!(b.shows("Keep my version"), "{}", b.screen());
    // Typing goes on when the question comes: it answers nothing by itself.
    b.type_text(" ab\n");
    assert_eq!(b.file("a.md"), "un autre texte\n");
    assert_eq!(b.text(), "Xmoi\n");
    // Saving asks again.
    b.ctrl('s');
    b.wait(1.0);
    b.key(KeyCode::Down);
    b.key(KeyCode::Enter);
    b.wait(30.0);
    assert_eq!(b.file("a.md"), "Xmoi\n");
    Ok(())
}

#[test]
fn quitting_saves_and_stays_when_it_cannot() -> Res {
    let mut b = Bench::new(&[("a.md", "moi\n")])?;
    b.type_text("X");
    b.ctrl('q');
    assert!(b.app.wants_to_quit());
    assert_eq!(b.file("a.md"), "Xmoi\n");

    let mut b = Bench::new(&[("a.md", "moi\n")])?;
    b.type_text("X");
    std::fs::write(b.path("a.md"), "un autre texte\n")?;
    b.ctrl('q');
    assert!(!b.app.wants_to_quit(), "{}", b.screen());
    b.key(KeyCode::Esc);
    assert!(!b.app.wants_to_quit());
    Ok(())
}

#[test]
fn another_document_is_opened_from_the_palette_and_go_back_returns() -> Res {
    let mut b = Bench::new(&[("a.md", "un\n\ndeux\n"), ("sous/Été.md", "chaud\n")])?;
    b.key(KeyCode::Down);
    b.type_text("X");
    b.ctrl('p');
    b.type_text("ete");
    b.key(KeyCode::Enter);
    assert_eq!(b.open(), Some(b.path("sous/Été.md").as_path()));
    assert_eq!(b.file("a.md"), "un\n\nXdeux\n");
    b.press(KeyCode::Left, ALT);
    assert_eq!(b.open(), Some(b.path("a.md").as_path()));
    b.type_text("Y");
    assert_eq!(b.text(), "un\n\nXYdeux\n");
    Ok(())
}

#[test]
fn the_library_is_browsed_by_keyboard() -> Res {
    let mut b = Bench::new(&[("a.md", "un\n"), ("sous/b.md", "deux\n")])?;
    assert!(
        !b.shows("sous"),
        "hidden on a narrow window:\n{}",
        b.screen()
    );
    b.alt('e');
    b.key(KeyCode::Home);
    while !b.app.page.editor.doc().blocks()[0].text.contains("deux") {
        let (_, y) = b.find("sous")?;
        let at = b.cursor().y;
        // Into the folder, whichever side of the documents it is on.
        b.key(if at < y + 1 {
            KeyCode::Down
        } else {
            KeyCode::Enter
        });
        assert!(b.now < 2.0, "{}", b.screen());
    }
    b.type_text("X");
    assert_eq!(b.text(), "Xdeux\n");
    Ok(())
}

#[test]
fn a_link_is_completed_followed_and_its_document_created() -> Res {
    let mut b = Bench::new(&[("a.md", ""), ("Recette.md", "# Pain\n\nfarine\n")])?;
    b.until(|b| b.app.is_indexed());
    b.type_text("[[rec");
    assert!(b.shows("Recette"), "{}", b.screen());
    b.type_text("#");
    b.key(KeyCode::Enter);
    assert_eq!(b.text(), "[[Recette#Pain]]\n");
    b.command("Follow link");
    assert_eq!(b.open(), Some(b.path("Recette.md").as_path()));

    b.press(KeyCode::End, CTRL);
    b.type_text(" [[Nouveau");
    b.key(KeyCode::Enter);
    assert!(b.path("Nouveau.md").exists(), "{}", b.screen());
    Ok(())
}

#[test]
fn renaming_updates_the_links_when_asked() -> Res {
    let mut b = Bench::new(&[("a.md", "un\n"), ("b.md", "voir [[a]]\n")])?;
    b.until(|b| b.app.is_indexed());
    b.key(KeyCode::F(2));
    b.ctrl('u');
    b.type_text("Zoé");
    b.key(KeyCode::Enter);
    assert_eq!(b.open(), Some(b.path("Zoé.md").as_path()));
    assert!(b.shows("Update the links"), "{}", b.screen());
    b.key(KeyCode::Enter);
    assert_eq!(b.file("b.md"), "voir [[Zoé]]\n");
    Ok(())
}

#[test]
fn the_library_search_goes_to_the_match() -> Res {
    let mut b = Bench::new(&[("a.md", "un\n"), ("b.md", "x\n\nla forêt noire\n")])?;
    b.until(|b| b.app.is_indexed());
    b.alt('f');
    b.type_text("foret");
    b.until(|b| b.shows("la forêt noire"));
    b.key(KeyCode::Enter);
    assert_eq!(b.open(), Some(b.path("b.md").as_path()));
    assert_eq!(b.app.page.editor.selected_text(), "forêt");
    Ok(())
}

#[test]
fn an_earlier_version_is_shown_and_restored() -> Res {
    let mut b = Bench::new(&[("a.md", "avant\n"), ("b.md", "")])?;
    b.ctrl('a');
    b.type_text("après");
    b.command("Save now");
    let other = b.path("b.md");
    b.app.open(&other, b.now);
    let first = b.path("a.md");
    b.app.open(&first, b.now);
    b.alt('y');
    b.key(KeyCode::End);
    assert!(b.shows("avant"), "{}", b.screen());
    b.key(KeyCode::Enter);
    assert_eq!(b.text(), "avant\n", "{}", b.screen());
    b.ctrl('z');
    assert_eq!(b.text(), "après\n");
    Ok(())
}

#[test]
fn properties_and_settings_are_changed_from_their_lists() -> Res {
    let mut b = Bench::new(&[("a.md", "x\n")])?;
    b.alt('p');
    b.key(KeyCode::Enter);
    b.type_text("title\nMon texte\n");
    assert!(b.shows("Mon texte"), "{}", b.screen());
    b.key(KeyCode::Esc);
    assert_eq!(b.text(), "---\ntitle: Mon texte\n---\n\nx\n");
    b.alt(',');
    b.key(KeyCode::Enter);
    let kept = Prefs::load(&b.dir.path().join("prefs"));
    assert!(kept.spelling_off);
    Ok(())
}

#[test]
fn export_asks_before_replacing_a_file() -> Res {
    let mut b = Bench::new(&[("a.md", "# Titre\n"), ("a.html", "à moi")])?;
    b.command("Export as web page");
    b.key(KeyCode::Enter);
    assert!(b.shows("exists already"), "{}", b.screen());
    b.key(KeyCode::Enter);
    assert_eq!(b.file("a.html"), "à moi");
    b.command("Export as web page");
    b.key(KeyCode::Enter);
    b.key(KeyCode::Up);
    b.key(KeyCode::Enter);
    assert!(b.file("a.html").contains("Titre"), "{}", b.screen());
    Ok(())
}

#[test]
fn a_document_goes_to_the_trash_and_nothing_is_left_open() -> Res {
    let mut b = Bench::new(&[("a.md", "un\n"), ("b.md", "deux\n")])?;
    // Without a trash the file stays.
    b.command("Move the document to the trash");
    assert!(b.path("a.md").exists());
    assert!(b.open().is_some());
    b.app.trash = |p| std::fs::remove_file(p);
    b.type_text("X");
    b.command("Move the document to the trash");
    assert!(!b.path("a.md").exists(), "{}", b.screen());
    assert!(b.open().is_none());
    b.wait(30.0);
    assert!(!b.path("a.md").exists(), "saved again");
    Ok(())
}

#[test]
fn an_export_takes_no_picture_from_outside_the_library() -> Res {
    let mut b = Bench::new(&[(
        "a.md",
        "![x](../secret.png)\n\n![y](https://example.org/y.png)\n",
    )])?;
    std::fs::write(b.dir.path().join("secret.png"), b"SECRET")?;
    b.command("Export as web page");
    b.key(KeyCode::Enter);
    assert!(b.path("a.html").exists(), "{}", b.screen());
    let said = b.app.notice().unwrap_or_default().to_owned();
    assert!(said.contains("(2)"), "both are said to be missing: {said}");
    // Pictures go into the page as base64.
    assert!(!b.file("a.html").contains("U0VDUkVU"));
    Ok(())
}

#[test]
fn the_library_search_can_be_exact_and_for_whole_words() -> Res {
    let mut b = Bench::new(&[("a.md", ""), ("b.md", "Forêts\n"), ("c.md", "une forêt\n")])?;
    b.until(|b| b.app.is_indexed());
    b.alt('f');
    b.type_text("foret");
    b.until(|b| b.shows("Forêts") && b.shows("une forêt"));
    b.alt('w');
    b.until(|b| !b.shows("Forêts"));
    assert!(b.shows("une forêt"), "{}", b.screen());
    b.alt('c');
    b.until(|b| !b.shows("une forêt"));
    // The options changed the search, not the text looked for.
    assert!(b.shows("> foret"), "{}", b.screen());
    b.alt('c');
    b.until(|b| b.shows("une forêt"));
    Ok(())
}

#[test]
fn changes_made_elsewhere_are_merged_or_compared() -> Res {
    let mut b = Bench::sized(&[("a.md", "un\n\ndeux\n")], 100, 24)?;
    b.type_text("X");
    std::fs::write(b.path("a.md"), "un\n\ndeux là\n")?;
    b.wait(2.0);
    b.wait(2.0);
    assert_eq!(b.file("a.md"), "Xun\n\ndeux là\n");
    assert!(b.shows("merged with the changes"), "{}", b.screen());
    b.wait(20.0);
    assert!(!b.shows("merged with the changes"));

    // The same paragraph on both sides: what differs is shown with the question.
    b.type_text("Y");
    std::fs::write(b.path("a.md"), "Xun ailleurs\n\ndeux là\n")?;
    b.wait(2.0);
    assert!(
        b.shows("Keep my version") && b.shows("ailleurs"),
        "{}",
        b.screen()
    );
    assert!(b.shows("Struck out: only on disk"));
    Ok(())
}

#[test]
fn a_document_moves_to_a_new_folder_with_its_pictures_and_links() -> Res {
    let mut b = Bench::new(&[
        ("a.md", "![](attachments/p.png)\n"),
        ("attachments/p.png", "png"),
        ("b.md", "[ici](a.md)\n"),
    ])?;
    b.until(|b| b.app.is_indexed());
    b.command("to another folder");
    assert!(b.path("a.md").exists());
    b.type_text("Projets");
    assert!(b.shows("new folder"), "{}", b.screen());
    b.key(KeyCode::Enter);
    assert_eq!(b.open(), Some(b.path("Projets/a.md").as_path()));
    assert!(!b.path("a.md").exists());
    assert_eq!(b.file("Projets/a.md"), "![](../attachments/p.png)\n");
    assert!(b.shows("Update the links"), "{}", b.screen());
    b.key(KeyCode::Enter);
    assert_eq!(b.file("b.md"), "[ici](Projets/a.md)\n");
    b.wait(5.0);
    assert_eq!(b.text(), "![](../attachments/p.png)\n");
    Ok(())
}

#[test]
fn a_folder_is_renamed_then_trashed_after_asking() -> Res {
    let mut b = Bench::new(&[("A/a.md", "un\n"), ("b.md", "deux\n")])?;
    let inside = b.path("A/a.md");
    b.app.open(&inside, b.now);
    b.app.trash = |p| std::fs::remove_dir_all(p);
    b.alt('e');
    b.key(KeyCode::Home);
    b.key(KeyCode::F(2));
    b.ctrl('u');
    b.type_text("B\n");
    assert_eq!(b.open(), Some(b.path("B/a.md").as_path()), "{}", b.screen());
    // The folder's row still has the keyboard.
    b.key(KeyCode::Delete);
    assert!(b.shows("Documents in it: 1"), "{}", b.screen());
    // Enter alone keeps it.
    b.key(KeyCode::Enter);
    assert!(b.path("B/a.md").exists());
    b.key(KeyCode::Delete);
    b.key(KeyCode::Up);
    b.key(KeyCode::Enter);
    assert!(!b.path("B").exists(), "{}", b.screen());
    assert!(b.open().is_none() && b.path("b.md").exists());
    Ok(())
}

#[test]
fn the_manual_opens_from_f1_and_the_users_folder_is_in_the_palette() -> Res {
    let mut b = Bench::new(&[("a.md", "un\n")])?;
    let manual = std::fs::canonicalize(b.dir.path())?.join("Feuillet manual");
    b.app.manual = Some(manual.clone());
    b.key(KeyCode::F(1));
    assert_eq!(b.open(), Some(manual.join("Feuillet manual.md").as_path()));
    assert!(b.shows("your copy of the manual"), "{}", b.screen());
    // Back to the user's folder.
    b.ctrl('p');
    b.type_text("lib");
    let screen = b.screen();
    let row = screen
        .lines()
        .position(|l| l.contains(" lib ") && l.contains("library"));
    let row = row.ok_or_else(|| format!("no folder in {screen}"))?;
    b.click(20, u16::try_from(row)?);
    assert_eq!(b.open(), Some(b.path("a.md").as_path()));
    Ok(())
}

#[test]
fn a_document_is_kept_as_a_template_and_another_made_from_it() -> Res {
    let mut b = Bench::new(&[("a.md", "# {{title}}\n"), ("b.md", "deux\n")])?;
    b.command("New document from a template");
    assert!(b.shows("no template yet"), "{}", b.screen());
    b.key(KeyCode::Esc);
    b.command("Save a copy as a template");
    assert_eq!(b.file("Templates/a.md"), "# {{title}}\n");
    b.key(KeyCode::Esc);

    b.command("New document from a template");
    b.key(KeyCode::Enter);
    b.ctrl('u');
    b.type_text("b");
    b.key(KeyCode::Enter);
    assert!(b.shows("Another document has this name"), "{}", b.screen());
    b.type_text("is");
    b.key(KeyCode::Enter);
    assert_eq!(b.open(), Some(b.path("bis.md").as_path()));
    assert_eq!(b.file("bis.md"), "# bis\n");
    assert_eq!(b.file("b.md"), "deux\n");
    Ok(())
}
