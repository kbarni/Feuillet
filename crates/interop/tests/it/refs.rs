//! Cross-references, numbered captions, footnotes and callouts, in every format.

use feuillet_interop::{Format, Problem, export, import};

use crate::no_images;

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

const PAPER: &str = "---
lang: fr
---

# Stress {#sec:stress}

Voir @fig:gs, @tbl:t, @eq:m et @sec:stress, mais pas @fig:rien.[^n]

> [!warning] À **vérifier**
> Selon @tbl:t.
>
> - un point

$$ x $$ {#eq:m}

| a | b[^t] |
|---|---|
| c | @fig:gs |

: Rendement *total*[^n] {#tbl:t}

![Conductance](attachments/gs.png){#fig:gs width=50%}

[^n]: La note, voir @tbl:t.

    Son second paragraphe.

[^t]: En-tête.
";

/// What a reader sees of an export: its text, without markup, blanks collapsed.
fn text(md: &str, format: Format) -> Res<(String, Vec<Problem>)> {
    let out = export(&feuillet_md::read(md), format, &no_images)?;
    let part = |names: &[&str]| -> Res<String> {
        let mut pkg = craft_odf::Package::open(&out.bytes, &craft_odf::Limits::default())?;
        let mut all = String::new();
        for name in names {
            if let Some(xml) = pkg.read(name)? {
                all.push_str(&String::from_utf8(xml)?);
            }
        }
        Ok(all)
    };
    let source = match format {
        Format::Docx => part(&["word/document.xml", "word/footnotes.xml"])?,
        Format::Odt => part(&["content.xml"])?,
        Format::Epub => part(&["OEBPS/ch1.xhtml"])?,
        _ => String::from_utf8(out.bytes)?,
    };
    let mut seen = String::new();
    let mut tag = false;
    for c in source.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            _ if !tag => seen.push(if c == '~' { ' ' } else { c }),
            _ => {}
        }
    }
    let seen = seen.split_whitespace().collect::<Vec<_>>().join(" ");
    Ok((seen, out.problems))
}

#[test]
fn references_and_captions_are_numbered_in_the_documents_language_in_every_format() -> Res {
    for format in [
        Format::Docx,
        Format::Odt,
        Format::Epub,
        Format::Html,
        Format::Latex,
    ] {
        let (seen, problems) = text(PAPER, format)?;
        for expected in ["Fig. 1", "Tableau 1", "Éq. 1", "Fig. 1 — Conductance"] {
            assert!(seen.contains(expected), "{format:?}: no {expected}: {seen}");
        }
        assert!(seen.contains("Tableau 1 — Rendement"), "{format:?}: {seen}");
        for source in ["{#", "@tbl", "@eq", "@sec", "@fig:gs", "[!warning", "[^"] {
            assert!(!seen.contains(source), "{format:?}: {source} left: {seen}");
        }
        // A label nothing has stays as written, and is reported.
        assert!(seen.contains("@fig:rien"), "{format:?}: {seen}");
        let unknown = vec!["@fig:rien".to_owned()];
        assert!(problems.contains(&Problem::UnknownReferences(unknown)));
        // They aren't taken for citations.
        let cited =
            |p: &Problem| matches!(p, Problem::NoBibliography(_) | Problem::UnknownCitations(_));
        assert!(!problems.iter().any(cited), "{problems:?}");
    }
    let (english, _) = text(&PAPER.replace("lang: fr", "lang: en"), Format::Html)?;
    assert!(english.contains("Table 1 — ") && english.contains("Eq. 1"));
    Ok(())
}

#[test]
fn footnotes_are_real_notes_with_their_whole_text() -> Res {
    let doc = feuillet_md::read(PAPER);
    for format in [Format::Docx, Format::Odt] {
        let bytes = export(&doc, format, &no_images)?.bytes;
        let mut pkg = craft_odf::Package::open(&bytes, &craft_odf::Limits::default())?;
        let (part, mark) = match format {
            Format::Docx => ("word/document.xml", "<w:footnoteReference "),
            _ => ("content.xml", "<text:note "),
        };
        let xml = String::from_utf8(pkg.read(part)?.ok_or(part)?)?;
        // In the paragraph, in the table's header and in the caption.
        assert_eq!(xml.matches(mark).count(), 3, "{format:?}");
    }
    let back = feuillet_md::write(
        &import(
            &export(&doc, Format::Docx, &no_images)?.bytes,
            Format::Docx,
            &mut feuillet_interop::NoPictures,
        )?
        .doc,
    );
    assert!(back.contains("[^1]: La note, voir"), "{back}");
    assert!(back.contains("    Son second paragraphe."), "{back}");
    // Numbered at the end where a format has no footnotes.
    let (html, _) = text(PAPER, Format::Html)?;
    let end = html.rfind("1. La note").ok_or("no end note")?;
    assert!(html[end..].contains("Son second paragraphe."), "{html}");
    Ok(())
}

#[test]
fn a_note_in_a_list_does_not_restart_its_numbers() -> Res {
    let md = "1. un[^a]\n2. deux\n\n[^a]: La note.\n";
    let page = String::from_utf8(export(&feuillet_md::read(md), Format::Html, &no_images)?.bytes)?;
    assert_eq!(page.matches("<ol").count(), 1, "{page}");
    Ok(())
}

#[test]
fn notes_that_refer_to_each_other_lose_no_text_and_unused_ones_are_left_out() -> Res {
    let md =
        "Un[^a].\n\n[^a]: Avec une autre[^b].\n\n[^b]: Et retour[^a].\n\n[^seule]: Orpheline.\n";
    let (seen, _) = text(md, Format::Html)?;
    assert!(seen.contains("Avec une autre (Et retour.)"), "{seen}");
    assert!(!seen.contains("Orpheline."), "{seen}");
    Ok(())
}

#[test]
fn a_callout_is_a_bold_title_over_quoted_text() -> Res {
    let md = "> [!note]\n> Le **contenu**.\n\nAprès.\n";
    let page = String::from_utf8(export(&feuillet_md::read(md), Format::Html, &no_images)?.bytes)?;
    let quote = page
        .split("<blockquote>")
        .nth(1)
        .and_then(|q| q.split("</blockquote>").next())
        .ok_or("no quote")?;
    assert!(quote.contains("<strong>Note</strong>"), "{quote}");
    assert!(quote.contains("Le <strong>contenu</strong>."), "{quote}");
    assert!(!quote.contains("Après"));
    Ok(())
}

#[test]
fn an_embedded_picture_is_found_by_its_name_in_attachments() -> Res {
    const PNG: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8,
        0xff, 0xff, 0x3f, 0x00, 0x05, 0xfe, 0x02, 0xfe, 0x0d, 0xef, 0x46, 0xb8, 0x00, 0x00, 0x00,
        0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];
    let load = |p: &str| (p == "attachments/mon plan.png").then(|| PNG.to_vec());
    let doc = feuillet_md::read("![[mon plan.png|120]]\n\n![[Autre note]]\n");
    let page = String::from_utf8(export(&doc, Format::Html, &load)?.bytes)?;
    assert_eq!(page.matches("<img ").count(), 1, "{page}");
    assert!(
        page.contains("width=\"120\"") && page.contains("Autre note"),
        "{page}"
    );
    Ok(())
}

#[test]
fn a_link_to_another_document_is_written_as_its_text() -> Res {
    let md = "Voir [[Calibration#2026|les notes]] et [[Journal]].\n";
    for format in [Format::Html, Format::Latex] {
        let (seen, _) = text(md, format)?;
        assert!(seen.contains("Voir les notes et Journal."), "{seen}");
    }
    Ok(())
}
