//! Replacing the document by another version of it: the result is that version, only changed blocks are
//! touched, and one undo gives the original back.

use feuillet_core::{BlockId, BlockKind, Document, Editor, NewBlock, Pos, Selection};
use proptest::prelude::*;

use crate::undo_props::{check_structure, start_doc};

fn blocks(doc: &Document) -> Vec<NewBlock> {
    doc.blocks().iter().map(NewBlock::from).collect()
}

fn paragraphs(lines: &[&str]) -> Document {
    Document::from_blocks(
        lines
            .iter()
            .map(|l| (BlockKind::Paragraph, (*l).to_owned())),
    )
}

/// An editor on `old` with the caret in block `at`, whose document was then replaced by `new`.
fn replaced(old: &[&str], (at, offset): (usize, usize), new: &[&str]) -> (Editor, Vec<BlockId>) {
    let mut ed = Editor::new(paragraphs(old));
    let ids: Vec<BlockId> = ed.doc().blocks().iter().map(|b| b.id).collect();
    ed.set_selection(Selection::caret(Pos::new(ids[at], offset)));
    ed.replace_document(blocks(&paragraphs(new)), None, 0.0);
    (ed, ids)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn the_result_is_the_target_and_undo_gives_the_original_back(
        start in start_doc(),
        other in start_doc(),
        keep in prop::collection::vec(any::<bool>(), 6),
        front in proptest::option::of("[a-z: ]{0,6}"),
        caret in (0usize..6, 0usize..12),
    ) {
        // A target that shares blocks with the start, in order, with others in between.
        let mut target: Vec<NewBlock> = Vec::new();
        let mut from = other.blocks().iter();
        for (b, keep) in start.blocks().iter().zip(&keep) {
            if *keep {
                target.push(b.into());
            } else {
                target.extend(from.next().map(NewBlock::from));
            }
        }
        target.extend(from.map(NewBlock::from));
        let target = Document::from_blocks(target);

        let mut ed = Editor::new(start.clone());
        let b = &start.blocks()[caret.0 % start.len()];
        ed.set_selection(Selection::caret(Pos::new(b.id, caret.1)));
        ed.replace_document(blocks(&target), front.clone(), 0.0);
        prop_assert_eq!(blocks(ed.doc()), blocks(&target));
        prop_assert_eq!(&ed.doc().front_matter, &front);
        prop_assert!(ed.selection().is_valid(ed.doc()));
        check_structure(ed.doc())?;

        ed.undo();
        prop_assert!(ed.doc().same_content(&start));
        prop_assert!(!ed.can_undo(), "one undo step");
        ed.redo();
        prop_assert_eq!(blocks(ed.doc()), blocks(&target));
    }
}

#[test]
fn blocks_that_did_not_change_are_not_touched_and_the_caret_stays_on_its_text() {
    let (ed, ids) = replaced(
        &["un", "deux trois", "quatre"],
        (2, 3),
        &["nouveau", "un", "deux et trois", "quatre"],
    );
    let now: Vec<BlockId> = ed.doc().blocks().iter().map(|b| b.id).collect();
    assert_eq!(now[1..], ids[..], "every block kept its id");
    assert_eq!(ed.selection().head, Pos::new(ids[2], 3));

    // The same version again changes nothing at all.
    let mut ed = ed;
    let rev = ed.doc().revision();
    let same = blocks(ed.doc());
    ed.replace_document(same, None, 1.0);
    assert_eq!(ed.doc().revision(), rev);
}

#[test]
fn a_caret_in_a_reworded_block_follows_its_word() {
    let (ed, ids) = replaced(
        &["La vigne pousse bien"],
        (0, "La vigne pou".chars().count()),
        &["Cette année la vigne ne pousse plus très bien"],
    );
    let head = ed.selection().head;
    assert_eq!(head.block, ids[0]);
    let before: String = ed.doc().first().text.chars().take(head.offset).collect();
    assert_eq!(before, "Cette année la vigne ne pou");
}

#[test]
fn a_caret_in_a_removed_block_goes_to_the_one_that_took_its_place() {
    let (ed, ids) = replaced(
        &["début", "un passage retiré", "la fin"],
        (1, 4),
        &["début", "la fin"],
    );
    assert_eq!(ed.selection().head, Pos::new(ids[2], 4));
}
