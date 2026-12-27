//! Citations in exports: rendered in the document's style, the bibliography where `::: {#refs}` stands,
//! and what can't be cited reported and left as written.

use feuillet_interop::{Format, Problem, export};

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Made-up works.
const BIB: &str = r"
@article{smith2020,
  author = {Smith, Anna and Martin, Paul and Durand, Claire},
  title = {Stomatal conductance under drought},
  journal = {Journal of Plant Physiology},
  year = {2020}, volume = {12}, pages = {100--120}
}
@book{doe2019,
  author = {Doe, John},
  title = {Vineyard Water Relations},
  publisher = {Example Press}, address = {Bordeaux}, year = {2019}
}
";

fn files(dest: &str) -> Option<Vec<u8>> {
    (dest == "refs.bib").then(|| BIB.as_bytes().to_vec())
}

fn doc(front: &str, body: &str) -> String {
    format!("---\ntitle: Essai\n{front}---\n\n{body}")
}

/// The exported page's text, tags removed, and the problems.
fn html(md: &str) -> Res<(String, Vec<Problem>)> {
    let out = export(&feuillet_md::read(md), Format::Html, &files)?;
    let page = String::from_utf8(out.bytes)?;
    let body = page.split("<body").nth(1).unwrap_or_default();
    let mut text = String::new();
    let mut tag = false;
    for c in body.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            c if !tag => text.push(c),
            _ => {}
        }
    }
    Ok((text.replace("&amp;", "&"), out.problems))
}

const BODY: &str = "Vu [voir @smith2020, p. 4; @doe2019], et @smith2020 dit [-@doe2019]. \
                    Inconnu [@nobody]. Écrire à a@b.org.\n\n# Références\n\n::: {#refs}\n:::\n\nFin.\n";

#[test]
fn citations_are_rendered_and_the_bibliography_stands_where_refs_is() -> Res {
    let (text, problems) = html(&doc("bibliography: refs.bib\n", BODY))?;
    assert_eq!(problems, [Problem::UnknownCitations(vec!["nobody".into()])]);
    assert!(
        !text.contains("@smith2020") && !text.contains("@doe2019"),
        "{text}"
    );
    assert!(
        text.contains("[@nobody]") && text.contains("a@b.org"),
        "{text}"
    );
    assert!(!text.contains("#refs"), "{text}");
    // The bibliography is between its heading and what follows the refs block.
    let heading = text.find("Références").ok_or("no heading")?;
    let end = text.find("Fin.").ok_or("no end")?;
    for title in [
        "Vineyard Water Relations",
        "Stomatal conductance under drought",
    ] {
        let at = text.find(title).ok_or(title)?;
        assert!(heading < at && at < end, "{title}: {text}");
    }
    // The prefix and the locator are inside the citation.
    let cite = &text[..heading];
    assert!(cite.contains("(voir ") && cite.contains("4"), "{cite}");
    Ok(())
}

#[test]
fn what_is_written_around_each_work_of_a_group_is_kept() -> Res {
    let body = "[voir @doe2019, pour un; mais @smith2020, pour deux].\n";
    for style in ["apa", "ieee", "chicago-notes"] {
        let front = format!("bibliography: refs.bib\ncsl: {style}\n");
        let (text, _) = html(&doc(&front, body))?;
        for part in ["oir", "pour un", "mais", "pour deux"] {
            assert_eq!(text.matches(part).count(), 1, "{part} in {style}: {text}");
        }
    }
    let (text, _) = html(&doc("bibliography: refs.bib\n", body))?;
    let (one, but) = (text.find("pour un"), text.find("mais"));
    assert!(text.find("Doe") < one, "{text}");
    assert!(but < text.find("Smith"), "{text}");
    Ok(())
}

#[test]
fn without_a_refs_block_the_bibliography_goes_at_the_end_under_its_title() -> Res {
    let body = "Vu [@doe2019].\n\nFin.\n";
    let (text, _) = html(&doc(
        "bibliography: refs.bib\nreference-section-title: Bibliographie\n",
        body,
    ))?;
    let end = text.find("Fin.").ok_or("no end")?;
    let title = text.find("Bibliographie").ok_or("no title")?;
    let entry = text.rfind("Vineyard Water Relations").ok_or("no entry")?;
    assert!(end < title && title < entry, "{text}");
    Ok(())
}

#[test]
fn without_a_bibliography_citations_stay_as_written_and_are_reported() -> Res {
    let (text, problems) = html(&doc("", "Vu [@doe2019] et [@smith2020].\n"))?;
    assert!(text.contains("[@doe2019]") && text.contains("[@smith2020]"));
    assert_eq!(problems, [Problem::NoBibliography(2)]);
    let (_, problems) = html(&doc("bibliography: absent.bib\n", "Vu [@doe2019].\n"))?;
    assert!(
        problems
            .iter()
            .any(|p| matches!(p, Problem::Bibliography { file, .. } if file == "absent.bib")),
        "{problems:?}"
    );
    Ok(())
}

#[test]
fn an_unknown_style_is_reported_and_the_default_one_used() -> Res {
    let md = |csl: &str| {
        doc(
            &format!("bibliography: refs.bib\n{csl}"),
            "Vu [@doe2019].\n",
        )
    };
    let (default, _) = html(&md(""))?;
    let (unknown, problems) = html(&md("csl: no-such-style\n"))?;
    assert_eq!(problems, [Problem::UnknownStyle("no-such-style".into())]);
    assert_eq!(default, unknown);
    Ok(())
}

#[test]
fn the_style_and_the_language_change_the_output() -> Res {
    let md = |front: &str| {
        doc(
            &format!("bibliography: refs.bib\n{front}"),
            "Vu [@smith2020].\n",
        )
    };
    let (english, _) = html(&md("csl: chicago-author-date\n"))?;
    let (french, _) = html(&md("csl: chicago-author-date\nlang: fr-FR\n"))?;
    assert!(english.contains("and Claire Durand"), "{english}");
    assert!(french.contains("et Claire Durand"), "{french}");
    // A numeric style cites by number, even a year-only citation.
    let (ieee, _) = html(&doc(
        "bibliography: refs.bib\ncsl: ieee\n",
        "Vu [@smith2020] et [-@doe2019].\n",
    ))?;
    assert!(
        ieee.contains("[1]") && ieee.contains("[2]") && !ieee.contains("(2019)"),
        "{ieee}"
    );
    Ok(())
}

#[test]
fn a_note_style_writes_footnotes_and_keeps_the_author_in_prose() -> Res {
    let md = doc(
        "bibliography: refs.bib\ncsl: chicago-notes\n",
        "Vu [voir @doe2019]. Puis @smith2020 dit.\n",
    );
    let (text, _) = html(&md)?;
    // In the text: the author of the prose citation, not the titles.
    let sentence = text.lines().find(|l| l.contains("Vu")).ok_or("no text")?;
    assert!(
        sentence.contains("Smith et al.") && !sentence.contains("Vineyard"),
        "{text}"
    );
    assert!(
        sentence.starts_with("Vu1."),
        "the note mark follows the word: {sentence}"
    );
    // The notes come at the end, each starting with a capital.
    assert!(text.contains("1. Voir John Doe"), "{text}");
    // The Word file holds them as real footnotes.
    let docx = export(&feuillet_md::read(&md), Format::Docx, &files)?.bytes;
    let mut pkg = craft_odf::Package::open(&docx, &craft_odf::Limits::default())?;
    let xml = String::from_utf8(pkg.read("word/footnotes.xml")?.ok_or("no footnotes")?)?;
    assert!(xml.contains("Vineyard Water Relations"), "{xml}");
    Ok(())
}

#[test]
fn a_citation_in_a_footnote_is_written_in_that_note() -> Res {
    let md = doc(
        "bibliography: refs.bib\ncsl: chicago-notes\n",
        "Vu[^a].\n\n[^a]: Selon [@doe2019].\n",
    );
    let docx = export(&feuillet_md::read(&md), Format::Docx, &files)?.bytes;
    let mut pkg = craft_odf::Package::open(&docx, &craft_odf::Limits::default())?;
    let xml = String::from_utf8(pkg.read("word/footnotes.xml")?.ok_or("no footnotes")?)?;
    assert!(xml.contains("Vineyard Water Relations"), "{xml}");
    assert!(
        !xml.contains("<w:footnoteReference "),
        "no note in a note: {xml}"
    );
    Ok(())
}

#[test]
fn footnotes_written_by_a_note_style_come_back_as_markdown_footnotes() -> Res {
    let md = doc(
        "bibliography: refs.bib\ncsl: chicago-notes\n",
        "Vu [@doe2019]. Puis [@smith2020].\n",
    );
    for format in [Format::Docx, Format::Odt] {
        let bytes = export(&feuillet_md::read(&md), format, &files)?.bytes;
        let back = feuillet_interop::import(&bytes, format, &mut feuillet_interop::NoPictures)?;
        assert!(back.losses.is_empty(), "{format:?}: {:?}", back.losses);
        let out = feuillet_md::write(&back.doc);
        assert!(out.contains("Vu[^1]. Puis[^2]."), "{format:?}: {out}");
        assert!(
            out.contains("[^1]: John Doe, *Vineyard Water Relations*"),
            "{format:?}: {out}"
        );
        assert!(out.contains("[^2]: Anna Smith"), "{format:?}: {out}");
    }
    Ok(())
}
