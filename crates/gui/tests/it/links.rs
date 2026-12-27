//! Links between documents: completion while typing, following them and coming back, backlinks, copying a
//! link to a block, and searching the library. All from the keyboard, on real files.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, OutputCommand};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use feuillet_core::{Mark, Pos, Selection};
use feuillet_gui::app::App;

type Res = Result<(), Box<dyn std::error::Error>>;
type H = Harness<'static, App>;

const CALIB: &str = "# Méthode\n\nTexte.\n\n## Étalonnage du capteur\n\n- un point ^pt-1\n";

/// A library with these files, the first one open and the library indexed.
fn library(files: &[(&str, &str)]) -> Result<(tempfile::TempDir, H), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    for (path, text) in files {
        let p = dir.path().join(path);
        fs::create_dir_all(p.parent().ok_or("no parent")?)?;
        fs::write(p, text)?;
    }
    let first = files.first().map(|(p, _)| dir.path().join(p));
    let app = App::with_library(Some(dir.path().to_path_buf()), first, None);
    let mut h = Harness::builder()
        .with_size([1200.0, 600.0])
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    wait(&mut h, "the index", |h| h.state().is_indexed())?;
    Ok((dir, h))
}

/// Runs frames until `ok`: the index and the search work in threads.
fn wait(h: &mut H, what: &str, ok: impl Fn(&H) -> bool) -> Result<(), String> {
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end {
        h.run_steps(2);
        if ok(h) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    Err(format!("waited too long for {what}"))
}

fn key(h: &mut H, key: Key, modifiers: Modifiers) {
    h.event(Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    });
    h.run_steps(2);
}

fn type_str(h: &mut H, s: &str) {
    for c in s.chars() {
        h.event(Event::Text(c.to_string()));
    }
    h.run_steps(2);
}

fn caret(h: &mut H, block: usize, offset: usize) {
    let id = h.state().view.editor.doc().blocks()[block].id;
    let ed = &mut h.state_mut().view.editor;
    ed.set_selection(Selection::caret(Pos::new(id, offset)));
    h.run_steps(2);
}

/// The open document's name, and the block and offset of the caret.
fn at(h: &H) -> (String, usize, usize) {
    let app = h.state();
    let name = app.path().and_then(Path::file_stem);
    let ed = &app.view.editor;
    let head = ed.selection().head;
    (
        name.map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        ed.doc().index_of(head.block).unwrap_or(usize::MAX),
        head.offset,
    )
}

fn text(h: &H, block: usize) -> String {
    h.state().view.editor.doc().blocks()[block].text.clone()
}

#[test]
fn typing_a_link_completes_the_document_then_its_heading() -> Res {
    let (_dir, mut h) = library(&[
        ("Journal.md", "\n"),
        ("Projets/Calibration.md", CALIB),
        ("Autre.md", "x\n"),
    ])?;
    type_str(&mut h, "Voir [[calib");
    // In the sidebar and in the list.
    assert_eq!(h.query_all_by_label("Calibration").count(), 2);
    // `#` takes the highlighted document and lists its headings.
    type_str(&mut h, "#etal");
    key(&mut h, Key::Enter, Modifiers::NONE);
    let link = "[[Calibration#Étalonnage du capteur]]";
    assert_eq!(text(&h, 0), format!("Voir {link}"));
    let spans = &h.state().view.editor.doc().first().spans;
    assert!(spans.iter().any(|s| s.mark == Mark::Raw && s.start == 5));

    // Cut short by an edit, the link is completed again.
    for _ in 0..4 {
        key(&mut h, Key::Backspace, Modifiers::NONE);
    }
    type_str(&mut h, "u");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(text(&h, 0), format!("Voir {link}"));

    // Another one, chosen with the arrows; undo gives back what was typed.
    type_str(&mut h, " et [[");
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    key(&mut h, Key::Tab, Modifiers::NONE);
    let whole = text(&h, 0);
    assert!(whole.ends_with("]]") && whole.len() > link.len() + 10);
    key(&mut h, Key::Z, Modifiers::COMMAND);
    assert!(text(&h, 0).ends_with(" et [["));
    Ok(())
}

#[test]
fn the_list_of_documents_grows_back_after_a_short_one() -> Res {
    let names: Vec<String> = (0..30).map(|n| format!("Parcelle {n}.md")).collect();
    let mut files = vec![("Journal.md", "\n"), ("Vigne.md", "x\n")];
    files.extend(names.iter().map(|n| (n.as_str(), "x\n")));
    let (_dir, mut h) = library(&files)?;
    type_str(&mut h, "[[");
    let all = crate::popup_height(&h.ctx);
    type_str(&mut h, "vig");
    assert!(crate::popup_height(&h.ctx) < all);
    for _ in 0..3 {
        key(&mut h, Key::Backspace, Modifiers::NONE);
    }
    assert_eq!(text(&h, 0), "[[");
    assert_eq!(crate::popup_height(&h.ctx), all);
    Ok(())
}

#[test]
fn escape_closes_the_list_and_enter_is_a_new_line_again() -> Res {
    let (_dir, mut h) = library(&[("Journal.md", "\n"), ("Autre.md", "x\n")])?;
    type_str(&mut h, "[[Aut");
    key(&mut h, Key::Escape, Modifiers::NONE);
    type_str(&mut h, "r");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!((text(&h, 0), at(&h).1), ("[[Autr".to_owned(), 1));
    Ok(())
}

#[test]
fn a_link_to_a_new_name_creates_the_document() -> Res {
    let (dir, mut h) = library(&[("sous/Journal.md", "\n"), ("Autre.md", "x\n")])?;
    type_str(&mut h, "[[Zinc");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(text(&h, 0), "[[Zinc]]");
    assert_eq!(fs::read_to_string(dir.path().join("sous/Zinc.md"))?, "");
    assert_eq!(at(&h).0, "Journal", "the document being written stays open");
    Ok(())
}

#[test]
fn at_lists_what_can_be_referred_to() -> Res {
    let doc = "\n\n![Un cep](a.png){#fig:cep}\n\n$$\nx\n$$ {#eq:m}\n";
    let (_dir, mut h) = library(&[("Article.md", &format!("Voir.{doc}"))])?;
    key(&mut h, Key::End, Modifiers::NONE);
    type_str(&mut h, " Cf. @cep");
    assert!(h.query_by_label("Fig.\u{a0}1 — Un cep").is_some());
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(text(&h, 0), "Voir. Cf. @fig:cep");
    // Follow it, and come back.
    key(&mut h, Key::Enter, Modifiers::ALT);
    assert_eq!(at(&h).1, 1);
    key(&mut h, Key::ArrowLeft, Modifiers::ALT);
    assert_eq!(at(&h), ("Article".to_owned(), 0, 18));
    // An address is not a reference.
    type_str(&mut h, " moi@c");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(text(&h, 0), "Voir. Cf. @fig:cep moi@c");
    Ok(())
}

#[test]
fn following_a_link_and_going_back_and_forward() -> Res {
    let journal = format!(
        "{}Voir [[calibration#^pt-1|ici]].\n",
        "Ligne.\n\n".repeat(60)
    );
    let (_dir, mut h) = library(&[("Journal.md", &journal), ("Projets/Calibration.md", CALIB)])?;
    caret(&mut h, 60, 7);
    key(&mut h, Key::End, Modifiers::COMMAND);
    caret(&mut h, 60, 7);
    h.run_steps(8);
    let scroll = h.state().view.scroll();
    assert!(scroll > 100.0);
    key(&mut h, Key::Enter, Modifiers::ALT);
    assert_eq!(at(&h), ("Calibration".to_owned(), 3, 0));
    assert!(
        h.state().view.scroll() < 50.0,
        "a short document starts at its top"
    );

    key(&mut h, Key::ArrowLeft, Modifiers::ALT);
    assert_eq!(at(&h), ("Journal".to_owned(), 60, 7));
    assert!((h.state().view.scroll() - scroll).abs() < 1.0);
    key(&mut h, Key::ArrowRight, Modifiers::ALT);
    assert_eq!(at(&h).0, "Calibration");
    Ok(())
}

#[test]
fn ctrl_click_follows_and_a_plain_click_does_not() -> Res {
    let (_dir, mut h) = library(&[("a.md", "Voir [[b]] fin\n"), ("b.md", "Bonjour\n")])?;
    let id = h.state().view.editor.doc().first().id;
    let view = &h.state().view;
    let place = view.screen_pos(Pos::new(id, 5)).ok_or("not shown")? + egui::vec2(3.0, 0.0);
    let click = |h: &mut H, modifiers| {
        h.event(Event::PointerMoved(place));
        for pressed in [true, false] {
            h.event_modifiers(
                Event::PointerButton {
                    pos: place,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers,
                },
                modifiers,
            );
        }
        h.run_steps(3);
    };
    click(&mut h, Modifiers::NONE);
    assert_eq!(at(&h).0, "a");
    caret(&mut h, 0, 0);
    h.run_steps(4);
    click(&mut h, Modifiers::COMMAND);
    assert_eq!(at(&h).0, "b");
    Ok(())
}

#[test]
fn a_missing_target_looks_different_and_can_be_created() -> Res {
    let (dir, mut h) = library(&[("a.md", "Voir [[Nouveau]] et [[b]].\n"), ("b.md", "x\n")])?;
    // The same name takes another width once the document exists: it is not drawn in the same style.
    assert!(h.query_by_label("Nouveau (target missing)").is_some());
    assert!(h.query_by_label("b (target missing)").is_none());
    caret(&mut h, 0, 8);
    key(&mut h, Key::Enter, Modifiers::ALT);
    assert_eq!(at(&h).0, "a", "nothing is created without asking");
    assert!(!dir.path().join("Nouveau.md").exists());
    h.get_by_label("Create it").click();
    h.run_steps(3);
    assert_eq!(at(&h).0, "Nouveau");
    type_str(&mut h, "Bonjour");
    key(&mut h, Key::ArrowLeft, Modifiers::ALT);
    assert_eq!(at(&h), ("a".to_owned(), 0, 8));
    assert_eq!(
        fs::read_to_string(dir.path().join("Nouveau.md"))?,
        "Bonjour\n"
    );
    wait(&mut h, "the new document", |h| {
        h.query_by_label("Nouveau (target missing)").is_none()
    })?;
    Ok(())
}

#[test]
fn copying_a_link_to_a_block_names_it_in_the_file() -> Res {
    let (dir, mut h) = library(&[("Note.md", "# Titre\n\nUn point.\n\n---\n")])?;
    let copied = |h: &H| {
        h.output()
            .platform_output
            .commands
            .iter()
            .find_map(|c| match c {
                OutputCommand::CopyText(t) => Some(t.clone()),
                _ => None,
            })
    };
    let run = |h: &mut H| {
        key(h, Key::P, Modifiers::COMMAND);
        type_str(h, "Copy link to this block");
        h.event(Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        h.step();
    };
    run(&mut h);
    assert_eq!(copied(&h).as_deref(), Some("[[Note#Titre]]"));
    caret(&mut h, 1, 0);
    run(&mut h);
    let link = copied(&h).ok_or("nothing copied")?;
    let id = link
        .strip_prefix("[[Note#")
        .and_then(|l| l.strip_suffix("]]"))
        .ok_or("odd link")?;
    h.run_steps(6);
    let saved = fs::read_to_string(dir.path().join("Note.md"))?;
    assert_eq!(saved, format!("# Titre\n\nUn point. {id}\n\n---\n"));
    // A divider has no text to carry a name.
    caret(&mut h, 2, 0);
    run(&mut h);
    assert_eq!(copied(&h), None);
    h.step();
    assert!(h.state().notice().is_some());
    Ok(())
}

#[test]
fn backlinks_list_the_documents_that_link_here() -> Res {
    let (_dir, mut h) = library(&[
        ("But.md", "Le but.\n"),
        (
            "Source.md",
            "Rien.\n\nAvant, voir [[but|la cible]] après.\n",
        ),
    ])?;
    key(&mut h, Key::L, Modifiers::COMMAND | Modifiers::SHIFT);
    h.run_steps(2);
    let row = "Avant, voir la cible après.";
    assert!(h.query_by_label(row).is_some());
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!((at(&h).0, at(&h).1), ("Source".to_owned(), 1));
    assert_eq!(h.state().view.editor.selected_text(), "[[but|la cible]]");
    Ok(())
}

#[test]
fn enter_that_opens_a_document_is_not_typed_in_it() -> Res {
    let (_dir, mut h) = library(&[("a.md", "Un.\n"), ("b.md", "Deux.\n")])?;
    h.get_by_label("b").focus();
    h.run_steps(2);
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(at(&h).0, "b");
    assert_eq!(h.state().view.editor.doc().len(), 1);
    // The next one is.
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(h.state().view.editor.doc().len(), 2);
    Ok(())
}

#[test]
fn searching_the_library_from_the_keyboard() -> Res {
    let (_dir, mut h) = library(&[
        ("a.md", "Rien.\n"),
        ("b.md", "Un élève.\n\nDeux Élèves.\n"),
        ("c.md", "élève\n"),
    ])?;
    type_str(&mut h, "Un eleve non enregistré. ");
    key(&mut h, Key::F, Modifiers::COMMAND | Modifiers::SHIFT);
    type_str(&mut h, "eleve");
    wait(&mut h, "results", |h| {
        h.query_by_label("4 matches, 3 documents").is_some()
    })?;
    // Down to the results, then to the third one.
    for _ in 0..3 {
        key(&mut h, Key::ArrowDown, Modifiers::NONE);
    }
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!((at(&h).0, at(&h).1), ("b".to_owned(), 1));
    assert_eq!(h.state().view.editor.selected_text(), "Élève");

    // The shortcut goes back to the box, the query is still there.
    key(&mut h, Key::F, Modifiers::COMMAND | Modifiers::SHIFT);
    h.get_by_label("Whole words").click();
    wait(&mut h, "whole words", |h| {
        h.query_by_label("3 matches, 3 documents").is_some()
    })?;

    // Escape goes back to the text; the panel stays.
    key(&mut h, Key::Escape, Modifiers::NONE);
    type_str(&mut h, "x");
    assert_eq!(text(&h, 1), "Deux xs.");
    assert!(h.query_by_label("Whole words").is_some());
    Ok(())
}
