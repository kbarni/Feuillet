//! Merging what the user wrote with what another program saved: nothing is lost, and what overlaps is left
//! to the user.

use feuillet_core::merge::merge;
use feuillet_core::{BlockKind, Document, NewBlock};
use proptest::prelude::*;

use crate::undo_props::start_doc;

fn doc(lines: &[&str]) -> Document {
    Document::from_blocks(
        lines
            .iter()
            .map(|l| NewBlock::new(BlockKind::Paragraph, *l)),
    )
}

fn blocks(doc: &Document) -> Vec<NewBlock> {
    doc.blocks().iter().map(NewBlock::from).collect()
}

/// The texts of the merge; `None` when it is left to the user.
fn merged(base: &[&str], mine: &[&str], theirs: &[&str]) -> Option<Vec<String>> {
    let (out, _) = merge(&doc(base), &doc(mine), &doc(theirs))?;
    Some(out.into_iter().map(|b| b.text).collect())
}

fn both(base: &[&str], mine: &[&str], theirs: &[&str]) -> Vec<String> {
    let one = merged(base, mine, theirs);
    assert_eq!(one, merged(base, theirs, mine), "whoever is who");
    one.unwrap_or_default()
}

#[test]
fn changes_to_different_blocks_are_put_together() {
    let base = ["a", "b", "c", "d"];
    let near = both(&base, &["a", "B", "c", "d"], &["a", "b", "C", "d"]);
    assert_eq!(near, ["a", "B", "C", "d"], "even next to each other");
    let out = both(
        &base,
        &["new", "a", "b", "c", "d"],
        &["a", "b", "c", "d", "end"],
    );
    assert_eq!(out, ["new", "a", "b", "c", "d", "end"]);
    let out = both(&base, &["b", "c", "d"], &["a", "b", "c", "D"]);
    assert_eq!(out, ["b", "c", "D"]);
    // Something added after a paragraph that was reworded.
    let out = both(&base, &["a", "b", "c", "D"], &["a", "b", "c", "d", "end"]);
    assert_eq!(out, ["a", "b", "c", "D", "end"]);
    // The same change is made once.
    let same = ["a", "X", "c", "d"];
    assert_eq!(both(&base, &same, &same), same);
}

#[test]
fn what_overlaps_is_left_to_the_user() {
    let base = ["a", "b", "c", "d"];
    let left = |mine: &[&str], theirs: &[&str]| {
        assert_eq!(merged(&base, mine, theirs), None, "{mine:?} {theirs:?}");
        assert_eq!(merged(&base, theirs, mine), None, "{theirs:?} {mine:?}");
    };
    left(&["a", "B", "c", "d"], &["a", "bb", "c", "d"]);
    // Reworded here, deleted or moved there.
    left(&["a", "B", "c", "d"], &["a", "c", "d"]);
    left(&["a", "B", "c", "d"], &["a", "c", "d", "b"]);
    // Two texts at the same place: which one goes first?
    left(&["a", "b", "c", "d", "x"], &["a", "b", "c", "d", "y"]);
    // Moved to two places: it would be there twice.
    left(&["b", "a", "c", "d"], &["b", "c", "d", "a"]);
}

#[test]
fn an_empty_paragraph_does_not_stop_the_other_side_from_writing_there() {
    let out = merged(&["a"], &["a", ""], &["a", "b"]);
    assert_eq!(out, Some(vec!["a".into(), String::new(), "b".into()]));
}

#[test]
fn a_note_numbered_the_same_on_both_sides_is_left_to_the_user() {
    let note = |text: &str| {
        let label = "1".to_owned();
        NewBlock::new(BlockKind::FootnoteDef { label }, text)
    };
    let p = |text: &str| NewBlock::new(BlockKind::Paragraph, text);
    let base = Document::from_blocks([p("a"), p("b")]);
    let mine = Document::from_blocks([p("a"), note("une"), p("b")]);
    let theirs = Document::from_blocks([p("a"), p("b"), note("autre")]);
    assert!(merge(&base, &mine, &theirs).is_none());
}

#[test]
fn properties_are_taken_from_the_side_that_changed_them() {
    let with = |front: &str, text: &str| {
        let mut d = doc(&[text]);
        d.front_matter = Some(front.to_owned());
        d
    };
    let base = with("title: a", "x");
    let front = |mine: &Document, theirs: &Document| merge(&base, mine, theirs).map(|m| m.1);
    let (new, text) = (with("title: b", "x"), with("title: a", "y"));
    assert_eq!(front(&new, &text), Some(Some("title: b".to_owned())));
    assert_eq!(front(&text, &new), Some(Some("title: b".to_owned())));
    assert_eq!(front(&new, &with("title: c", "x")), None);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn a_side_that_changed_nothing_leaves_the_other_as_it_is(a in start_doc(), b in start_doc()) {
        let mine = merge(&a, &b, &a).map(|m| m.0);
        prop_assert_eq!(mine, Some(blocks(&b)));
        let theirs = merge(&a, &a, &b).map(|m| m.0);
        prop_assert_eq!(theirs, Some(blocks(&b)));
        let same = merge(&a, &b, &b).map(|m| m.0);
        prop_assert_eq!(same, Some(blocks(&b)));
    }

    /// Every block is left alone, reworded, deleted or followed by a new one, on each side.
    #[test]
    fn a_merge_has_the_changes_of_both(
        edits in prop::collection::vec((0u8..4, 0u8..4), 1..9),
    ) {
        let base: Vec<String> = (0..edits.len()).map(|i| format!("p{i}")).collect();
        let side = |who: &str, of: &dyn Fn(&(u8, u8)) -> u8| {
            let mut out = Vec::new();
            for (i, e) in edits.iter().enumerate() {
                match of(e) {
                    0 => out.push(format!("p{i}")),
                    1 => out.push(format!("{who} rewrote {i}")),
                    2 => {}
                    _ => out.extend([format!("p{i}"), format!("{who} added {i}")]),
                }
            }
            out
        };
        let (mine, theirs) = (side("me", &|e| e.0), side("they", &|e| e.1));
        let refs = |v: &[String]| doc(&v.iter().map(String::as_str).collect::<Vec<_>>());
        if let Some((out, _)) = merge(&refs(&base), &refs(&mine), &refs(&theirs)) {
            let out: Vec<String> = out.into_iter().map(|b| b.text).filter(|t| !t.is_empty()).collect();
            let has = |t: &String| out.iter().filter(|o| *o == t).count();
            for t in mine.iter().chain(&theirs) {
                let kept = !base.contains(t) || (mine.contains(t) && theirs.contains(t));
                prop_assert_eq!(has(t), usize::from(kept), "{} in {:?}", t, out);
            }
            // Each side's own order.
            for v in [&mine, &theirs] {
                let places: Vec<_> = v.iter().filter_map(|t| out.iter().position(|o| o == t)).collect();
                prop_assert!(places.is_sorted(), "{:?} in {:?}", v, out);
            }
        } else {
            // Only blocks that both sides touched, or that are next to each other, can overlap.
            prop_assert!(edits.iter().any(|e| e.0 != 0) && edits.iter().any(|e| e.1 != 0));
        }
    }
}
