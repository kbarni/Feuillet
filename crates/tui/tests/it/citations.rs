//! Citations in the terminal: shown in the document's style, completed and inserted.

use crossterm::event::KeyCode;

use crate::{Bench, Res};

const BIB: &str =
    "@book{doe2019, author = {Doe, John}, title = {Vines}, publisher = {P}, year = {2019}}\n";

#[test]
fn citations_are_shown_and_their_source_under_the_caret() -> Res {
    let md = "---\nbibliography: refs.bib\n---\n\nDébut.\n\nVu [@doe2019, p. 4] et [@nobody].\n";
    let mut b = Bench::new(&[("a.md", md), ("refs.bib", BIB)])?;
    b.until(|b| b.shows("(Doe, 2019, p. 4)"));
    assert!(b.shows("[@nobody]"));
    b.key(KeyCode::Down);
    b.key(KeyCode::Down);
    b.key(KeyCode::End);
    assert!(b.shows("(Doe, 2019, p. 4)"));
    for _ in 0..14 {
        b.key(KeyCode::Left);
    }
    assert!(b.shows("[@doe2019, p. 4]"), "{}", b.screen());
    assert_eq!(b.text(), md);
    Ok(())
}

#[test]
fn insert_citation_asks_for_the_bibliography_then_lists_it() -> Res {
    let mut b = Bench::new(&[("a.md", "Vu\n"), ("refs.bib", BIB)])?;
    b.key(KeyCode::End);
    b.command("Insert citation");
    b.type_text("refs.bib\n");
    b.until(|b| b.shows("Doe (2019)"));
    b.key(KeyCode::Enter);
    let want = "---\nbibliography: refs.bib\n---\n\nVu [@doe2019]\n";
    assert_eq!(b.text(), want);
    Ok(())
}
