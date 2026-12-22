//! Documents written to DOCX and read back keep their blocks, marks and properties.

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
fn a_document_round_trips_through_docx() -> Result<(), Box<dyn std::error::Error>> {
    let doc = sample();
    let bytes = export(&doc, Format::Docx, &no_images)?.bytes;
    assert!(bytes.starts_with(b"PK"), "a zip package");
    let back = import(&bytes, Format::Docx)?;
    assert!(back.losses.is_empty(), "{:?}", back.losses);
    assert_eq!(summary(&back.doc), summary(&doc));
    assert_eq!(back.doc.front_matter, doc.front_matter);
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
    let back = import(&export(&doc, Format::Docx, &no_images)?.bytes, Format::Docx)?;
    let texts: Vec<(BlockKind, String)> = back
        .doc
        .blocks()
        .iter()
        .map(|b| (b.kind.clone(), b.text.clone()))
        .collect();
    assert_eq!(
        texts,
        [
            (BlockKind::Raw, table.to_owned()),
            (BlockKind::Raw, code.to_owned())
        ]
    );
    Ok(())
}

#[test]
fn a_damaged_file_is_an_error_not_a_crash() {
    assert!(import(b"PK\x03\x04 not really a zip", Format::Docx).is_err());
    assert!(import(b"", Format::Docx).is_err());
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
    let (doc, _) = feuillet_interop::from_flow(&flow);
    let texts: Vec<&str> = doc.blocks().iter().map(|b| b.text.as_str()).collect();
    assert_eq!(texts, ["Texte"]);
    assert_eq!(
        doc.front_matter.as_deref(),
        Some("---\ntitle: Bilan\n---\n\n")
    );
    Ok(())
}
