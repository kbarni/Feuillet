//! EPUB export: a valid package whose chapters, table of contents, pictures and notes follow the
//! document.

use feuillet_interop::{Format, export};

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// A 1×1 PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xff, 0xff, 0x3f,
    0x00, 0x05, 0xfe, 0x02, 0xfe, 0x0d, 0xef, 0x46, 0xb8, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

const BIB: &str = "@book{doe2019, author = {Doe, John}, title = {Vineyard Water Relations}, \
                   publisher = {Example Press}, year = {2019}}";

fn files(dest: &str) -> Option<Vec<u8>> {
    match dest {
        "attachments/fig.png" => Some(PNG.to_vec()),
        "refs.bib" => Some(BIB.as_bytes().to_vec()),
        _ => None,
    }
}

const BOOK: &str = "---\ntitle: Essai & « test »\nauthor: A. Auteur\nlang: fr\n\
                    bibliography: refs.bib\ncsl: chicago-notes\n---\n\n\
                    Avant-propos, 3 < 4 & co.\n\n# Un\n\nTexte [@doe2019].\n\n- a\n  - b\n- c\n\n\
                    ## Section\n\n![Figure](attachments/fig.png)\n\n# Deux\n\nFin.\n";

fn book() -> Res<Vec<u8>> {
    Ok(export(&feuillet_md::read(BOOK), Format::Epub, &files)?.bytes)
}

/// The text of a chapter, tags removed and entities decoded.
fn text(xml: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in xml.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            c if !tag => out.push(c),
            _ => {}
        }
    }
    craft_xml::unescape(&out)
}

#[test]
fn chapters_start_at_level_one_headings_and_are_well_formed() -> Res {
    let bytes = book()?;
    let mut epub = craft_epub::Epub::open(&bytes)?;
    assert_eq!(epub.package.title, "Essai & « test »");
    assert_eq!(epub.package.creators, ["A. Auteur"]);
    let paths: Vec<String> = epub.package.spine_paths().map(str::to_owned).collect();
    assert_eq!(paths.len(), 3, "{paths:?}");
    let mut chapters = Vec::new();
    for p in &paths {
        let xml = epub.read(p)?.ok_or("missing chapter")?;
        craft_xml::parse(&xml).map_err(|e| format!("{p}: {e:?}"))?;
        chapters.push(text(&String::from_utf8(xml)?));
    }
    assert!(
        chapters[0].contains("Avant-propos, 3 < 4 & co."),
        "{}",
        chapters[0]
    );
    assert!(chapters[1].contains("Un") && chapters[1].contains("Section"));
    assert!(chapters[2].contains("Deux") && chapters[2].contains("Fin."));
    Ok(())
}

#[test]
fn the_table_of_contents_follows_the_headings() -> Res {
    let bytes = book()?;
    let mut epub = craft_epub::Epub::open(&bytes)?;
    let toc = epub.toc()?;
    let entries: Vec<(&str, u8)> = toc.iter().map(|e| (e.label.as_str(), e.level)).collect();
    assert_eq!(entries, [("Un", 1), ("Section", 2), ("Deux", 1)]);
    // Each entry points at its heading in its chapter.
    for e in &toc {
        let path = e.path.as_deref().ok_or("no target")?;
        let id = e.fragment.as_deref().ok_or("no fragment")?;
        let xml = String::from_utf8(epub.read(path)?.ok_or("missing")?)?;
        let at = xml.find(&format!("id=\"{id}\"")).ok_or("no anchor")?;
        assert!(xml[at..].contains(&e.label));
    }
    Ok(())
}

#[test]
fn pictures_are_files_of_the_book_and_citations_are_footnotes() -> Res {
    let bytes = book()?;
    let mut epub = craft_epub::Epub::open(&bytes)?;
    let paths: Vec<String> = epub.package.spine_paths().map(str::to_owned).collect();
    let ch = String::from_utf8(epub.read(&paths[1])?.ok_or("missing")?)?;
    let src = ch
        .split("<img src=\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .ok_or("no picture")?;
    assert_eq!(epub.read_href(&paths[1], src)?.as_deref(), Some(PNG));
    assert!(ch.contains("epub:type=\"noteref\"") && ch.contains("epub:type=\"footnote\""));
    assert!(text(&ch).contains("Vineyard Water Relations"));
    // The nested list sits inside its item.
    assert!(ch.contains("<li>a<ul><li>b</li></ul>"), "{ch}");
    Ok(())
}
