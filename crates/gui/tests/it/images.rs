//! Pictures in the page: brought in as files next to the document, resized, labelled and removed, and never
//! loaded from where a document has no business looking.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, PointerButton, Pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use feuillet_core::{BlockId, BlockKind, Pos, Selection};
use feuillet_gui::app::App;
use feuillet_gui::commands::Command;
use feuillet_gui::editor::Desk;
use feuillet_gui::web::Web;
use feuillet_interop::Format;

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Writes a picture of this size.
fn picture(path: &Path, w: u32, h: u32) -> Res {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    image::RgbImage::from_pixel(w, h, image::Rgb([40, 120, 60])).save(path)?;
    Ok(())
}

fn open(dir: &Path, text: &str) -> Res<Harness<'static, App>> {
    let file = dir.join("doc.md");
    fs::write(&file, text)?;
    let app = App::with_library(None, Some(file), None);
    let mut h = Harness::builder()
        .with_size([800.0, 700.0])
        // A picture read in the background may arrive during any run, and asks for more frames.
        .with_max_steps(40)
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    settle(&mut h);
    Ok(h)
}

/// Runs until the pictures asked for have been read.
fn settle(h: &mut Harness<'_, App>) {
    for _ in 0..10 {
        h.run_steps(2);
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    h.run();
}

/// A server on this computer that gives `picture` for `/a.png`, and nothing else; it keeps the requests.
fn server(picture: Vec<u8>) -> Res<(String, Arc<Mutex<Vec<String>>>)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}", listener.local_addr()?);
    let requests = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&requests);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut request = String::new();
            for line in BufReader::new(&stream).lines() {
                match line {
                    Ok(l) if !l.is_empty() => request.push_str(&(l + "\n")),
                    _ => break,
                }
            }
            let found = request.starts_with("GET /a.png");
            let (status, body) = if found {
                ("200 OK", picture.as_slice())
            } else {
                ("404 Not Found", &[][..])
            };
            if let Ok(mut seen) = seen.lock() {
                seen.push(request);
            }
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body);
        }
    });
    Ok((address, requests))
}

fn written(h: &Harness<'_, App>) -> String {
    feuillet_md::write(h.state().view.editor.doc())
}

fn id(h: &Harness<'_, App>, block: usize) -> BlockId {
    h.state().view.editor.doc().blocks()[block].id
}

fn caret(h: &mut Harness<'_, App>, block: usize, offset: usize) {
    let pos = Pos::new(id(h, block), offset);
    let ed = &mut h.state_mut().view.editor;
    ed.set_selection(Selection::caret(pos));
    h.run();
}

fn rect(h: &Harness<'_, App>, block: usize) -> egui::Rect {
    h.state()
        .view
        .picture_rect(id(h, block))
        .unwrap_or(egui::Rect::NOTHING)
}

fn button(h: &mut Harness<'_, App>, at: Pos2, pressed: bool) {
    h.event(Event::PointerMoved(at));
    h.event(Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
    h.run();
}

fn click(h: &mut Harness<'_, App>, at: Pos2) {
    button(h, at, true);
    button(h, at, false);
}

fn pick(h: &mut Harness<'_, App>, picked: &[PathBuf], copied: &[PathBuf]) {
    h.state_mut().desk = Desk::Fixed {
        picked: picked.to_vec(),
        copied: copied.to_vec(),
    };
    h.run();
}

#[test]
fn the_slash_menu_copies_the_file_and_undo_leaves_it() -> Res {
    let (dir, other) = (tempfile::tempdir()?, tempfile::tempdir()?);
    let source = other.path().join("ma photo.png");
    picture(&source, 40, 20)?;
    let mut h = open(dir.path(), "Avant.\n\nAprès.\n")?;
    pick(&mut h, &[source], &[]);
    caret(&mut h, 0, 6);
    h.key_press(Key::Enter);
    for c in "/image".chars() {
        h.event(Event::Text(c.to_string()));
    }
    h.run();
    h.key_press(Key::Enter);
    settle(&mut h);
    let expected = "Avant.\n\n![](<attachments/ma photo.png>)\n\nAprès.\n";
    assert_eq!(written(&h), expected);
    let copy = dir.path().join("attachments/ma photo.png");
    assert!(copy.is_file());
    // The caret is in the caption.
    h.event(Event::Text("Vue".into()));
    h.run();
    assert!(written(&h).contains("![Vue]("));
    h.state_mut().view.editor.undo();
    h.state_mut().view.editor.undo();
    h.run();
    assert!(!written(&h).contains("!["), "{}", written(&h));
    assert!(copy.is_file(), "undo leaves the file");
    Ok(())
}

#[test]
fn a_document_without_a_file_says_it_cannot_take_pictures() -> Res {
    let other = tempfile::tempdir()?;
    let source = other.path().join("a.png");
    picture(&source, 4, 4)?;
    let mut h = Harness::builder().with_size([800.0, 600.0]).build_ui_state(
        |ui, app: &mut App| app.ui(ui),
        App::new(feuillet_md::read("Texte\n")),
    );
    h.run();
    pick(&mut h, &[], &[source]);
    h.event(Event::Paste("a.png".into()));
    h.run();
    assert_eq!(written(&h), "Texte\n");
    let notice = h.state().notice().unwrap_or_default();
    assert!(notice.contains("no file yet"), "{notice}");
    Ok(())
}

#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        fs::read(&self.0).map_err(|e| e.to_string())
    }
}

#[test]
fn files_dropped_on_the_page_go_where_they_are_dropped() -> Res {
    let (dir, other) = (tempfile::tempdir()?, tempfile::tempdir()?);
    let mut h = open(dir.path(), "Un.\n\nDeux.\n\nTrois.\n")?;
    let (a, b) = (other.path().join("a.png"), other.path().join("b.txt"));
    picture(&a, 4, 4)?;
    fs::write(&b, "texte")?;
    let second = h.state().view.screen_pos(Pos::new(id(&h, 1), 0));
    let at = second.ok_or("no place")? + egui::vec2(5.0, 6.0);
    h.event(Event::PointerMoved(at));
    h.input_mut().dropped_files = vec![Arc::new(Dropped(a)), Arc::new(Dropped(b))];
    settle(&mut h);
    assert_eq!(
        written(&h),
        "Un.\n\nDeux.\n\n![](attachments/a.png)\n\nTrois.\n"
    );
    let notice = h.state().notice().unwrap_or_default();
    assert!(notice.contains("b.txt"), "says what it left out: {notice}");
    assert!(!dir.path().join("attachments/b.txt").exists());
    Ok(())
}

#[test]
fn a_pasted_bitmap_becomes_a_file_and_the_same_one_is_kept_once() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = open(dir.path(), "Texte\n")?;
    let image = egui::ColorImage::from_rgba_unmultiplied([2, 1], &[255, 0, 0, 255, 0, 0, 255, 128]);
    let image = Arc::new(image);
    for _ in 0..2 {
        h.event(Event::PasteImage(Arc::clone(&image)));
        settle(&mut h);
    }
    assert_eq!(written(&h).matches("![](attachments/image.png)").count(), 2);
    let saved = image::open(dir.path().join("attachments/image.png"))?.into_rgba8();
    assert_eq!(saved.get_pixel(0, 0).0, [255, 0, 0, 255]);
    // The transparency as it was copied, and nothing else next to the document.
    assert_eq!(saved.get_pixel(1, 0).0, [0, 0, 255, 128]);
    assert_eq!(fs::read_dir(dir.path())?.count(), 2);
    assert_eq!(fs::read_dir(dir.path().join("attachments"))?.count(), 1);
    Ok(())
}

const FIGURE: &str = "Avant.\n\n![Vue](attachments/a.png){#fig:a}\n\nAprès.\n";

#[test]
fn dragging_an_edge_sets_the_width_in_one_undo_step() -> Res {
    let dir = tempfile::tempdir()?;
    picture(&dir.path().join("attachments/a.png"), 300, 150)?;
    let mut h = open(dir.path(), FIGURE)?;
    let before = rect(&h, 1);
    assert_eq!(before.size(), egui::vec2(300.0, 150.0), "its own size");
    // Centred: the edges move together, so 60 points on one side make it 120 wider.
    let grab = before.right_center();
    button(&mut h, grab, true);
    for x in [10.0, 30.0, 60.0] {
        h.event(Event::PointerMoved(grab + egui::vec2(x, 0.0)));
        h.run();
    }
    assert!(!written(&h).contains("width"), "written on release only");
    button(&mut h, grab + egui::vec2(60.0, 0.0), false);
    let after = rect(&h, 1);
    assert!((after.width() - 420.0).abs() < 8.0, "{after:?}");
    assert!((after.width() / after.height() - 2.0).abs() < 0.05);
    let md = written(&h);
    assert!(md.contains("{#fig:a width=") && md.contains("%}"), "{md}");
    h.state_mut().view.editor.undo();
    h.run();
    assert_eq!(written(&h), FIGURE);
    assert_eq!(rect(&h, 1), before);
    Ok(())
}

#[test]
fn the_popover_labels_a_picture_and_refuses_a_taken_label() -> Res {
    let dir = tempfile::tempdir()?;
    picture(&dir.path().join("a.png"), 100, 50)?;
    let text = "---\nlang: fr\n---\n\n![Un](a.png){#fig:pris}\n\n![Deux](a.png)\n\nFin.\n";
    let mut h = open(dir.path(), text)?;
    let center = rect(&h, 1).center();
    click(&mut h, center);
    assert_eq!(h.state().view.selected_image(), Some(id(&h, 1)));
    let set_label = |h: &mut Harness<'_, App>, text: &str| {
        h.get_by_role_and_label(Role::TextInput, "Label").focus();
        h.run();
        h.event(Event::Text(text.into()));
        h.key_press(Key::Enter);
        h.run();
    };
    set_label(&mut h, "pris");
    assert_eq!(written(&h), text, "a taken label changes nothing");
    h.get_by_label_contains("already has this label");
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    set_label(&mut h, "x");
    let md = written(&h);
    assert!(md.contains("![Deux](a.png){#fig:"), "{md}");
    // The caption is numbered in the document's language, on screen and for screen readers.
    let named = h
        .query_all_by_role(Role::Figure)
        .filter_map(|n| n.accesskit_node().label())
        .collect::<Vec<_>>();
    assert_eq!(named, ["Fig.\u{a0}1 — Un", "Fig.\u{a0}2 — Deux"]);
    Ok(())
}

#[test]
fn keys_in_a_caption_leave_it_or_remove_the_picture() -> Res {
    let dir = tempfile::tempdir()?;
    picture(&dir.path().join("a.png"), 100, 50)?;
    let mut h = open(dir.path(), "Avant.\n\n![V](a.png)\n\nAprès.\n")?;
    caret(&mut h, 1, 1);
    h.key_press(Key::Enter);
    h.event(Event::Text("Sous".into()));
    h.run();
    assert_eq!(written(&h), "Avant.\n\n![V](a.png)\n\nSous\n\nAprès.\n");
    caret(&mut h, 1, 1);
    h.key_press(Key::Backspace);
    h.run();
    assert_eq!(h.state().view.selected_image(), None);
    // The caption is empty: once to select the picture, once more to delete it.
    h.key_press(Key::Backspace);
    h.run();
    assert_eq!(h.state().view.selected_image(), Some(id(&h, 1)));
    assert!(written(&h).contains("![](a.png)"));
    h.key_press(Key::Backspace);
    h.run();
    assert_eq!(written(&h), "Avant.\n\nSous\n\nAprès.\n");
    Ok(())
}

#[test]
fn pictures_on_the_web_or_outside_the_folder_are_not_loaded_by_themselves() -> Res {
    let root = tempfile::tempdir()?;
    let dir = root.path().join("notes");
    fs::create_dir(&dir)?;
    picture(&root.path().join("secret.png"), 100, 50)?;
    let text = "![Web](https://example.org/a.png)\n\n![Dehors](../secret.png)\n";
    let mut h = open(&dir, text)?;
    h.get_by_label_contains("example.org");
    h.get_by_label("Open in browser");
    let placeholder = rect(&h, 1).size();
    assert_ne!(placeholder, egui::vec2(100.0, 50.0));
    h.get_by_label("Show it this time").click();
    settle(&mut h);
    assert_eq!(rect(&h, 1).size(), egui::vec2(100.0, 50.0));
    assert!(written(&h) == text, "looking changes nothing");
    Ok(())
}

#[test]
fn a_picture_on_the_web_is_shown_and_exported_and_the_request_says_nothing_of_the_document() -> Res
{
    let dir = tempfile::tempdir()?;
    picture(&dir.path().join("a.png"), 90, 40)?;
    let bytes = fs::read(dir.path().join("a.png"))?;
    fs::remove_file(dir.path().join("a.png"))?;
    let (address, requests) = server(bytes.clone())?;
    let text = format!("![Web]({address}/a.png)\n\n![Perdue]({address}/b.png)\n");
    let mut h = open(dir.path(), &text)?;
    assert!(requests.lock().is_ok_and(|r| r.is_empty()), "off in tests");
    h.state_mut().web = Some(Web::default());
    settle(&mut h);
    assert_eq!(rect(&h, 0).size(), egui::vec2(90.0, 40.0));
    h.get_by_label("Try again");
    assert_eq!(written(&h), text);

    let out = dir.path().join("out.docx");
    h.state_mut().export_to(&out, Format::Docx);
    h.state_mut().finish_exports();
    let docx = fs::read(&out)?;
    let inside = docx.windows(bytes.len()).any(|w| w == bytes);
    assert!(inside, "the picture itself is in the export");
    let requests = requests.lock().map_err(|_| "poisoned")?;
    let of = |path: &str| requests.iter().filter(|r| r.contains(path)).count();
    assert_eq!(of("GET /a.png"), 1, "kept in memory: {requests:?}");
    let told = ["Referer", "Cookie", "doc.md"];
    assert!(!requests.iter().any(|r| told.iter().any(|t| r.contains(t))));
    Ok(())
}

/// Asks to close the window; returns what the app answered.
fn close_window(h: &mut Harness<'_, App>) -> Vec<egui::ViewportCommand> {
    let root = h.input_mut().viewports.entry(egui::ViewportId::ROOT);
    root.or_default().events.push(egui::ViewportEvent::Close);
    let answer = step(h);
    if let Some(root) = h.input_mut().viewports.get_mut(&egui::ViewportId::ROOT) {
        root.events.clear();
    }
    answer
}

/// One frame, and what it asks of the window.
fn step(h: &mut Harness<'_, App>) -> Vec<egui::ViewportCommand> {
    h.step();
    let views = h.output().viewport_output.values();
    views.flat_map(|v| v.commands.clone()).collect()
}

#[test]
fn a_slow_server_holds_up_neither_typing_nor_the_export_of_the_document_as_it_was() -> Res {
    use egui::ViewportCommand::{CancelClose, Close};
    // It answers once told to.
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}", listener.local_addr()?);
    let (release, wait) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        let waiting: Vec<_> = listener.incoming().take(1).collect();
        let _ = wait.recv();
        drop(waiting);
    });
    let dir = tempfile::tempdir()?;
    let mut h = open(
        dir.path(),
        "Avant\n\n![Loin](IMAGE)\n"
            .replace("IMAGE", &format!("{address}/a.png"))
            .as_str(),
    )?;
    h.state_mut().web = Some(Web::default());
    let out = dir.path().join("out.html");
    h.state_mut().export_to(&out, Format::Html);
    assert!(h.state().is_exporting(), "the server hasn't answered");
    h.event(Event::Text("Et ".into()));
    h.step();
    assert!(h.state().view.editor.doc().first().text.starts_with("Et "));
    h.get_by_label("Exporting…");
    // Closing waits for the export.
    assert!(close_window(&mut h).contains(&CancelClose));
    assert!(h.state().is_exporting() && !out.exists());
    release.send(())?;
    let mut closes = false;
    for _ in 0..500 {
        closes = step(&mut h).contains(&Close);
        if closes {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(closes && !h.state().is_exporting());
    let page = fs::read_to_string(&out)?;
    assert!(
        page.contains("Avant") && !page.contains("Et Avant"),
        "{page}"
    );
    assert!(h.state().notice().is_some_and(|n| n.contains("(1)")));
    Ok(())
}

#[test]
fn an_export_that_fails_keeps_the_window_open_and_says_so() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = open(dir.path(), "Texte\n")?;
    let out = dir.path().join("absent/out.html");
    h.state_mut().export_to(&out, Format::Html);
    close_window(&mut h);
    for _ in 0..500 {
        assert!(!step(&mut h).contains(&egui::ViewportCommand::Close));
        if !h.state().is_exporting() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(
        h.state()
            .notice()
            .is_some_and(|n| n.contains("Can't export"))
    );
    Ok(())
}

#[test]
fn an_export_takes_pictures_of_the_library_and_those_the_user_asked_to_see() -> Res {
    let root = tempfile::tempdir()?;
    let (library, dir) = (root.path().join("lib"), root.path().join("lib/notes"));
    fs::create_dir_all(&dir)?;
    picture(&library.join("voisine.png"), 30, 20)?;
    picture(&root.path().join("dehors.png"), 50, 20)?;
    let file = dir.join("doc.md");
    fs::write(&file, "![A](../voisine.png)\n\n![B](../../dehors.png)\n")?;
    let app = App::with_library(Some(library), Some(file), None);
    let mut h = Harness::builder()
        .with_size([800.0, 700.0])
        .with_max_steps(40)
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    settle(&mut h);
    let out = root.path().join("out.docx");
    let missing = |h: &mut Harness<'_, App>| {
        h.state_mut().export_to(&out, Format::Docx);
        h.state_mut().finish_exports();
        h.state().notice().is_some_and(|n| n.contains("(1)"))
    };
    assert!(missing(&mut h), "a picture outside waits for the user");
    h.run();
    h.get_by_label("Show it this time").click();
    settle(&mut h);
    assert!(!missing(&mut h));
    Ok(())
}

#[test]
fn an_embedded_picture_shows_without_changing_the_source() -> Res {
    let dir = tempfile::tempdir()?;
    picture(&dir.path().join("attachments/plan.png"), 200, 100)?;
    let text = "Avant.\n\n![[plan.png|100]]\n\n![[Autre note]]\n";
    let h = open(dir.path(), text)?;
    assert_eq!(rect(&h, 1).size(), egui::vec2(100.0, 50.0));
    assert_eq!(rect(&h, 2), egui::Rect::NOTHING, "not a picture");
    assert_eq!(written(&h), text);
    Ok(())
}

#[test]
fn a_file_that_is_not_a_picture_or_not_there_leaves_a_message() -> Res {
    let dir = tempfile::tempdir()?;
    fs::write(dir.path().join("faux.png"), "pas une image")?;
    let mut h = open(
        dir.path(),
        "![A](faux.png)\n\n![B](absent.png)\n\n![C](v.svg)\n",
    )?;
    h.get_by_label_contains("can't be shown: faux.png");
    h.get_by_label_contains("not found: absent.png");
    // It shows up once the file is there.
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="40"><rect width="80" height="40" fill="#080"/></svg>"##;
    fs::write(dir.path().join("v.svg"), svg)?;
    for _ in 0..200 {
        h.step();
    }
    settle(&mut h);
    assert_eq!(rect(&h, 2).size(), egui::vec2(80.0, 40.0));
    assert!(matches!(
        h.state().view.editor.doc().blocks()[2].kind,
        BlockKind::Image { .. }
    ));
    Ok(())
}

/// The pictures a screen reader finds in cells, which are where they are drawn.
fn in_cells(h: &Harness<'_, App>) -> Vec<egui::Rect> {
    let all = h.query_all_by_role(Role::Image);
    all.map(|n| n.rect()).collect()
}

#[test]
fn a_table_shows_the_pictures_of_its_cells_inside_their_columns() -> Res {
    let dir = tempfile::tempdir()?;
    picture(&dir.path().join("large.png"), 3000, 1500)?;
    picture(&dir.path().join("attachments/petite.png"), 60, 30)?;
    let text = "Avant.\n\n\
                | A                 | B                |\n\
                |-------------------|------------------|\n\
                | ![Vue](large.png) | ![[petite.png]]  |\n\
                | x                 | ![C](absent.png) |\n\n\
                Après.\n";
    let mut h = open(dir.path(), text)?;
    let found = in_cells(&h);
    assert_eq!(found.len(), 2, "the missing one is its description");
    let (large, small) = (found[0], found[1]);
    assert!((large.width() - 2.0 * large.height()).abs() < 1.0);
    assert_eq!(small.size().round(), egui::vec2(60.0, 30.0));
    assert!(large.right() < small.left(), "each in its column");
    let below = h.state().view.screen_pos(Pos::new(id(&h, 2), 0));
    assert!(below.is_some_and(|p| p.y > large.bottom()));
    h.get_by_label("Vue");
    // The caret on a picture shows its source, to edit it.
    let doc = h.state().view.editor.doc();
    let at = doc.blocks()[1].text.find("large").ok_or("no picture")?;
    caret(&mut h, 1, at);
    assert_eq!(in_cells(&h).len(), 1);
    // A file that arrives is shown.
    caret(&mut h, 0, 0);
    picture(&dir.path().join("absent.png"), 20, 20)?;
    h.state_mut().view.editor.insert_text("!", 0.0);
    for _ in 0..200 {
        settle(&mut h);
        if in_cells(&h).len() == 3 {
            break;
        }
    }
    assert_eq!(in_cells(&h).len(), 3);
    Ok(())
}

#[test]
fn a_picture_inserted_in_a_cell_stays_in_it() -> Res {
    let dir = tempfile::tempdir()?;
    let text = "| A  | B |\n|----|---|\n| un |   |\n";
    let source = tempfile::tempdir()?;
    let file = source.path().join("mon plan.png");
    picture(&file, 60, 30)?;
    let mut h = open(dir.path(), text)?;
    let other = source.path().join("autre.png");
    picture(&other, 20, 20)?;
    pick(&mut h, &[file, other], &[]);
    let end = h.state().view.editor.doc().blocks()[0].char_len();
    caret(&mut h, 0, end);
    let ctx = h.ctx.clone();
    let view = &mut h.state_mut().view;
    view.run_command(&ctx, Command::InsertImage, 0.0);
    settle(&mut h);
    let now = written(&h);
    assert_eq!(now.lines().count(), text.lines().count(), "{now}");
    let row = now.lines().last().unwrap_or_default();
    assert!(
        row.starts_with("| un ") && row.contains("](") && row.contains("plan"),
        "{now}"
    );
    caret(&mut h, 0, 0);
    settle(&mut h);
    assert_eq!(in_cells(&h).len(), 2, "{now}");
    while h.state().view.editor.can_undo() {
        h.state_mut().view.editor.undo();
    }
    assert_eq!(written(&h), text);
    Ok(())
}
