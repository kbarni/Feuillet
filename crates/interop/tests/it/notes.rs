//! Markdown footnotes in exports: real footnotes, with what their definitions hold.

use feuillet_interop::{Format, export, import};

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

const MD: &str = "Texte[^a] et suite[^long].\n\n\
    [^a]: Une note **grasse**.\n\n\
    [^long]: Premier.\n\n    Second paragraphe.\n\n\
    Fin, sans [^absente].\n";

fn none(_: &str) -> Option<Vec<u8>> {
    None
}

#[test]
fn footnotes_round_trip_through_word_and_opendocument() -> Res {
    for format in [Format::Docx, Format::Odt] {
        let bytes = export(&feuillet_md::read(MD), format, &none)?.bytes;
        let back = import(&bytes, format, &mut feuillet_interop::NoPictures)?;
        let out = feuillet_md::write(&back.doc);
        // Labels become numbers; text, formatting and paragraphs are kept.
        assert!(out.contains("Texte[^1] et suite[^2]."), "{format:?}: {out}");
        assert!(
            out.contains("[^1]: Une note **grasse**."),
            "{format:?}: {out}"
        );
        assert!(
            out.contains("[^2]: Premier.\n\n    Second paragraphe."),
            "{format:?}: {out}"
        );
        // A reference with no definition stays as written; no definition is left in the text.
        assert!(out.contains("Fin, sans \\[^absente]."), "{format:?}: {out}");
        assert!(
            !out.contains("[^a]") && !out.contains("[^long]"),
            "{format:?}: {out}"
        );
    }
    Ok(())
}

#[test]
fn every_format_writes_the_notes_not_their_markdown() -> Res {
    for format in [Format::Html, Format::Latex, Format::Epub, Format::Pdf] {
        let bytes = export(&feuillet_md::read(MD), format, &none)?.bytes;
        if format == Format::Pdf {
            // Compressed text: the PDF has to be read back to check it, so only check it's made.
            assert!(bytes.starts_with(b"%PDF"));
            continue;
        }
        let text = if format == Format::Epub {
            let mut epub = craft_epub::Epub::open(&bytes)?;
            let paths: Vec<String> = epub.package.spine_paths().map(str::to_owned).collect();
            let mut all = String::new();
            for p in &paths {
                let xml = epub.read(p)?.ok_or("missing chapter")?;
                all.push_str(&String::from_utf8(xml)?);
            }
            all
        } else {
            String::from_utf8(bytes)?
        };
        assert!(
            text.contains("grasse") && text.contains("Second paragraphe"),
            "{format:?}: {text}"
        );
        assert!(
            !text.contains("[^a]") && !text.contains("[^long]:"),
            "{format:?}: {text}"
        );
        // A note's paragraphs stay paragraphs.
        assert!(
            !text.contains("Premier.Second") && !text.contains("Premier. Second"),
            "{format:?}: {text}"
        );
    }
    Ok(())
}

#[test]
fn notes_to_self_stay_out_of_every_export() -> Res {
    let md = "# Titre <!-- SECRET -->\n\n\
        Un <!-- SECRET --> texte.\n\n\
        <!-- SECRET -->\n\n\
        <!-- SECRET\n\nSECRET -->\n\n\
        <!-- SECRET -->\nSuite **grasse**.\n\n\
        - point <!-- SECRET -->\n- <!-- SECRET -->\n- fin\n\n\
        > <!-- SECRET -->\n\n\
        | A <!-- SECRET --> | B |\n|---|---|\n| <!-- SECRET --> c | d |\n\n\
        Appel[^1].\n\n[^1]: Bas <!-- SECRET --> de page.\n";
    let doc = feuillet_md::read(md);
    for format in [Format::Docx, Format::Odt, Format::Html] {
        let bytes = export(&doc, format, &none)?.bytes;
        let back = import(&bytes, format, &mut feuillet_interop::NoPictures)?;
        let out = feuillet_md::write(&back.doc);
        assert!(!out.contains("SECRET"), "{format:?}: {out}");
        for kept in [
            "# Titre\n",
            "Un texte.",
            "Suite **grasse**.",
            "- point\n- fin",
            "Bas de page.",
        ] {
            assert!(out.contains(kept), "{format:?}, {kept:?}: {out}");
        }
        assert!(!out.contains('>'), "no empty quote, {format:?}: {out}");
    }
    let plain = export(&doc, Format::Html, &none)?.bytes;
    assert!(!String::from_utf8(plain)?.contains("SECRET"));
    let tex = export(&doc, Format::Latex, &none)?.bytes;
    assert!(!String::from_utf8_lossy(&tex).contains("SECRET"));
    Ok(())
}
