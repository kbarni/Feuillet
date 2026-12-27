//! Images in exports: the picture goes in the file, at the width its attributes give; an image that can't
//! be loaded is reported and shown as its alt text.

use feuillet_interop::{Format, Problem, export, import, load_from};

use crate::no_images;

/// A 40×20 PNG.
pub const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x28, 0x00, 0x00, 0x00, 0x14, 0x08, 0x02, 0x00, 0x00, 0x00, 0x70, 0x24, 0xe8,
    0xec, 0x00, 0x00, 0x00, 0x27, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x3c, 0x61, 0x23, 0xc7,
    0x30, 0x10, 0x80, 0x89, 0x61, 0x80, 0xc0, 0xa8, 0xc5, 0xa3, 0x16, 0x8f, 0x5a, 0x3c, 0x6a, 0xf1,
    0xa8, 0xc5, 0xa3, 0x16, 0x8f, 0x5a, 0x3c, 0x6a, 0x31, 0xfd, 0x01, 0x00, 0x7a, 0xf7, 0x01, 0x4a,
    0x3d, 0x37, 0xda, 0x0c, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

fn fig(dest: &str) -> Option<Vec<u8>> {
    (dest == "attachments/fig.png").then(|| PNG.to_vec())
}

fn missing(problems: &[Problem]) -> usize {
    problems
        .iter()
        .map(|p| match p {
            Problem::MissingImages(n) => *n,
            _ => 0,
        })
        .sum()
}

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn html(md: &str, load: &dyn Fn(&str) -> Option<Vec<u8>>) -> Res<(String, usize)> {
    let out = export(&feuillet_md::read(md), Format::Html, load)?;
    Ok((String::from_utf8(out.bytes)?, missing(&out.problems)))
}

const FIGURE: &str =
    "Avant.\n\n![Conductance stomatique](attachments/fig.png){#fig:gs width=50%}\n\nAprès.\n";

#[test]
fn a_figure_goes_in_the_file_with_its_caption_and_without_its_attributes() -> Res {
    let doc = feuillet_md::read(FIGURE);
    for format in [Format::Docx, Format::Odt, Format::Html, Format::Pdf] {
        let out = export(&doc, format, &fig)?;
        assert_eq!(missing(&out.problems), 0, "{format:?}");
    }
    // The Word file holds a picture: reading it back finds one.
    let docx = export(&doc, Format::Docx, &fig)?.bytes;
    assert_eq!(
        import(&docx, Format::Docx, &mut feuillet_interop::NoPictures)?
            .losses
            .images,
        1
    );
    let back =
        feuillet_md::write(&import(&docx, Format::Docx, &mut feuillet_interop::NoPictures)?.doc);
    assert!(back.contains("Conductance stomatique"), "{back}");
    assert!(!back.contains("{#fig"), "{back}");

    let (page, _) = html(FIGURE, &fig)?;
    assert_eq!(page.matches("<img src=\"data:image/png;base64,").count(), 1);
    assert!(page.contains("Conductance stomatique"));
    assert!(!page.contains("{#fig") && !page.contains("width=50%"));
    // The PDF holds an image object, and none when the picture is missing.
    let images = |b: &[u8]| String::from_utf8_lossy(b).matches("/Subtype/Image").count();
    assert!(images(&export(&doc, Format::Pdf, &fig)?.bytes) > 0);
    assert_eq!(images(&export(&doc, Format::Pdf, &no_images)?.bytes), 0);
    Ok(())
}

#[test]
fn the_width_attribute_scales_the_picture() -> Res {
    let width = |w: &str| -> Res<f32> {
        let (page, _) = html(&format!("![x](attachments/fig.png){{width={w}}}\n"), &fig)?;
        let at = page.find(" width=\"").ok_or("no width")? + 8;
        Ok(page[at..].split('"').next().unwrap_or("").parse::<f32>()?)
    };
    let half = width("50%")?;
    assert!((width("25%")? * 2.0 - half).abs() <= 1.0);
    assert!(width("100%")? > half);
    Ok(())
}

#[test]
fn an_image_that_cant_be_loaded_is_counted_and_shown_as_its_alt_text() -> Res {
    let md = "Voir ![absente](attachments/nope.png){width=3cm}, ![distante](https://example.org/a.png) \
              et ![icône](attachments/fig.png).\n";
    let (page, missing) = html(md, &fig)?;
    assert_eq!(missing, 2);
    assert!(page.contains("absente") && page.contains("distante"));
    assert!(!page.contains("width=3cm"));
    assert_eq!(page.matches("<img ").count(), 1);
    // Inline images aren't figures: no caption line.
    assert_eq!(page.matches("icône").count(), 1);
    Ok(())
}

#[test]
fn pictures_load_from_the_document_folder_only() -> Res {
    let root = tempfile::tempdir()?;
    let dir = root.path().join("notes");
    std::fs::create_dir_all(dir.join("attachments"))?;
    std::fs::write(dir.join("attachments/fig.png"), PNG)?;
    std::fs::write(root.path().join("outside.png"), PNG)?;
    let md =
        "![a](attachments/fig.png) ![b](../outside.png) ![c](attachments/../attachments/fig.png)\n";
    let (page, missing) = html(md, &load_from(&dir))?;
    assert_eq!(missing, 1);
    assert_eq!(page.matches("<img ").count(), 2);
    Ok(())
}

const IN_TABLE: &str = "| Nom | Image |\n|---|---|\n| Une | avant ![coupe $x$](attachments/fig.png){width=90%} après |\n\
                        | Deux | ![absente](attachments/nope.png){width=3cm} |\n";

#[test]
fn a_picture_in_a_table_cell_goes_in_every_format() -> Res {
    let doc = feuillet_md::read(IN_TABLE);
    let holds = |bytes: &[u8], what: &[u8]| bytes.windows(what.len()).any(|w| w == what);
    for format in [Format::Docx, Format::Odt, Format::Epub] {
        // File names in a ZIP are as they are.
        let with = export(&doc, format, &fig)?.bytes;
        let without = export(&doc, format, &no_images)?.bytes;
        assert!(holds(&with, b".png"), "{format:?}");
        assert!(!holds(&without, b".png"), "{format:?}");
    }
    let (page, absent) = html(IN_TABLE, &fig)?;
    assert_eq!((page.matches("<img ").count(), absent), (1, 1));
    assert!(page.contains("avant") && page.contains("après") && page.contains("absente"));
    assert!(!page.contains("width=90%") && !page.contains("width=3cm"));
    let tex = String::from_utf8(export(&doc, Format::Latex, &fig)?.bytes)?;
    assert!(tex.contains("\\includegraphics") && tex.contains("attachments/fig.png"));
    let pdf = export(&doc, Format::Pdf, &fig)?.bytes;
    let without = export(&doc, Format::Pdf, &no_images)?.bytes;
    assert!(holds(&pdf, b"/Subtype/Image") && !holds(&without, b"/Subtype/Image"));
    Ok(())
}

#[test]
fn pictures_in_a_table_leave_room_for_the_other_columns() -> Res {
    let width = |cols: usize| -> Res<f32> {
        let cell = "![x](attachments/fig.png){width=100%} |";
        let md = format!(
            "|{}\n|{}\n|{}\n",
            " a |".repeat(cols),
            "---|".repeat(cols),
            cell.repeat(cols)
        );
        let (page, _) = html(&md, &fig)?;
        assert_eq!(page.matches("<img ").count(), cols);
        let at = page.find(" width=\"").ok_or("no width")? + 8;
        Ok(page[at..].split('"').next().unwrap_or("").parse::<f32>()?)
    };
    let (one, four) = (width(1)?, width(4)?);
    assert!(four * 4.0 <= one, "{one} {four}");
    Ok(())
}

#[test]
fn a_damaged_picture_does_not_stop_a_pdf() -> Res {
    let damaged = |_: &str| Some(PNG[..PNG.len() / 2].to_vec());
    let out = export(&feuillet_md::read(FIGURE), Format::Pdf, &damaged)?;
    assert!(out.bytes.starts_with(b"%PDF"));
    assert_eq!(missing(&out.problems), 1);
    Ok(())
}
