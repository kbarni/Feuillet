//! Export to DOCX and import from it, through the app: files written where asked, nothing overwritten.

use std::fs;
use std::path::Path;

use egui_kittest::Harness;
use feuillet_gui::app::App;
use feuillet_interop::Format;

type Res = Result<(), Box<dyn std::error::Error>>;

fn open(lib: &Path, file: Option<&str>) -> Harness<'static, App> {
    let app = App::with_library(Some(lib.to_path_buf()), file.map(|f| lib.join(f)), None);
    let mut h = Harness::builder()
        .with_size([1000.0, 600.0])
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
    assert!(fs::read(&pdf)?.starts_with(b"%PDF-"));
    assert!(h.state_mut().import_from(&pdf).is_none());
    assert!(
        h.state()
            .notice()
            .is_some_and(|n| n.contains("Can't import"))
    );
    Ok(())
}
