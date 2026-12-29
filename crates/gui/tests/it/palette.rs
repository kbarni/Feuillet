//! The palette: ranking, and running commands and opening documents from the keyboard.

use std::fs;
use std::path::PathBuf;

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use feuillet_core::{BlockKind, Document, Mark, Pos, Selection, Span};
use feuillet_gui::app::App;
use feuillet_gui::commands::Command;
use feuillet_gui::palette::{Doc, Item, rank};

type Res = Result<(), Box<dyn std::error::Error>>;

fn doc(path: &str, name: &str, folder: &str) -> Doc {
    Doc {
        path: PathBuf::from(path),
        name: name.to_owned(),
        folder: folder.to_owned(),
    }
}

fn key(h: &mut Harness<'_, App>, key: Key, modifiers: Modifiers) {
    h.event(Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    });
    h.run();
}

fn type_str(h: &mut Harness<'_, App>, s: &str) {
    for c in s.chars() {
        h.event(Event::Text(c.to_string()));
    }
    h.run();
}

#[test]
fn ranking_ignores_accents_and_puts_recent_documents_first() {
    let docs = [
        doc("/l/a.md", "Événement", "Agenda"),
        doc("/l/b.md", "Budget", ""),
        doc("/l/c.md", "Courses", ""),
    ];
    assert_eq!(
        rank("evenement", &docs, &[], &[], None).first(),
        Some(&Item::Document(docs[0].clone()))
    );
    assert_eq!(
        rank("bold", &docs, &[], &[], None).first(),
        Some(&Item::Command(Command::Bold))
    );
    assert!(rank("zzzz", &docs, &[], &[], None).is_empty());

    // Nothing typed: recent documents (not the open one), then the commands; never the palette itself.
    let recent = [PathBuf::from("/l/c.md"), PathBuf::from("/l/b.md")];
    let all = rank("", &docs, &recent, &[], Some(&recent[1]));
    assert_eq!(all[0], Item::Document(docs[2].clone()));
    assert!(matches!(all[1], Item::Command(_)));
    assert!(!all.contains(&Item::Command(Command::Palette)));
}

#[test]
fn a_command_runs_on_the_selection_and_typing_returns_to_the_document() {
    let mut h = Harness::builder().with_size([900.0, 600.0]).build_ui_state(
        |ui, app: &mut App| app.ui(ui),
        App::new(Document::from_blocks([(
            BlockKind::Paragraph,
            "un mot".to_owned(),
        )])),
    );
    h.run();
    let id = h.state().view.editor.doc().first().id;
    h.state_mut().view.editor.set_selection(Selection {
        anchor: Pos::new(id, 3),
        head: Pos::new(id, 6),
    });
    h.run();
    key(&mut h, Key::P, Modifiers::COMMAND);
    assert!(
        h.query_by_role_and_label(
            egui::accesskit::Role::TextInput,
            "Search commands and documents"
        )
        .is_some(),
        "the palette opened"
    );
    type_str(&mut h, "bold");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(
        h.state().view.editor.doc().first().spans,
        [Span::new(3, 6, Mark::Bold)]
    );
    assert!(
        h.query_by_role_and_label(
            egui::accesskit::Role::TextInput,
            "Search commands and documents"
        )
        .is_none(),
        "the palette closed"
    );

    // Arrows pick the next entry: the second heading command.
    key(&mut h, Key::P, Modifiers::COMMAND);
    type_str(&mut h, "heading");
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(
        h.state().view.editor.doc().first().kind,
        BlockKind::Heading(2)
    );

    // Escape closes without running anything; the editor has focus again.
    key(&mut h, Key::P, Modifiers::COMMAND);
    type_str(&mut h, "italic");
    key(&mut h, Key::Escape, Modifiers::NONE);
    key(&mut h, Key::End, Modifiers::NONE);
    type_str(&mut h, "!");
    let first = h.state().view.editor.doc().first().clone();
    assert_eq!(first.text, "un mot!");
    assert!(!first.spans.iter().any(|s| s.mark == Mark::Italic));
}

#[test]
fn the_list_grows_back_after_a_short_one() {
    for window in [600.0, 300.0] {
        let mut h = Harness::builder()
            .with_size([900.0, window])
            .build_ui_state(
                |ui, app: &mut App| app.ui(ui),
                App::new(Document::from_blocks([(
                    BlockKind::Paragraph,
                    "un mot".to_owned(),
                )])),
            );
        h.run();
        let area = |h: &Harness<'_, App>| {
            let id = egui::Id::unique("feuillet-palette");
            h.ctx.memory(|m| m.area_rect(id)).map(|r| r.height())
        };
        key(&mut h, Key::P, Modifiers::COMMAND);
        let all = area(&h);
        assert!(all.is_some_and(|a| a < window), "it fits in the window");
        type_str(&mut h, "bold");
        assert!(area(&h) < all, "one command takes less room");
        key(&mut h, Key::A, Modifiers::COMMAND);
        key(&mut h, Key::Backspace, Modifiers::NONE);
        assert_eq!(
            area(&h),
            all,
            "all of them again, after the text is deleted"
        );
        type_str(&mut h, "bold");
        key(&mut h, Key::Escape, Modifiers::NONE);
        key(&mut h, Key::P, Modifiers::COMMAND);
        assert_eq!(area(&h), all, "and when the palette is opened again");
    }
}

#[test]
fn a_document_opens_by_name() -> Res {
    let dir = tempfile::tempdir()?;
    fs::write(dir.path().join("journal.md"), "aujourd'hui\n")?;
    fs::create_dir(dir.path().join("Projets"))?;
    fs::write(dir.path().join("Projets").join("vigne.md"), "la vigne\n")?;
    let app = App::with_library(
        Some(dir.path().to_path_buf()),
        Some(dir.path().join("journal.md")),
        None,
    );
    let mut h = Harness::builder()
        .with_size([1000.0, 600.0])
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    h.run();
    key(&mut h, Key::P, Modifiers::COMMAND);
    type_str(&mut h, "vign");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(h.state().view.editor.doc().first().text, "la vigne");
    type_str(&mut h, "Toute ");
    assert_eq!(h.state().view.editor.doc().first().text, "Toute la vigne");
    Ok(())
}

#[test]
fn commands_that_open_nothing_leave_the_keyboard_in_the_text() -> Res {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("a.md");
    std::fs::write(&file, "un\n")?;
    let prefs = dir.path().join("prefs.txt");
    let app = App::with_library(
        Some(dir.path().to_path_buf()),
        Some(file),
        Some((prefs.clone(), feuillet_store::Prefs::load(&prefs))),
    );
    let mut h = Harness::builder()
        .with_size([1000.0, 600.0])
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    h.run_steps(3);
    // The sidebar is hidden, then shown; the document becomes a favourite, then no longer is;
    // and there is no place to go back or forward to.
    for (n, cmd) in [
        Command::ToggleSidebar,
        Command::ToggleSidebar,
        Command::ToggleFavourite,
        Command::ToggleFavourite,
        Command::GoBack,
        Command::GoForward,
    ]
    .into_iter()
    .enumerate()
    {
        key(&mut h, Key::P, Modifiers::COMMAND);
        type_str(&mut h, cmd.name());
        key(&mut h, Key::Enter, Modifiers::NONE);
        type_str(&mut h, "é");
        let text = h.state().view.editor.doc().blocks()[0].text.to_string();
        assert_eq!(text, format!("{}un", "é".repeat(n + 1)), "{cmd:?}");
    }
    Ok(())
}
