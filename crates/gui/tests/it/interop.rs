//! Export to DOCX and import from it, through the app: files written where asked, nothing overwritten.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use feuillet_gui::app::App;
use feuillet_gui::editor::HtmlClipboard;
use feuillet_interop::Format;
use feuillet_store::print::Printed;

type Res = Result<(), Box<dyn std::error::Error>>;

fn open(lib: &Path, file: Option<&str>) -> Harness<'static, App> {
    let app = App::with_library(Some(lib.to_path_buf()), file.map(|f| lib.join(f)), None);
    let mut h = Harness::builder()
        .with_size([1000.0, 600.0])
        // The library is read in the background, which may ask for more frames.
        .with_max_steps(40)
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    h.run();
    h
}

#[test]
fn an_exported_document_imports_back_as_a_new_markdown_file() -> Res {
    let dir = tempfile::tempdir()?;
    let note = "---\ntitle: Bilan\n---\n\n# Été\n\nDu **gras** et un [lien](https://example.org/).\n\n- [ ] à faire\n";
    fs::write(dir.path().join("bilan.md"), note)?;
    let out = tempfile::tempdir()?;
    let docx = out.path().join("bilan.docx");

    let mut h = open(dir.path(), Some("bilan.md"));
    h.state_mut().export_to(&docx, Format::Docx);
    h.state_mut().finish_exports();
    h.run();
    assert!(fs::metadata(&docx)?.len() > 0);
    assert!(h.state().notice().is_some_and(|n| n.contains("Exported")));
    assert_eq!(
        fs::read_to_string(dir.path().join("bilan.md"))?,
        note,
        "export leaves the source alone"
    );

    // Importing it lands in the library, next to the original, without overwriting it.
    let new = h.state_mut().import_from(&docx).ok_or("import failed")?;
    h.run();
    assert_eq!(new, dir.path().join("bilan 2.md"));
    assert_eq!(
        fs::read_to_string(&new)?,
        note,
        "the same Markdown comes back"
    );
    assert_eq!(fs::read_to_string(dir.path().join("bilan.md"))?, note);
    assert_eq!(h.state().document_path(), Some(new));
    Ok(())
}

#[test]
fn a_file_that_is_not_a_word_document_is_refused_calmly() -> Res {
    let dir = tempfile::tempdir()?;
    fs::write(dir.path().join("note.md"), "Texte\n")?;
    let bad = dir.path().join("faux.docx");
    fs::write(&bad, "pas un document")?;
    let mut h = open(dir.path(), Some("note.md"));
    assert!(h.state_mut().import_from(&bad).is_none());
    h.run();
    assert!(
        h.state()
            .notice()
            .is_some_and(|n| n.contains("Can't import"))
    );
    assert_eq!(h.state().document_path(), Some(dir.path().join("note.md")));
    let files = fs::read_dir(dir.path())?.count();
    assert_eq!(files, 2, "nothing was written");
    Ok(())
}

#[test]
fn a_pdf_export_writes_a_pdf_and_a_pdf_is_not_imported() -> Res {
    let dir = tempfile::tempdir()?;
    fs::write(dir.path().join("note.md"), "# Titre\n\nTexte accentué.\n")?;
    let out = tempfile::tempdir()?;
    let pdf = out.path().join("note.pdf");
    let mut h = open(dir.path(), Some("note.md"));
    h.state_mut().export_to(&pdf, Format::Pdf);
    h.state_mut().finish_exports();
    assert!(fs::read(&pdf)?.starts_with(b"%PDF-"));
    assert!(h.state_mut().import_from(&pdf).is_none());
    assert!(
        h.state()
            .notice()
            .is_some_and(|n| n.contains("Can't import"))
    );
    Ok(())
}

/// A 1×1 PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xff, 0xff, 0x3f,
    0x00, 0x05, 0xfe, 0x02, 0xfe, 0x0d, 0xef, 0x46, 0xb8, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

#[test]
fn an_export_takes_pictures_from_the_document_folder_and_says_which_are_missing() -> Res {
    let lib = tempfile::tempdir()?;
    let dir = lib.path().join("projet");
    fs::create_dir_all(dir.join("attachments"))?;
    fs::write(dir.join("attachments/fig.png"), PNG)?;
    fs::write(
        dir.join("article.md"),
        "![Figure](attachments/fig.png)\n\nEt ![perdue](attachments/absente.png).\n",
    )?;
    let out = tempfile::tempdir()?;
    let html = out.path().join("article.html");
    let mut h = open(lib.path(), Some("projet/article.md"));
    h.state_mut().export_to(&html, Format::Html);
    h.state_mut().finish_exports();
    h.run();
    let page = fs::read_to_string(&html)?;
    assert_eq!(page.matches("<img ").count(), 1);
    assert!(page.contains("perdue"));
    let notice = h.state().notice().unwrap_or_default().to_owned();
    assert!(
        notice.contains("Exported") && notice.contains("(1)"),
        "{notice}"
    );
    Ok(())
}

#[test]
fn a_web_page_imports_as_a_new_markdown_file() -> Res {
    let dir = tempfile::tempdir()?;
    fs::write(dir.path().join("note.md"), "Texte\n")?;
    let page = dir.path().join("page.htm");
    fs::write(
        &page,
        "<html><head><title>Page</title></head><body><h1>Bilan</h1><p>Un <em>mot</em>.</p></body></html>",
    )?;
    let mut h = open(dir.path(), Some("note.md"));
    let new = h.state_mut().import_from(&page).ok_or("import failed")?;
    h.run();
    assert_eq!(new, dir.path().join("page.md"));
    let text = fs::read_to_string(&new)?;
    assert!(
        text.contains("# Bilan") && text.contains("Un *mot*."),
        "{text}"
    );
    Ok(())
}

#[test]
fn an_import_puts_the_pictures_in_the_attachments_of_the_new_document() -> Res {
    let lib = tempfile::tempdir()?;
    fs::create_dir_all(lib.path().join("attachments"))?;
    fs::write(lib.path().join("attachments/fig.png"), PNG)?;
    let note = "![Figure](attachments/fig.png)\n\nFin.\n";
    fs::write(lib.path().join("article.md"), note)?;
    let out = tempfile::tempdir()?;
    let docx = out.path().join("reçu.docx");
    let mut h = open(lib.path(), Some("article.md"));
    h.state_mut().export_to(&docx, Format::Docx);
    h.state_mut().finish_exports();

    let other = tempfile::tempdir()?;
    let mut h = open(other.path(), None);
    let new = h.state_mut().import_from(&docx).ok_or("import failed")?;
    h.run();
    assert_eq!(fs::read(other.path().join("attachments/reçu.png"))?, PNG);
    let text = fs::read_to_string(&new)?;
    assert!(text.contains("](attachments/reçu.png)"), "{text}");
    let notice = h.state().notice().unwrap_or_default();
    assert!(!notice.contains("Not imported"), "{notice}");
    assert_eq!(fs::read_dir(out.path())?.count(), 1, "the source is alone");
    Ok(())
}

#[test]
fn pasted_pictures_are_copied_next_to_the_document() -> Res {
    let lib = tempfile::tempdir()?;
    fs::write(lib.path().join("note.md"), "")?;
    let mut h = open(lib.path(), Some("note.md"));
    let data: String = PNG.iter().map(|b| format!("%{b:02X}")).collect();
    let secret = lib.path().join("autre.png");
    fs::write(&secret, PNG)?;
    h.state_mut().html_clipboard = HtmlClipboard::Fixed(format!(
        "<p>Un <b>mot</b></p><p><img src=\"data:image/png,{data}\" alt=\"Vue\"></p>\
         <p><img src=\"file://{}\"></p>",
        secret.display()
    ));
    h.state_mut().view.focus();
    h.run();
    h.event(egui::Event::Paste("Un mot".to_owned()));
    h.run();
    let text = feuillet_md::write(h.state().view.editor.doc());
    assert!(text.contains("![Vue](attachments/image.png)"), "{text}");
    assert_eq!(fs::read(lib.path().join("attachments/image.png"))?, PNG);
    assert!(
        !text.contains("autre"),
        "files a page names aren't read: {text}"
    );
    Ok(())
}

#[test]
fn printing_gives_the_printer_a_pdf_and_says_only_what_went_wrong() -> Res {
    let dir = tempfile::tempdir()?;
    fs::write(dir.path().join("bilan.md"), "# Été\n\nDu texte.\n")?;
    let mut h = open(dir.path(), Some("bilan.md"));
    let mut print = |printer: feuillet_gui::interop::Printer| {
        h.state_mut().printer = printer;
        h.state_mut().print();
        h.state_mut().finish_exports();
        h.state().notice().map(str::to_owned)
    };
    let sent = print(|title, pdf| {
        let right = title == "bilan" && pdf.starts_with(b"%PDF");
        right
            .then_some(Printed::Sent)
            .ok_or(ErrorKind::InvalidData.into())
    });
    assert_eq!(sent, None);
    assert_eq!(print(|_, _| Ok(Printed::Cancelled)), None);
    let failed = print(|_, _| Err(std::io::Error::other("no paper")));
    assert!(failed.is_some_and(|n| n.contains("no paper")));
    let files = fs::read_dir(dir.path())?.count();
    assert_eq!(files, 1, "nothing is written next to the document");
    Ok(())
}

#[test]
fn a_book_in_several_files_is_exported_whole_and_says_what_it_misses() -> Res {
    let dir = tempfile::tempdir()?;
    let book = "# Début\n\n![[Chapitre]]\n\n![[Absent]]\n";
    fs::write(dir.path().join("livre.md"), book)?;
    fs::write(dir.path().join("Chapitre.md"), "Le chapitre.\n")?;
    let out = tempfile::tempdir()?;
    let html = out.path().join("livre.html");

    let mut h = open(dir.path(), Some("livre.md"));
    h.state_mut().export_to(&html, Format::Html);
    h.state_mut().finish_exports();
    h.run();
    assert!(fs::read_to_string(&html)?.contains("Le chapitre."));
    h.get_by_label_contains("left as written: Absent");
    assert_eq!(fs::read_to_string(dir.path().join("livre.md"))?, book);
    Ok(())
}
