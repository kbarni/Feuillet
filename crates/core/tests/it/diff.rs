//! Comparing texts: the comparison holds both texts whole, finds nothing between equal ones, and stays
//! usable on long files.

use feuillet_core::diff::{Hunk, Tag, compare, count_words, diff};
use proptest::prelude::*;

/// The old and the new text, read back from a comparison.
fn sides(hunks: &[Hunk]) -> (String, String) {
    let (mut old, mut new) = (String::new(), String::new());
    for h in hunks {
        match h {
            Hunk::Same(t) => {
                old.push_str(t);
                new.push_str(t);
            }
            Hunk::Changed(pieces) => {
                for (tag, t) in pieces {
                    if *tag != Tag::Added {
                        old.push_str(t);
                    }
                    if *tag != Tag::Removed {
                        new.push_str(t);
                    }
                }
            }
        }
    }
    (old, new)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn a_diff_turns_one_list_into_the_other(
        a in prop::collection::vec(0u8..6, 0..40),
        b in prop::collection::vec(0u8..6, 0..40),
    ) {
        let changes = diff(&a, &b);
        let mut out: Vec<u8> = Vec::new();
        let (mut i, mut j) = (0, 0);
        for c in &changes {
            prop_assert!(!c.old.is_empty() || !c.new.is_empty());
            prop_assert_eq!(&a[i..c.old.start], &b[j..c.new.start], "unchanged parts are equal");
            out.extend(&a[i..c.old.start]);
            out.extend(&b[c.new.clone()]);
            (i, j) = (c.old.end, c.new.end);
        }
        out.extend(&a[i..]);
        prop_assert_eq!(out, b);
        prop_assert!(diff(&a, &a).is_empty());
    }

    #[test]
    fn a_comparison_holds_both_texts(a in "([a-cé]{1,2}[ ,\n]?){0,30}", b in "([a-cé]{1,2}[ ,\n]?){0,30}") {
        let hunks = compare(&a, &b);
        prop_assert_eq!(sides(&hunks), (a.clone(), b.clone()));
        let changed = hunks.iter().any(|h| matches!(h, Hunk::Changed(_)));
        prop_assert_eq!(changed, a != b);
        if a == b {
            prop_assert_eq!(count_words(&a, &b), (0, 0));
        }
    }
}

#[test]
fn a_reworded_line_shows_only_its_changed_words() {
    let old = "Titre\n\nLa vigne pousse bien cette année.\n";
    let new = "Titre\n\nLa vigne pousse très mal cette année.\n";
    let hunks = compare(old, new);
    let Some(Hunk::Changed(pieces)) = hunks.get(1) else {
        unreachable!("{hunks:?}");
    };
    assert!(pieces.contains(&(Tag::Removed, "bien".into())));
    assert!(pieces.contains(&(Tag::Added, "très mal".into())));
    assert_eq!(count_words(old, new), (2, 1));
}

#[test]
fn a_removed_line_is_not_mixed_with_the_reworded_one_before_it() {
    let hunks = compare(
        "La vigne pousse bien.\n\nUn passage.\n\nLa fin.\n",
        "La vigne pousse mal.\n\nLa fin.\n",
    );
    let Some(Hunk::Changed(pieces)) = hunks.first() else {
        unreachable!("{hunks:?}");
    };
    assert!(pieces.contains(&(Tag::Added, "mal".into())));
    assert!(pieces.contains(&(Tag::Removed, "Un passage.\n".into())));
}

#[test]
fn long_files_are_compared_whole_even_with_nothing_in_common() {
    // Unlike lines, and lines that all repeat (no unique line to start from).
    let distinct = |s: &str| -> String { (0..10_000).map(|i| format!("{s} {i}\n")).collect() };
    let repeating = |n: usize| -> String { (0..10_000).map(|i| format!("{}\n", i % n)).collect() };
    for (a, b) in [
        (distinct("un"), distinct("deux")),
        (repeating(7), repeating(11)),
        (repeating(7), String::new()),
    ] {
        assert_eq!(sides(&compare(&a, &b)), (a.clone(), b.clone()));
    }
}
