//! The first pages of a book and of a manuscript, and the table of contents, in each format.

use feuillet_interop::{Format, export};

use crate::no_images;

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

const TEXT: &str = "Motto.\n\n# One[^1]\n\nFirst.\n\n---\n\n## Part & more\n\nSecond.\n\n### Deep\n\nThird.\n\n\
                    # Two\n\nLast.\n\n[^1]: Note.\n";

fn bytes(properties: &str, text: &str, format: Format) -> Res<Vec<u8>> {
    let md = format!("---\ntitle: The <Lamps>\nauthor: A. Writer\n{properties}---\n\n{text}");
    Ok(export(&feuillet_md::read(&md), format, &no_images)?.bytes)
}

fn text(properties: &str, format: Format) -> Res<String> {
    Ok(String::from_utf8(bytes(properties, TEXT, format)?)?)
}

fn part(bytes: &[u8], name: &str) -> Res<String> {
    let mut pkg = craft_odf::Package::open(bytes, &craft_odf::Limits::default())?;
    Ok(String::from_utf8(pkg.read(name)?.ok_or("no such part")?)?)
}

/// The pages of an e-book, in order.
fn pages(bytes: &[u8]) -> Res<Vec<String>> {
    let mut epub = craft_epub::Epub::open(bytes)?;
    let paths: Vec<String> = epub.package.spine_paths().map(str::to_owned).collect();
    let mut out = Vec::new();
    for p in paths {
        out.push(String::from_utf8(epub.read(&p)?.ok_or("no page")?)?);
    }
    Ok(out)
}

#[test]
fn a_book_with_a_title_has_a_title_page_unless_told_not_to() -> Res {
    let with = text("layout: book\n", Format::Html)?;
    assert!(with.contains("<h1>The &lt;Lamps&gt;</h1>"), "{with}");
    assert!(with.contains("<p class=\"author\">A. Writer</p>"));
    for without in [
        "layout: book\ntitle-page: false\n",
        "",
        "title-page: true\n",
    ] {
        let html = text(without, Format::Html)?;
        assert!(!html.contains("<div class=\"title-page\">"), "{without}");
    }
    let tex = text("layout: book\n", Format::Latex)?;
    assert!(tex.contains("\\begin{titlepage}") && !tex.contains("\\tableofcontents"));
    let pages = pages(&bytes("layout: book\n", TEXT, Format::Epub)?)?;
    assert!(pages[0].contains("A. Writer") && !pages[0].contains("Motto."));
    assert!(pages[1].contains("Motto."));
    Ok(())
}

#[test]
fn a_heading_that_says_the_title_again_goes_to_the_title_page() -> Res {
    let count = |properties: &str, first: &str| -> Res<usize> {
        let html = bytes(
            properties,
            &format!("# {first}\n\nText.\n\n# Next\n\nMore.\n"),
            Format::Html,
        )?;
        Ok(String::from_utf8(html)?
            .matches("The &lt;Lamps&gt;</h1>")
            .count())
    };
    assert_eq!(count("layout: book\n", "The \\<Lamps>")?, 1);
    assert_eq!(count("layout: book\ntitle-page: no\n", "The \\<Lamps>")?, 1);
    let html = String::from_utf8(bytes(
        "layout: book\n",
        "# The \\<Lamps>[^1]\n\nText.\n\n[^1]: Kept.\n",
        Format::Html,
    )?)?;
    assert!(html.contains("Kept."), "a heading with a note stays");
    Ok(())
}

#[test]
fn the_contents_list_chapters_and_their_parts_without_notes() -> Res {
    let book = "lang: en\nlayout: book\ntoc: true\n";
    let tex = text(book, Format::Latex)?;
    assert!(tex.contains("\\tableofcontents"));
    assert!(
        tex.contains("\\chapter[{One}]{One\\textsuperscript{1}}"),
        "{tex}"
    );
    assert!(tex.contains("\\section{Part \\& more}"), "{tex}");

    let html = text(book, Format::Html)?;
    let list = html
        .split("<div class=\"contents\">")
        .nth(1)
        .ok_or("none")?;
    let list = list.split("</div>").next().unwrap_or_default();
    assert!(!list.contains("Deep"), "{list}");
    // Each address is that of a heading.
    let addresses: Vec<&str> = list
        .split("href=\"#")
        .skip(1)
        .filter_map(|s| s.split('"').next())
        .collect();
    assert_eq!(addresses.len(), 3);
    for a in addresses {
        assert!(html.contains(&format!("id=\"{a}\"")), "{a}");
    }

    let pages = pages(&bytes(book, TEXT, Format::Epub)?)?;
    assert!(pages[1].contains(">Part &amp; more</a>"), "{}", pages[1]);
    // Title page, contents, motto, then the chapters.
    assert!(pages[1].contains("href=\"ch4.xhtml#"));
    assert!(pages[3].contains("First.") && pages[4].contains("Last."));
    Ok(())
}

#[test]
fn word_and_opendocument_get_contents_they_can_update_with_numbered_pages() -> Res {
    let book = "layout: book\ntoc: true\n";
    let docx = bytes(book, TEXT, Format::Docx)?;
    let xml = part(&docx, "word/document.xml")?;
    assert!(xml.contains("TOC \\o") && xml.contains("w:dirty=\"true\""));
    assert_eq!(xml.matches("PAGEREF _Toc").count(), 3);
    assert!(xml.contains("w:footerReference") && xml.contains("w:titlePg"));
    let odt = bytes(book, TEXT, Format::Odt)?;
    let content = part(&odt, "content.xml")?;
    assert!(content.contains("<text:table-of-content"));
    assert_eq!(content.matches("text:reference-format=\"page\"").count(), 3);
    assert!(part(&odt, "styles.xml")?.contains("<text:page-number"));
    // Without headings there is nothing to list.
    let none = bytes(book, "Text.\n", Format::Docx)?;
    assert!(!part(&none, "word/document.xml")?.contains("TOC"));
    Ok(())
}

#[test]
fn a_manuscript_says_who_it_is_from_how_long_it_is_and_what_each_page_is_of() -> Res {
    let m = "lang: en\nlayout: manuscript\ntoc: true\ncontact:\n  - A. Real Name\n  - 1 Sample Street\n";
    let docx = bytes(m, TEXT, Format::Docx)?;
    let xml = part(&docx, "word/document.xml")?;
    for said in [
        "A. Real Name",
        "1 Sample Street",
        "About 1",
        "The &lt;Lamps&gt;",
    ] {
        assert!(xml.contains(said), "{said}");
    }
    assert!(xml.contains(">#<") && !xml.contains("* * *") && !xml.contains("TOC \\o"));
    let styles = part(&docx, "word/styles.xml")?;
    assert!(styles.contains("Times New Roman"));
    let odt = bytes(m, TEXT, Format::Odt)?;
    for (package, name) in [(&docx, "word/header1.xml"), (&odt, "styles.xml")] {
        assert!(part(package, name)?.contains("A. Writer / The &lt;Lamps&gt; / "));
    }
    let tex = text(m, Format::Latex)?;
    assert!(tex.contains("\\markright{A. Writer / The") && tex.contains("\\manuscriptchapter{One"));
    let html = text(m, Format::Html)?;
    assert!(html.contains("A. Real Name<br/>1 Sample Street") && html.contains("line-height:2"));
    Ok(())
}
