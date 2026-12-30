//! A document made of several files.

use std::fs;

use feuillet_core::Document;
use feuillet_store::book::whole;

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn library(files: &[(&str, &str)]) -> Res<tempfile::TempDir> {
    let dir = tempfile::tempdir()?;
    for (name, text) in files {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().ok_or("no folder")?)?;
        fs::write(path, text)?;
    }
    Ok(dir)
}

fn made(dir: &tempfile::TempDir, name: &str) -> Res<(String, Vec<String>)> {
    let path = dir.path().join(name);
    let doc: Document = feuillet_md::read(&fs::read_to_string(&path)?);
    let w = whole(&doc, &path, Some(dir.path()));
    Ok((feuillet_md::write(&w.doc), w.missing))
}

#[test]
fn a_line_that_names_a_document_is_replaced_by_it() -> Res {
    let dir = library(&[
        (
            "Book.md",
            "---\ntitle: T\n---\n\nMotto.\n\n![[One]]\n\n![[parts/Two]]\n\nEnd.\n",
        ),
        ("One.md", "---\ntitle: draft\n---\n\n# One\n\nText.\n"),
        (
            "parts/Two.md",
            "# Two\n\n![A lamp](img/a.png)\n\n![[Three]]\n",
        ),
        ("parts/Three.md", "Three.\n"),
        ("parts/img/a.png", "a picture"),
    ])?;
    let (text, missing) = made(&dir, "Book.md")?;
    assert_eq!(
        text,
        "---\ntitle: T\n---\n\nMotto.\n\n# One\n\nText.\n\n# Two\n\n![A lamp](parts/img/a.png)\n\nThree.\n\nEnd.\n"
    );
    assert!(missing.is_empty());
    Ok(())
}

#[test]
fn only_a_line_of_its_own_with_a_whole_document_stands_for_it() -> Res {
    let text = "See ![[One]] here.\n\n- ![[One]]\n\n[[One]]\n\n![[One#Part]]\n\n![[plot.png]]\n";
    let dir = library(&[("Book.md", text), ("One.md", "One.\n")])?;
    assert_eq!(made(&dir, "Book.md")?, (text.to_owned(), vec![]));
    Ok(())
}

#[test]
fn a_document_not_found_or_that_holds_itself_is_left_as_written_and_named() -> Res {
    let dir = library(&[
        ("Book.md", "![[One]]\n\n![[Nowhere]]\n"),
        ("One.md", "One.\n\n![[Book]]\n"),
    ])?;
    let (text, missing) = made(&dir, "Book.md")?;
    assert_eq!(text, "One.\n\n![[Book]]\n\n![[Nowhere]]\n");
    assert_eq!(missing, ["Book", "Nowhere"]);
    Ok(())
}

#[test]
fn the_notes_of_two_documents_stay_apart() -> Res {
    let chapter = |n: &str| format!("**{n}**[^1] and *more*[^1].\n\n[^1]: Note {n}.\n");
    let (one, two) = (chapter("One"), chapter("Two"));
    let dir = library(&[
        ("Book.md", "![[One]]\n\n![[Two]]\n"),
        ("One.md", &one),
        ("Two.md", &two),
    ])?;
    let (text, _) = made(&dir, "Book.md")?;
    assert!(text.contains(&one), "{text}");
    assert!(
        text.contains("**Two**[^1-2] and *more*[^1-2].\n\n[^1-2]: Note Two."),
        "{text}"
    );
    Ok(())
}
