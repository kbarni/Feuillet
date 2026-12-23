//! Documents written to DOCX or ODT and read back keep their blocks, marks and properties.

use feuillet_core::{BlockKind, Document, Mark, NewBlock, Span};
use feuillet_interop::{Format, export, import};

use crate::no_images;

fn item(text: &str, indent: u8, checked: Option<bool>) -> NewBlock {
    NewBlock::new(
        BlockKind::ListItem {
            ordered: false,
            checked,
        },
        text,
    )
    .indent(indent)
}

fn summary(doc: &Document) -> Vec<(BlockKind, String, Vec<Span>, u8)> {
    doc.blocks()
        .iter()
        .map(|b| (b.kind.clone(), b.text.clone(), b.spans.clone(), b.indent))
        .collect()
}

fn sample() -> Document {
    let marks = vec![
        Span {
            start: 0,
            end: 4,
            mark: Mark::Bold,
        },
        Span {
            start: 5,
            end: 13,
            mark: Mark::Italic,
        },
        Span {
            start: 14,
            end: 21,
            mark: Mark::Highlight,
        },
        Span {
            start: 22,
            end: 26,
            mark: Mark::Link("https://example.org/".into()),
        },
        Span {
            start: 27,
            end: 31,
            mark: Mark::Code,
        },
    ];
    let mut doc = Document::from_blocks(vec![
        NewBlock::new(BlockKind::Heading(1), "Résumé de l'été"),
        NewBlock::new(BlockKind::Paragraph, "Gras italique surligné lien code.").spans(marks),
        item("un", 0, None),
        item("deux, imbriqué", 1, None),
        item("à faire", 0, Some(false)),
        item("fait", 0, Some(true)),
        NewBlock::new(
            BlockKind::ListItem {
                ordered: true,
                checked: None,
            },
            "premier",
        ),
        NewBlock::new(BlockKind::Quote, "Une citation."),
        NewBlock::new(BlockKind::Divider, ""),
        NewBlock::new(BlockKind::Heading(2), "Données"),
    ]);
    doc.front_matter =
        Some("---\ntitle: Essai\nauthor: Équipe\ntags:\n  - vigne\n  - sol\n---\n\n".into());
    doc
}

#[test]
fn a_document_round_trips_through_docx_and_odt() -> Result<(), Box<dyn std::error::Error>> {
    let doc = sample();
    for format in [Format::Docx, Format::Odt] {
        let bytes = export(&doc, format, &no_images)?.bytes;
        assert!(bytes.starts_with(b"PK"), "a zip package");
        let back = import(&bytes, format, &mut feuillet_interop::NoPictures)?;
        assert!(back.losses.is_empty(), "{format:?}: {:?}", back.losses);
        assert_eq!(summary(&back.doc), summary(&doc), "{format:?}");
        assert_eq!(back.doc.front_matter, doc.front_matter, "{format:?}");
    }
    Ok(())
}

#[test]
fn raw_tables_and_code_become_real_tables_and_code() -> Result<(), Box<dyn std::error::Error>> {
    let table = "| Parcelle | Rendement |\n| --- | --- |\n| A | 42 hl/ha |";
    let code = "```\nlet x = 1;\nlet y = 2;\n```";
    let doc = Document::from_blocks(vec![
        NewBlock::new(BlockKind::Raw, table),
        NewBlock::new(BlockKind::Raw, code),
    ]);
    let read = feuillet_md::read(&format!("{table}\n\n{code}\n"));
    let (table_kind, code_kind) = (&read.blocks()[0].kind, &read.blocks()[1].kind);
    for format in [Format::Docx, Format::Odt] {
        let back = import(
            &export(&doc, format, &no_images)?.bytes,
            format,
            &mut feuillet_interop::NoPictures,
        )?;
        // As the file reads once written: a table and a code block.
        let back = feuillet_md::read(&feuillet_md::write(&back.doc));
        let texts: Vec<(BlockKind, String)> = back
            .blocks()
            .iter()
            .map(|b| (b.kind.clone(), b.text.clone()))
            .collect();
        assert_eq!(
            texts,
            [
                (
                    table_kind.clone(),
                    "Parcelle\tRendement\nA\t42 hl/ha".to_owned()
                ),
                (code_kind.clone(), "let x = 1;\nlet y = 2;".to_owned())
            ],
            "{format:?}"
        );
    }
    Ok(())
}

#[test]
fn a_damaged_file_is_an_error_not_a_crash() {
    for format in [Format::Docx, Format::Odt] {
        assert!(
            import(
                b"PK\x03\x04 not really a zip",
                format,
                &mut feuillet_interop::NoPictures
            )
            .is_err()
        );
        assert!(import(b"", format, &mut feuillet_interop::NoPictures).is_err());
    }
}

#[test]
fn a_title_paragraph_repeating_the_file_title_is_not_imported_twice()
-> Result<(), Box<dyn std::error::Error>> {
    let mut flow = craft_flow::Flow::default();
    flow.meta.title = "Bilan".into();
    for (kind, text) in [
        (craft_flow::Kind::Title, "Bilan"),
        (craft_flow::Kind::Normal, "Texte"),
    ] {
        let mut p = craft_flow::Para {
            kind,
            ..Default::default()
        };
        p.push_text(text, &craft_flow::Fmt::default());
        flow.blocks.push(craft_flow::FBlock::Para(p));
    }
    let (doc, _) = feuillet_interop::from_flow(&flow, &mut feuillet_interop::NoPictures);
    let texts: Vec<&str> = doc.blocks().iter().map(|b| b.text.as_str()).collect();
    assert_eq!(texts, ["Texte"]);
    assert_eq!(
        doc.front_matter.as_deref(),
        Some("---\ntitle: Bilan\n---\n\n")
    );
    Ok(())
}

#[test]
fn footnotes_come_in_as_markdown_footnotes() -> Result<(), Box<dyn std::error::Error>> {
    use craft_flow::{FBlock, Fmt, Inline, Para};
    let para = |parts: &[(&str, bool)]| {
        let mut p = Para::default();
        for (t, bold) in parts {
            p.push_text(
                t,
                &Fmt {
                    bold: *bold,
                    ..Fmt::default()
                },
            );
        }
        FBlock::Para(p)
    };
    let note = |blocks: Vec<FBlock>| Inline::Note {
        endnote: false,
        custom: String::new(),
        blocks,
        fmt: Fmt::default(),
    };
    let mut p = Para::default();
    p.push_text("Texte", &Fmt::default());
    p.inlines.push(note(vec![para(&[
        ("Une note ", false),
        ("grasse", true),
        (".", false),
    ])]));
    p.push_text(" et suite", &Fmt::default());
    p.inlines.push(note(vec![
        para(&[("Premier.", false)]),
        para(&[("Second [^x].", false)]),
    ]));
    p.push_text(".", &Fmt::default());
    let flow = craft_flow::Flow {
        blocks: vec![FBlock::Para(p)],
        ..Default::default()
    };
    let (doc, losses) = feuillet_interop::from_flow(&flow, &mut feuillet_interop::NoPictures);
    assert!(losses.is_empty(), "{losses:?}");
    let md = feuillet_md::write(&doc);
    assert_eq!(
        md,
        "Texte[^1] et suite[^2].\n\n[^1]: Une note **grasse**.\n\n[^2]: Premier.\n\n    Second \\[^x].\n"
    );
    // The file reads back as the same document: references and definitions are kept as written.
    assert_eq!(feuillet_md::write(&feuillet_md::read(&md)), md);
    Ok(())
}
