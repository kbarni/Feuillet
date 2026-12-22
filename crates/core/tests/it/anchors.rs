//! Links to headings and blocks, and completing a typed link.

use feuillet_core::anchors::{anchors, find, without_block_ids};
use feuillet_core::inline::{self, Token};
use feuillet_core::{BlockKind, Document, Editor, Mark, NewBlock, Pos, Span};

fn doc(blocks: &[(BlockKind, &str)]) -> Document {
    Document::from_blocks(blocks.iter().map(|(k, t)| (k.clone(), (*t).to_owned())))
}

#[test]
fn anchors_are_found_whatever_their_case_and_spacing() {
    let d = doc(&[
        (BlockKind::Heading(1), "Été 2026: [bilan] {#sec:ete}"),
        (BlockKind::Paragraph, "Un texte. ^Abc-1"),
        (BlockKind::Quote, "Une citation"),
        (BlockKind::Paragraph, "^cit"),
        (BlockKind::Heading(2), "Suite"),
    ]);
    let a = anchors(&d);
    for (link, block) in [
        ("été 2026:  bilan", Some(0)),
        ("sec:ete", Some(0)),
        ("^abc-1", Some(1)),
        ("^cit", Some(2)),
        ("Été 2026: bilan#Suite", Some(4)),
        ("abc-1", None),
        ("Autre", None),
    ] {
        assert_eq!(find(&a, link), block, "{link}");
    }
}

#[test]
fn a_block_gets_one_id_and_keeps_it() {
    let mut ed = Editor::new(doc(&[
        (BlockKind::Paragraph, "Un"),
        (BlockKind::Paragraph, "Un"),
        (BlockKind::Divider, ""),
        (BlockKind::Paragraph, " "),
    ]));
    let ids: Vec<_> = ed.doc().blocks().iter().map(|b| b.id).collect();
    let first = ed.link_anchor(ids[0], 1.0);
    let again = ed.link_anchor(ids[0], 9.0);
    let other = ed.link_anchor(ids[1], 1.0);
    assert!(first.is_some() && first == again && first != other);
    let found = find(&anchors(ed.doc()), other.as_deref().unwrap_or_default());
    assert_eq!(found, Some(1));
    // The id isn't part of the text: drawn as its own element, and left out of exports.
    let tokens = inline::tokens(ed.doc().first());
    assert!(matches!(
        tokens[..],
        [inline::Found {
            start: 2,
            token: Token::BlockId(_),
            ..
        }]
    ));
    assert_eq!(without_block_ids(ed.doc()).first().text, "Un");
    assert_eq!(ed.link_anchor(ids[2], 1.0), None);
    assert_eq!(ed.link_anchor(ids[3], 1.0), None);
}

#[test]
fn a_power_at_the_end_of_a_line_is_not_a_block_id() {
    for text in ["surface de 10 m ^2", "s ^-1", "x^abcd", "^abcd"] {
        assert!(
            inline::tokens_in(&BlockKind::Paragraph, text, &[]).is_empty(),
            "{text}"
        );
    }
}

#[test]
fn completing_a_typed_link_is_one_undo_step() {
    let start =
        Document::from_blocks([NewBlock::new(BlockKind::Paragraph, "a [[no b")
            .spans(vec![Span::new(0, 8, Mark::Bold)])]);
    let mut ed = Editor::new(start.clone());
    let id = ed.doc().first().id;
    ed.complete_typed(Pos::new(id, 2), Pos::new(id, 6), "[[Note]]", true, 0.0);
    let b = ed.doc().first();
    assert_eq!(b.text, "a [[Note]] b");
    assert!(b.spans.contains(&Span::new(2, 10, Mark::Raw)));
    assert_eq!(ed.selection().head.offset, 10);
    ed.undo();
    assert!(ed.doc().same_content(&start));
}
