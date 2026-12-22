//! Pasted pictures: saved into the document's `attachments/` folder and referenced at the caret.
//! Each harness step advances egui's clock by 0.25 s.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use egui::{ColorImage, Event};
use egui_kittest::Harness;
use feuillet_core::{Document, Pos, Selection};
use feuillet_gui::app::App;

type Res = Result<(), Box<dyn std::error::Error>>;

fn open(lib: &Path, file: &str) -> Harness<'static, App> {
    let app = App::with_library(Some(lib.to_path_buf()), Some(lib.join(file)), None);
    let mut h = Harness::builder()
        .with_size([800.0, 600.0])
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    h.run();
    h
}

/// Two pixels: opaque red, and half-transparent blue (egui keeps it premultiplied).
fn picture() -> ColorImage {
    ColorImage::from_rgba_unmultiplied([2, 1], &[255, 0, 0, 255, 0, 0, 255, 128])
}

fn caret_at(h: &mut Harness<'_, App>, block: usize, offset: usize) {
    let id = h.state().view.editor.doc().blocks()[block].id;
    let at = Pos::new(id, offset);
    h.state_mut()
        .view
        .editor
        .set_selection(Selection::caret(at));
    h.run();
}

#[test]
fn a_pasted_picture_is_saved_next_to_the_document_and_referenced_at_the_caret() -> Res {
    let lib = tempfile::tempdir()?;
    let dir = lib.path().join("projet");
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("note.md"), "Avant après\n")?;
    let mut h = open(lib.path(), "projet/note.md");
    caret_at(&mut h, 0, 6);
    h.event(Event::PasteImage(Arc::new(picture())));
    h.run();

    let saved: Vec<_> = fs::read_dir(dir.join("attachments"))?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .map(|e| e.path())
        .collect();
    assert_eq!(saved.len(), 1, "{saved:?}");
    let name = saved[0]
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("name")?;
    // The picture as it was copied, alpha unmultiplied again.
    let mut reader = png::Decoder::new(std::io::Cursor::new(fs::read(&saved[0])?)).read_info()?;
    let mut pixels = vec![0; reader.output_buffer_size().ok_or("size")?];
    let info = reader.next_frame(&mut pixels)?;
    assert_eq!((info.width, info.height), (2, 1));
    assert_eq!(
        &pixels[..info.buffer_size()],
        &[255, 0, 0, 255, 0, 0, 255, 128]
    );

    let text = h.state().view.editor.doc().blocks()[0].text.clone();
    assert_eq!(text, format!("Avant ![](attachments/{name})après"));
    // Saved with the document, next to which nothing else was written.
    h.run_steps(8);
    let file = fs::read_to_string(dir.join("note.md"))?;
    assert!(file.contains(&format!("![](attachments/{name})")), "{file}");
    let beside: Vec<_> = fs::read_dir(&dir)?.collect::<Result<Vec<_>, _>>()?;
    assert_eq!(beside.len(), 2, "the document and its attachments folder");
    Ok(())
}

#[test]
fn a_document_without_a_file_refuses_a_pasted_picture_calmly() {
    let mut h = Harness::builder().with_size([800.0, 600.0]).build_ui_state(
        |ui, app: &mut App| app.ui(ui),
        App::new(Document::from_blocks(Vec::<feuillet_core::NewBlock>::new())),
    );
    h.run();
    let before = h.state().view.editor.doc().blocks().len();
    h.event(Event::PasteImage(Arc::new(picture())));
    h.run();
    assert!(h.state().notice().is_some_and(|n| n.contains("picture")));
    assert_eq!(h.state().view.editor.doc().blocks().len(), before);
    assert!(
        h.state()
            .view
            .editor
            .doc()
            .blocks()
            .iter()
            .all(|b| b.text.is_empty())
    );
}
