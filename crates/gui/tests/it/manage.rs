//! Managing files from the sidebar and the palette: renaming (with links, versions and favourites),
//! the trash, changing library, and the counts of the status bar.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use feuillet_core::{Pos, Selection};
use feuillet_gui::app::App;
use feuillet_store::{History, Prefs};

type Res = Result<(), Box<dyn std::error::Error>>;
type H = Harness<'static, App>;

struct Folder {
    dir: tempfile::TempDir,
}

impl Folder {
    fn new(files: &[(&str, &str)]) -> std::io::Result<Self> {
        let f = Self {
            dir: tempfile::tempdir()?,
        };
        fs::create_dir(f.dir.path().join("Notes"))?;
        for (name, text) in files {
            let path = f.path(name);
            fs::create_dir_all(path.parent().unwrap_or(&path))?;
            fs::write(path, text)?;
        }
        Ok(f)
    }

    fn library(&self) -> PathBuf {
        self.dir.path().join("Notes")
    }

    fn path(&self, name: &str) -> PathBuf {
        self.library().join(name)
    }

    fn prefs(&self) -> Prefs {
        Prefs::load(&self.dir.path().join("prefs.txt"))
    }

    fn history(&self) -> History {
        History::new(self.dir.path().join("history"))
    }

    /// The app on the library with `file` open, and the library read. The trash is a folder.
    fn open(&self, file: &str) -> Result<H, String> {
        let prefs = (self.dir.path().join("prefs.txt"), self.prefs());
        let mut app = App::with_library(Some(self.library()), Some(self.path(file)), Some(prefs));
        app.set_history(self.dir.path().join("history"));
        app.trash = |p| {
            let to = p.ancestors().nth(2).unwrap_or(p).join("trash");
            fs::create_dir_all(&to)?;
            fs::rename(p, to.join(p.file_name().unwrap_or_default()))
        };
        let mut h = Harness::builder()
            .with_size([1000.0, 600.0])
            .with_max_steps(40)
            .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
        wait(&mut h, |h| h.state().is_indexed())?;
        Ok(h)
    }
}

/// Runs frames until `ok`: the library is read in a thread.
fn wait(h: &mut H, ok: impl Fn(&H) -> bool) -> Result<(), String> {
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end {
        h.run_steps(2);
        if ok(h) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    Err("waited too long".to_owned())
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

fn shows(h: &H, what: &str) -> bool {
    h.query_by_label_contains(what).is_some()
}

#[test]
fn f2_renames_the_open_document_with_its_versions_and_the_links_to_it() -> Res {
    let f = Folder::new(&[
        ("Vigne.md", "un\n"),
        ("Autre.md", "* voir [[Vigne|la vigne]]\n"),
        ("Pris.md", "x\n"),
    ])?;
    let mut h = f.open("Vigne.md")?;
    h.state_mut().toggle_favourite(&f.path("Vigne.md"));
    type_str(&mut h, "Un, ");
    key(&mut h, Key::F2, Modifiers::NONE);
    // The old name is selected, so typing replaces it. A name that is taken is refused, and the field stays.
    type_str(&mut h, "Pris");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert!(shows(&h, "Another document has this name."));
    assert_eq!(fs::read_to_string(f.path("Pris.md"))?, "x\n");
    type_str(&mut h, "Vignoble");
    key(&mut h, Key::Enter, Modifiers::NONE);

    let new = f.path("Vignoble.md");
    assert_eq!(h.state().path(), Some(new.as_path()));
    assert_eq!(fs::read_to_string(&new)?, "Un, un\n");
    assert!(!f.path("Vigne.md").exists());
    assert_eq!(f.history().versions(&new)?.len(), 1);
    let prefs = f.prefs();
    assert_eq!(
        (prefs.favourites, &prefs.recent[0]),
        (vec![new.clone()], &new)
    );

    // The links change only if the user agrees, and the document that has them keeps its form.
    assert!(shows(&h, "link to it by its old name"));
    assert!(fs::read_to_string(f.path("Autre.md"))?.contains("[[Vigne|"));
    key(&mut h, Key::Enter, Modifiers::NONE);
    let other = fs::read_to_string(f.path("Autre.md"))?;
    assert_eq!(other, "* voir [[Vignoble|la vigne]]\n");
    assert_eq!(f.history().versions(&f.path("Autre.md"))?.len(), 1);

    // The document goes on being edited and saved under its new name.
    type_str(&mut h, "Bon. ");
    h.run_steps(5);
    assert!(fs::read_to_string(&new)?.contains("Bon."));
    assert!(!f.path("Vigne.md").exists());
    Ok(())
}

#[test]
fn escape_leaves_the_name_as_it_was() -> Res {
    let f = Folder::new(&[("Vigne.md", "un\n")])?;
    let mut h = f.open("Vigne.md")?;
    key(&mut h, Key::F2, Modifiers::NONE);
    type_str(&mut h, "Autre");
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert!(f.path("Vigne.md").exists() && !shows(&h, "New name"));
    type_str(&mut h, "Encore ");
    assert_eq!(h.state().view.editor.doc().first().text, "Encore un");
    Ok(())
}

#[test]
fn delete_in_the_sidebar_moves_the_document_to_the_trash() -> Res {
    let f = Folder::new(&[("A.md", "a\n"), ("B.md", "b\n")])?;
    let mut h = f.open("A.md")?;
    type_str(&mut h, "Plus ");
    // Delete in the text is not about files.
    key(&mut h, Key::Delete, Modifiers::NONE);
    assert!(f.path("A.md").exists());

    key(&mut h, Key::E, Modifiers::COMMAND | Modifiers::SHIFT);
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    key(&mut h, Key::Delete, Modifiers::NONE);
    assert!(!f.path("B.md").exists() && f.path("A.md").exists());
    assert_eq!(fs::read_to_string(f.dir.path().join("trash/B.md"))?, "b\n");
    assert!(shows(&h, "is in the trash"));

    // The open document: saved first, and no longer shown nor written again.
    h.state_mut().trash_document(&f.path("A.md"));
    h.run_steps(8);
    let gone = fs::read_to_string(f.dir.path().join("trash/A.md"))?;
    assert_eq!(feuillet_md::read(&gone).first().text, "Plus ");
    assert!(h.state().path().is_none() && !f.path("A.md").exists());
    assert!(f.prefs().recent.is_empty());
    assert!(!f.history().versions(&f.path("A.md"))?.is_empty());
    Ok(())
}

#[test]
fn a_document_the_trash_refuses_stays() -> Res {
    let f = Folder::new(&[("A.md", "a\n")])?;
    let mut h = f.open("A.md")?;
    h.state_mut().trash = |_| Err(std::io::Error::other("plein"));
    h.state_mut().trash_document(&f.path("A.md"));
    h.run_steps(2);
    assert!(f.path("A.md").exists() && shows(&h, "Not moved to the trash"));
    assert_eq!(h.state().path(), Some(f.path("A.md").as_path()));
    Ok(())
}

#[test]
fn favourites_and_recent_documents_are_above_the_library() -> Res {
    let f = Folder::new(&[("A.md", "a\n"), ("B.md", "b\n"), ("C.md", "c\n")])?;
    let mut h = f.open("A.md")?;
    let count = |h: &H, name: &str| h.query_all_by_label(name).count();
    assert!(!shows(&h, "All documents"), "nothing to list yet");
    h.state_mut().open(&f.path("B.md"));
    h.state_mut().toggle_favourite(&f.path("C.md"));
    h.run_steps(2);
    assert_eq!(["A", "B", "C"].map(|n| count(&h, n)), [2, 1, 2]);
    // The sections fold.
    h.get_by_label("Favourites").click();
    h.run_steps(2);
    assert_eq!(count(&h, "C"), 1);
    h.state_mut().toggle_favourite(&f.path("C.md"));
    h.run_steps(2);
    assert!(h.query_by_label("Favourites").is_none());
    Ok(())
}

#[test]
fn another_library_opens_with_its_last_document_and_the_palette_goes_back() -> Res {
    let f = Folder::new(&[("A.md", "a\n")])?;
    let other = f.dir.path().join("Travail");
    fs::create_dir(&other)?;
    fs::write(other.join("T.md"), "t\n")?;
    let mut h = f.open("A.md")?;
    type_str(&mut h, "Un ");
    h.state_mut().open_library(&other);
    h.run_steps(3);
    assert_eq!(
        fs::read_to_string(f.path("A.md"))?,
        "Un a\n",
        "saved before leaving"
    );
    assert!(h.query_by_label("T").is_some() && f.prefs().library == Some(other.clone()));

    key(&mut h, Key::P, Modifiers::COMMAND);
    type_str(&mut h, "library notes");
    assert!(h.query_by_label("Library: Notes").is_some());
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(h.state().path(), Some(f.path("A.md").as_path()));
    // A folder that is gone says so and changes nothing.
    h.state_mut().open_library(Path::new("/nowhere/at all"));
    assert!(h.state().notice().is_some());
    assert_eq!(f.prefs().library, Some(f.library()));
    Ok(())
}

#[test]
fn the_status_bar_counts_words_and_characters_and_the_selection() -> Res {
    let f = Folder::new(&[(
        "A.md",
        "Été **chaud**\n\n| ab | c |\n|---|---|\n| d | e |\n",
    )])?;
    let mut h = f.open("A.md")?;
    h.run_steps(2);
    assert!(shows(&h, "6 words") && shows(&h, "14 characters"));
    let first = h.state().view.editor.doc().first().id;
    let sel = Selection {
        anchor: Pos::new(first, 0),
        head: Pos::new(first, 5),
    };
    h.state_mut().view.editor.set_selection(sel);
    h.run_steps(3);
    assert!(shows(&h, "2 of 6 words") && shows(&h, "5 of 14 characters"));
    Ok(())
}

#[test]
fn the_count_is_of_what_a_reader_sees() -> Res {
    let f = Folder::new(&[("A.md", "Un [[Autre note|mot]] ici[^1].\n\n[^1]: La note.\n")])?;
    let mut h = f.open("A.md")?;
    h.run_steps(2);
    let shown = "Un mot ici.".len() + "La note.".len();
    assert!(shows(&h, "5 words") && shows(&h, &format!("{shown} characters")));
    key(&mut h, Key::A, Modifiers::COMMAND);
    assert!(shows(&h, "5 of 5 words") && shows(&h, &format!("{shown} of {shown} characters")));
    Ok(())
}

/// Runs a command by its name in the palette.
fn palette(h: &mut H, name: &str) {
    key(h, Key::P, Modifiers::COMMAND);
    type_str(h, name);
    key(h, Key::Enter, Modifiers::NONE);
}

#[test]
fn the_list_of_folders_grows_back_after_a_short_one() -> Res {
    let names: Vec<String> = (0..40).map(|n| format!("Parcelle {n}/x.md")).collect();
    let mut files = vec![("Vigne.md", "x\n"), ("Été/x.md", "x\n")];
    files.extend(names.iter().map(|n| (n.as_str(), "x\n")));
    let f = Folder::new(&files)?;
    let mut h = f.open("Vigne.md")?;
    palette(&mut h, "Move the document or folder to another");
    h.run();
    let all = crate::popup_height(&h.ctx);
    type_str(&mut h, "ete");
    assert!(crate::popup_height(&h.ctx) < all);
    for _ in 0..3 {
        key(&mut h, Key::Backspace, Modifiers::NONE);
    }
    assert_eq!(crate::popup_height(&h.ctx), all);
    Ok(())
}

#[test]
fn a_document_moves_to_a_folder_chosen_or_typed_with_its_pictures_and_links() -> Res {
    let f = Folder::new(&[
        ("Vigne.md", "![Plan](attachments/plan.png)\n"),
        ("attachments/plan.png", "png"),
        ("Autre.md", "[ici](Vigne.md)\n"),
        ("Été/x.md", "x\n"),
    ])?;
    let mut h = f.open("Vigne.md")?;
    palette(&mut h, "Move the document or folder to another");
    // Choosing the command chooses no folder.
    assert!(f.path("Vigne.md").exists() && shows(&h, "Move “Vigne” to"));
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert!(f.path("Vigne.md").exists() && !shows(&h, "Move “Vigne” to"));

    palette(&mut h, "Move the document or folder to another");
    type_str(&mut h, "ete");
    key(&mut h, Key::Enter, Modifiers::NONE);
    let new = f.path("Été/Vigne.md");
    assert_eq!(h.state().path(), Some(new.as_path()));
    assert!(!f.path("Vigne.md").exists());
    let picture = "![Plan](../attachments/plan.png)\n";
    assert_eq!(fs::read_to_string(&new)?, picture);
    assert!(shows(&h, "link to its old place"));
    key(&mut h, Key::Enter, Modifiers::NONE);
    let other = fs::read_to_string(f.path("Autre.md"))?;
    assert_eq!(other, "[ici](Été/Vigne.md)\n");

    // The open document takes in its new addresses, and doesn't write the old ones back.
    let saved = |h: &H| feuillet_md::write(h.state().view.editor.doc()) == picture;
    wait(&mut h, saved)?;
    assert_eq!(fs::read_to_string(&new)?, picture);

    // A folder that isn't there yet.
    wait(&mut h, |h| h.state().is_indexed())?;
    palette(&mut h, "Move the document or folder to another");
    type_str(&mut h, "Projets/2027");
    assert!(shows(&h, "New folder “Projets/2027”"));
    key(&mut h, Key::Enter, Modifiers::NONE);
    let new = f.path("Projets/2027/Vigne.md");
    assert_eq!(h.state().path(), Some(new.as_path()));
    assert!(fs::read_to_string(&new)?.contains("(../../attachments/plan.png)"));
    Ok(())
}

#[test]
fn a_folder_is_renamed_and_goes_to_the_trash_after_asking() -> Res {
    let f = Folder::new(&[("Projets/a.md", "un\n"), ("z.md", "[[Projets/a]]\n")])?;
    let mut h = f.open("Projets/a.md")?;
    // To the folder's row, above its document.
    key(&mut h, Key::E, Modifiers::COMMAND | Modifiers::SHIFT);
    key(&mut h, Key::ArrowUp, Modifiers::NONE);
    key(&mut h, Key::F2, Modifiers::NONE);
    type_str(&mut h, "Vignes 1.2");
    key(&mut h, Key::Enter, Modifiers::NONE);
    let new = f.path("Vignes 1.2/a.md");
    assert_eq!(h.state().path(), Some(new.as_path()));
    assert_eq!(f.prefs().recent, std::slice::from_ref(&new));
    assert!(shows(&h, "link to it by its old name"));
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(fs::read_to_string(f.path("z.md"))?, "[[a]]\n");
    type_str(&mut h, "Oh ");

    // From the palette too, the row that had the keyboard is meant.
    let row = |h: &mut H| {
        key(h, Key::E, Modifiers::COMMAND | Modifiers::SHIFT);
        key(h, Key::ArrowUp, Modifiers::NONE);
    };
    row(&mut h);
    palette(&mut h, "Move the document or folder to the trash");
    assert!(shows(&h, "Documents in it: 1"));
    // Enter alone keeps it.
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert!(new.exists() && !shows(&h, "Documents in it"));
    row(&mut h);
    key(&mut h, Key::Delete, Modifiers::NONE);
    assert!(new.exists());
    h.get_by_label("Move it to the trash").click();
    h.run_steps(4);
    assert!(!f.path("Vignes 1.2").exists());
    let gone = f.dir.path().join("trash/Vignes 1.2/a.md");
    assert_eq!(fs::read_to_string(gone)?.trim_end(), "Oh un");
    assert!(h.state().path().is_none() && f.prefs().recent.is_empty());
    Ok(())
}

fn pointer(h: &mut H, to: egui::Pos2) {
    h.event(Event::PointerMoved(to));
    h.run_steps(2);
}

fn button(h: &mut H, pos: egui::Pos2, pressed: bool) {
    h.event(Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(2);
}

/// The middle of a row of the sidebar.
fn row(h: &H, name: &str) -> egui::Pos2 {
    let rows = h.query_all_by_label(name);
    let left = |r: &egui::Rect| r.center().x < 300.0;
    let rects: Vec<egui::Rect> = rows.map(|r| r.rect()).filter(left).collect();
    rects.last().map_or(egui::Pos2::ZERO, egui::Rect::center)
}

/// Presses on a row and moves to `to`, without letting go.
fn drag(h: &mut H, name: &str, to: egui::Pos2) {
    let from = row(h, name);
    pointer(h, from);
    button(h, from, true);
    pointer(h, from + egui::vec2(8.0, 4.0));
    pointer(h, to);
}

#[test]
fn a_document_is_dragged_to_a_folder_and_back_to_the_library() -> Res {
    let f = Folder::new(&[
        ("Projets/a.md", "un\n"),
        ("Vigne.md", "deux\n"),
        ("z.md", "[[Projets/a]] et [ici](Vigne.md)\n"),
    ])?;
    let mut h = f.open("z.md")?;
    // Let go of after Escape, or where it is already, it stays.
    let to = row(&h, "Projets");
    drag(&mut h, "Vigne", to);
    assert!(shows(&h, "Move “Vigne” to “Projets”"));
    key(&mut h, Key::Escape, Modifiers::NONE);
    button(&mut h, to, false);
    assert!(f.path("Vigne.md").exists());
    let to = row(&h, "z");
    drag(&mut h, "Vigne", to);
    assert!(!shows(&h, "Move “Vigne”"));
    button(&mut h, to, false);
    assert!(f.path("Vigne.md").exists());

    // On a document of the folder: into the folder.
    let to = row(&h, "a");
    drag(&mut h, "Vigne", to);
    button(&mut h, to, false);
    let new = f.path("Projets/Vigne.md");
    assert!(new.exists() && !f.path("Vigne.md").exists());
    assert_eq!(h.state().path(), Some(f.path("z.md").as_path()));

    // The question about the links isn't lost to a second move.
    assert!(shows(&h, "link to its old place"));
    h.run_steps(4);
    let below = egui::pos2(row(&h, "z").x, 500.0);
    drag(&mut h, "a", below);
    button(&mut h, below, false);
    assert!(f.path("Projets/a.md").exists());
    assert!(shows(&h, "Answer the question about the links first."));
    h.get_by_label("OK").click();
    h.run_steps(4);
    h.get_by_label("Update the links").click();
    h.run_steps(4);
    assert!(fs::read_to_string(f.path("z.md"))?.contains("(Projets/Vigne.md)"));

    // Below the rows: to the library's own folder.
    drag(&mut h, "Vigne", below);
    button(&mut h, below, false);
    assert!(f.path("Vigne.md").exists() && !new.exists());
    Ok(())
}

#[test]
fn a_folder_is_dragged_into_another_which_unfolds_but_not_into_itself() -> Res {
    let f = Folder::new(&[("A/x.md", "x\n"), ("B/C/y.md", "y\n"), ("z.md", "z\n")])?;
    let mut h = f.open("z.md")?;
    let to = row(&h, "C");
    drag(&mut h, "B", to);
    button(&mut h, to, false);
    assert!(f.path("B/C/y.md").exists());

    // B folds with a click, and unfolds under what is held over it.
    let b = row(&h, "B");
    button(&mut h, b, true);
    button(&mut h, b, false);
    assert_eq!(h.query_all_by_label("y").count(), 0);
    drag(&mut h, "A", b);
    for _ in 0..200 {
        h.run_steps(1);
    }
    assert!(h.query_all_by_label("y").count() > 0);
    let to = row(&h, "C");
    pointer(&mut h, to);
    button(&mut h, to, false);
    assert!(f.path("B/C/A/x.md").exists() && !f.path("A").exists());
    Ok(())
}

#[test]
fn a_document_is_made_from_a_template_by_keyboard() -> Res {
    let f = Folder::new(&[
        ("a.md", "un\n"),
        ("Bilan.md", "à moi\n"),
        ("Templates/Lettre.md", "# {{title}}\n\nBordeaux\n"),
        ("Templates/Réunion.md", "# Réunion\n"),
    ])?;
    let mut h = f.open("a.md")?;
    type_str(&mut h, "X");
    key(&mut h, Key::P, Modifiers::COMMAND);
    type_str(&mut h, "from a template");
    key(&mut h, Key::Enter, Modifiers::NONE);
    type_str(&mut h, "lett");
    key(&mut h, Key::Enter, Modifiers::NONE);
    // The template's name is selected. One that is taken is refused, and the window stays.
    type_str(&mut h, "Bilan");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert!(shows(&h, "Another document has this name."));
    assert_eq!(fs::read_to_string(f.path("Bilan.md"))?, "à moi\n");
    type_str(&mut h, "Client");
    key(&mut h, Key::Enter, Modifiers::NONE);

    assert_eq!(h.state().path(), Some(f.path("Client.md").as_path()));
    let text = fs::read_to_string(f.path("Client.md"))?;
    assert_eq!(text, "# Client\n\nBordeaux\n");
    assert_eq!(fs::read_to_string(f.path("a.md"))?, "Xun\n");
    // Typing goes to the new page.
    type_str(&mut h, "Y");
    assert_eq!(h.state().view.editor.doc().blocks()[0].text, "YClient");
    Ok(())
}

#[test]
fn the_open_document_is_kept_as_a_template() -> Res {
    let f = Folder::new(&[("a.md", "un\n")])?;
    let mut h = f.open("a.md")?;
    h.state_mut().keep_as_template();
    h.run_steps(3);
    assert!(shows(&h, "Kept in the folder of templates"));
    assert_eq!(fs::read_to_string(f.path("Templates/a.md"))?, "un\n");
    assert_eq!(h.state().path(), Some(f.path("a.md").as_path()));
    Ok(())
}
