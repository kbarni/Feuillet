//! ODT, HTML and LaTeX export: well-formed files that carry the text and name Feuillet as their writer.

use feuillet_core::{BlockKind, Document, NewBlock};
use feuillet_interop::{Format, export, import};

use crate::no_images;

fn doc() -> Document {
    let mut d = Document::from_blocks(vec![
        NewBlock::new(BlockKind::Heading(1), "Été & co"),
        NewBlock::new(BlockKind::Paragraph, "50 % de $x$ {a} #1 <b> \\fin"),
        NewBlock::new(
            BlockKind::ListItem {
                ordered: false,
                checked: Some(true),
            },
            "fait",
        ),
    ]);
    d.front_matter = Some("---\ntitle: Essai\nlang: fr\n---\n\n".into());
    d
}

fn text(format: Format) -> Result<String, Box<dyn std::error::Error>> {
    Ok(String::from_utf8(
        export(&doc(), format, &no_images)?.bytes,
    )?)
}

#[test]
fn every_export_names_feuillet_and_never_the_library_it_came_from()
-> Result<(), Box<dyn std::error::Error>> {
    for format in [
        Format::Docx,
        Format::Odt,
        Format::Html,
        Format::Latex,
        Format::Pdf,
        Format::Epub,
    ] {
        let bytes = export(&doc(), format, &no_images)?.bytes;
        let haystack = String::from_utf8_lossy(&bytes);
        assert!(!haystack.contains("WordCraft"), "{format:?}");
        // Zipped formats: the parts that name the writer.
        let part = match format {
            Format::Docx => Some("docProps/app.xml"),
            Format::Odt => Some("meta.xml"),
            Format::Epub => Some("OEBPS/content.opf"),
            _ => None,
        };
        if let Some(part) = part {
            let mut pkg = craft_odf::Package::open(&bytes, &craft_odf::Limits::default())?;
            let xml = String::from_utf8(pkg.read(part)?.ok_or(part)?)?;
            assert!(
                xml.contains("Feuillet") && !xml.contains("WordCraft"),
                "{format:?}: {xml}"
            );
        }
    }
    assert!(text(Format::Html)?.contains("content=\"Feuillet\""));
    assert!(text(Format::Latex)?.starts_with("% Written by Feuillet."));
    Ok(())
}

#[test]
fn html_and_latex_carry_the_text_safely() -> Result<(), Box<dyn std::error::Error>> {
    let html = text(Format::Html)?;
    assert!(html.contains("<html lang=\"fr\">"));
    assert!(html.contains("<title>Essai</title>"));
    assert!(html.contains("Été &amp; co"));
    assert!(html.contains("&lt;b&gt;"), "markup in the text is escaped");

    let tex = text(Format::Latex)?;
    assert!(tex.contains("\\begin{document}") && tex.contains("\\end{document}"));
    assert!(tex.contains("Été \\& co"));
    assert!(
        tex.contains("50 \\% de \\$x\\$ \\{a\\} \\#1"),
        "special characters are escaped: {tex}"
    );
    assert!(tex.contains("\\item[$\\boxtimes$] fait") && tex.contains("\\usepackage{amssymb}"));
    assert!(
        !tex.contains('☒'),
        "pdfLaTeX can't typeset the box character"
    );
    Ok(())
}

#[test]
fn word_opendocument_and_web_pages_are_the_formats_imported() {
    assert!(Format::Docx.imports() && Format::Odt.imports() && Format::Html.imports());
    for format in [Format::Pdf, Format::Latex, Format::Epub] {
        assert!(!format.imports());
        assert!(import(b"anything", format, &mut feuillet_interop::NoPictures).is_err());
    }
}

#[test]
fn a_web_page_has_feuillets_style_sheet_not_crafts() -> Result<(), Box<dyn std::error::Error>> {
    let page = text(Format::Html)?;
    assert_eq!(page.matches("<style>").count(), 1);
    assert!(
        !page.contains("Aptos") && !page.contains("Calibri"),
        "{page}"
    );
    assert!(page.contains("max-width:42em"));
    Ok(())
}

#[test]
fn table_columns_keep_their_alignment() -> Result<(), Box<dyn std::error::Error>> {
    let md = "| a | b | c |\n|---|:-:|--:|\n| 1 | 2 | 3 |\n";
    let doc = feuillet_md::read(md);
    let none = |_: &str| None;
    for format in [Format::Docx, Format::Odt] {
        let back = import(
            &export(&doc, format, &none)?.bytes,
            format,
            &mut feuillet_interop::NoPictures,
        )?
        .doc;
        assert_eq!(back.first().kind, doc.first().kind, "{format:?}");
    }
    // On a PDF page, a short text moves right when its wide column is centred or on the right.
    let pdf = |align: &str| {
        let wide = "une colonne assez large";
        let md = format!("| {wide} |\n|{align}|\n| x |\n");
        export(&feuillet_md::read(&md), Format::Pdf, &none).map(|e| e.bytes)
    };
    let (left, center, right) = (pdf("---")?, pdf(":-:")?, pdf("--:")?);
    assert!(left != center && center != right && left != right);
    assert_eq!(left, pdf("---")?, "the same document gives the same file");
    Ok(())
}

#[test]
fn merged_cells_go_in_every_format_and_come_back() -> Result<(), Box<dyn std::error::Error>> {
    let md = "\
+------+-------------+
| Plot | Yield       |
|      +------+------+
|      | 2025 | 2026 |
+======+======+======+
| A    | 8    | 9    |
+------+------+------+
| all of them | c    |
+-------------+------+
";
    let doc = feuillet_md::read(md);
    let none = |_: &str| None;
    let merged = |doc: &feuillet_core::Document| match &doc.first().kind {
        feuillet_core::BlockKind::Table(t) => t.merged.clone(),
        _ => vec![],
    };
    assert_eq!(merged(&doc).len(), 3);
    for format in [Format::Docx, Format::Odt, Format::Html] {
        let bytes = export(&doc, format, &none)?.bytes;
        let back = import(&bytes, format, &mut feuillet_interop::NoPictures)?.doc;
        assert_eq!(merged(&back), merged(&doc), "{format:?}");
        assert_eq!(back.first().text, doc.first().text, "{format:?}");
    }
    let tex = String::from_utf8(export(&doc, Format::Latex, &none)?.bytes)?;
    assert!(tex.contains("\\multirow{2}") && tex.contains("\\multicolumn{2}"));
    assert!(!tex.contains('\u{e9a6}'), "the marker is taken out");
    assert!(export(&doc, Format::Pdf, &none)?.bytes.starts_with(b"%PDF"));
    Ok(())
}
