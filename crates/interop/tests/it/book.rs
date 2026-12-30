//! The book layout (`layout: book`): what a novel needs, in each format, and nothing for other documents.

use feuillet_interop::{Format, Problem, export};

use crate::no_images;

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

const TEXT: &str = "Motto.\n\n# One\n\nFirst.\n\nSecond.\n\n- item\n\nThird.\n\n---\n\nFourth.\n\nFifth.\n\n\
                    ## Part\n\nSixth.\n\n# Two\n\nSeventh.\n";

fn bytes(layout: &str, format: Format) -> Res<Vec<u8>> {
    let md = format!("---\ntitle: T\nlang: en\n{layout}---\n\n{TEXT}");
    Ok(export(&feuillet_md::read(&md), format, &no_images)?.bytes)
}

fn part(bytes: &[u8], name: &str) -> Res<String> {
    let mut pkg = craft_odf::Package::open(bytes, &craft_odf::Limits::default())?;
    Ok(String::from_utf8(pkg.read(name)?.ok_or("no such part")?)?)
}

/// The `open…close` piece of `xml` around `text`.
fn around<'a>(xml: &'a str, text: &str, open: &str, close: &str) -> Res<&'a str> {
    let at = xml
        .find(text)
        .ok_or_else(|| format!("{text} isn't in {xml}"))?;
    let start = xml[..at].rfind(open).ok_or("no start")?;
    let end = xml[at..].find(close).ok_or("no end")?;
    Ok(&xml[start..at + end])
}

#[test]
fn a_word_file_has_the_styles_of_a_book() -> Res {
    let file = bytes("layout: book\n", Format::Docx)?;
    let xml = part(&file, "word/document.xml")?;
    for (text, style) in [
        ("First.", "BookFirst"),
        ("Second.", "BookText"),
        ("Third.", "BookFirst"),
        ("* * *", "BookScene"),
        ("Fourth.", "BookFirst"),
        ("Fifth.", "BookText"),
        ("Sixth.", "BookFirst"),
    ] {
        let p = around(&xml, text, "<w:p>", "</w:p>")?;
        assert!(p.contains(&format!("\"{style}\"")), "{text}: {p}");
    }
    let styles = part(&file, "word/styles.xml")?;
    let heading = around(&styles, "w:styleId=\"Heading1\"", "<w:style ", "</w:style>")?;
    assert!(heading.contains("w:pageBreakBefore"), "{heading}");
    let text = around(&styles, "w:styleId=\"BookText\"", "<w:style ", "</w:style>")?;
    assert!(text.contains("w:firstLine="), "{text}");
    assert!(part(&file, "word/settings.xml")?.contains("w:autoHyphenation"));
    Ok(())
}

#[test]
fn an_opendocument_file_has_them_too() -> Res {
    let file = bytes("layout: book\n", Format::Odt)?;
    let content = part(&file, "content.xml")?;
    // The style of a paragraph, through its automatic style.
    let style_of = |text: &str, tag: &str| -> Res<String> {
        let p = around(&content, text, &format!("<text:{tag} "), "</text:")?;
        let name = p.split("text:style-name=\"").nth(1).ok_or("no style")?;
        let name = name.split('"').next().unwrap_or_default();
        let auto = around(
            &content,
            &format!("style:name=\"{name}\""),
            "<style:style ",
            "</style:style>",
        )?;
        Ok(auto.to_owned())
    };
    assert!(style_of(">Second.", "p")?.contains("\"BookText\""));
    assert!(style_of(">Second.", "p")?.contains("fo:hyphenate=\"true\""));
    assert!(style_of(">Fourth.", "p")?.contains("\"BookFirst\""));
    assert!(style_of(">* * *", "p")?.contains("\"BookScene\""));
    assert!(style_of(">Two", "h")?.contains("fo:break-before=\"page\""));
    assert!(!style_of(">Part", "h")?.contains("fo:break-before"));
    let styles = part(&file, "styles.xml")?;
    let text = around(
        &styles,
        "style:name=\"BookText\"",
        "<style:style ",
        "</style:style>",
    )?;
    assert!(text.contains("fo:text-indent"), "{text}");
    Ok(())
}

#[test]
fn an_e_book_indents_what_follows_a_paragraph() -> Res {
    let bytes = bytes("layout: book\n", Format::Epub)?;
    let mut epub = craft_epub::Epub::open(&bytes)?;
    let paths: Vec<String> = epub.package.spine_paths().map(str::to_owned).collect();
    // After the title page and the text before the first chapter.
    let chapter = String::from_utf8(epub.read(&paths[2])?.ok_or("no chapter")?)?;
    for line in [
        "<p class=\"first\">First.</p>",
        "<p>Second.</p>",
        "<p class=\"first\">Third.</p>",
        "<p class=\"scene\">* * *</p>",
        "<p class=\"first\">Fourth.</p>",
        "<p>Fifth.</p>",
    ] {
        assert!(chapter.contains(line), "{line} isn't in {chapter}");
    }
    assert!(!chapter.contains("<hr"));
    Ok(())
}

#[test]
fn a_latex_book_has_chapters() -> Res {
    let tex = String::from_utf8(bytes("layout: book\n", Format::Latex)?)?;
    assert!(tex.contains("\\documentclass{book}"));
    assert!(
        tex.contains("\\chapter*{One}") && tex.contains("\\section*{Part}"),
        "{tex}"
    );
    assert!(tex.contains("* * *") && !tex.contains("\\rule"), "{tex}");
    Ok(())
}

#[test]
fn a_web_page_has_scene_breaks_and_the_style_of_a_book() -> Res {
    let html = String::from_utf8(bytes("layout: book\n", Format::Html)?)?;
    assert!(html.contains("* * *") && !html.contains("<hr>"), "{html}");
    assert!(html.contains("text-indent"));
    Ok(())
}

#[test]
fn a_report_is_as_before_and_an_unknown_layout_is_one_that_says_so() -> Res {
    for format in [
        Format::Html,
        Format::Latex,
        Format::Pdf,
        Format::Docx,
        Format::Odt,
    ] {
        let plain = bytes("", format)?;
        // Word and OpenDocument: the parts that hold the document, as the package has the time in it.
        let same = |other: &[u8]| -> Res<bool> {
            let parts: &[&str] = match format {
                Format::Docx => &["word/document.xml", "word/styles.xml", "word/settings.xml"],
                Format::Odt => &["content.xml", "styles.xml"],
                _ => return Ok(plain == other),
            };
            for name in parts {
                if part(&plain, name)? != part(other, name)? {
                    return Ok(false);
                }
            }
            Ok(true)
        };
        assert!(same(&bytes("layout: report\n", format)?)?, "{format:?}");
        assert!(same(&bytes("layout: folio\n", format)?)?, "{format:?}");
        assert!(!same(&bytes("layout: Book\n", format)?)?, "{format:?}");
    }
    let doc = feuillet_md::read("---\nlayout: folio\n---\n\nText.\n");
    let problems = export(&doc, Format::Html, &no_images)?.problems;
    assert_eq!(problems, [Problem::UnknownLayout("folio".into())]);
    Ok(())
}
