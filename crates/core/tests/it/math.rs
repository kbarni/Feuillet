//! Formulas: typing them, turning text into one and back, labels, and getting out of them.

use feuillet_core::math::LabelError;
use feuillet_core::numbering::{Numbers, Target};
use feuillet_core::{Attrs, BlockKind, Document, Editor, Mark, NewBlock, Pos, Selection, Span};

fn editor(blocks: &[(BlockKind, &str)]) -> Editor {
    Editor::new(Document::from_blocks(
        blocks.iter().map(|(k, t)| NewBlock::new(k.clone(), *t)),
    ))
}

fn math() -> BlockKind {
    BlockKind::Math {
        attrs: Attrs::default(),
    }
}

fn select(ed: &mut Editor, block: usize, from: usize, to: usize) {
    let id = ed.doc().blocks()[block].id;
    ed.set_selection(Selection {
        anchor: Pos::new(id, from),
        head: Pos::new(id, to),
    });
}

#[test]
fn two_dollars_then_enter_or_space_make_a_display_formula() {
    for space in [false, true] {
        let mut ed = editor(&[(BlockKind::Paragraph, "")]);
        ed.type_text("$", 0.0);
        ed.type_text("$", 0.0);
        if space {
            ed.type_text(" ", 0.0);
        } else {
            ed.newline(0.0);
        }
        let b = ed.doc().first();
        assert_eq!((&b.kind, b.text.as_str()), (&math(), ""));
        assert_eq!(ed.doc().len(), 1);
    }
    // Not in the middle of a sentence.
    let mut ed = editor(&[(BlockKind::Paragraph, "a $$")]);
    select(&mut ed, 0, 4, 4);
    ed.newline(0.0);
    assert_eq!(ed.doc().first().kind, BlockKind::Paragraph);
}

#[test]
fn a_selection_becomes_an_inline_formula_and_text_again() {
    let mut ed = editor(&[(BlockKind::Paragraph, "soit x^2 ici")]);
    // With the blank before it: `$ x$` isn't a formula.
    select(&mut ed, 0, 4, 8);
    ed.toggle_inline_math(0.0);
    let b = ed.doc().first();
    assert_eq!(b.text, "soit $x^2$ ici");
    assert_eq!(b.spans, vec![Span::new(5, 10, Mark::Raw)]);
    ed.toggle_inline_math(0.0);
    let b = ed.doc().first();
    assert_eq!((b.text.as_str(), b.spans.len()), ("soit x^2 ici", 0));
}

#[test]
fn typing_over_the_placeholder_of_a_new_formula_keeps_it_a_formula() {
    let mut ed = editor(&[(BlockKind::Paragraph, "a  b")]);
    select(&mut ed, 0, 2, 2);
    ed.toggle_inline_math(0.0);
    ed.type_text("y", 0.0);
    ed.type_text("z", 0.0);
    let b = ed.doc().first();
    assert_eq!(b.text, "a $yz$ b");
    assert_eq!(b.spans, vec![Span::new(2, 6, Mark::Raw)]);
}

#[test]
fn leaving_the_last_formula_adds_a_paragraph_once() {
    let mut ed = editor(&[(math(), "x")]);
    ed.leave_block(0.0);
    assert_eq!(ed.doc().len(), 2);
    assert_eq!(ed.selection().head, Pos::new(ed.doc().last().id, 0));
    select(&mut ed, 0, 1, 1);
    ed.leave_block(0.0);
    assert_eq!(ed.doc().len(), 2);
}

#[test]
fn a_label_numbers_the_equation_and_must_be_usable_in_a_reference() {
    let mut ed = editor(&[(math(), "x"), (math(), "y")]);
    let (a, b) = (ed.doc().blocks()[0].id, ed.doc().blocks()[1].id);
    assert_eq!(ed.set_equation_label(a, "énergie", 0.0), Ok(()));
    let target = Numbers::of(ed.doc()).target("eq:énergie").cloned();
    assert_eq!(target, Some(Target::Equation(1)));
    assert_eq!(
        ed.set_equation_label(b, "eq:énergie", 0.0),
        Err(LabelError::Taken)
    );
    for bad in ["a b", "a}", "x."] {
        assert_eq!(
            ed.set_equation_label(b, bad, 0.0),
            Err(LabelError::Invalid),
            "{bad}"
        );
    }
    assert_eq!(ed.set_equation_label(a, "", 0.0), Ok(()));
    assert!(Numbers::of(ed.doc()).labels().is_empty());
}
