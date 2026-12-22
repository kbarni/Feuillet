use feuillet_math::complete::{suggest, typed};

#[test]
fn a_few_letters_find_the_command_and_place_the_caret() {
    let first = |q: &str| suggest(q, 8).into_iter().next();
    let frac = first("fr").map(|s| (s.insert, s.caret));
    assert_eq!(frac, Some(("\\frac{}{}".to_owned(), 6)));
    // The exact name beats longer ones, and case counts first.
    assert_eq!(first("in").map(|s| s.name), Some("in"));
    assert_eq!(first("Ga").map(|s| s.name), Some("Gamma"));
    assert!(suggest("zzz", 8).is_empty());
}

#[test]
fn every_suggestion_is_a_command_the_translator_knows() {
    for letter in ('a'..='z').chain('A'..='Z') {
        for s in suggest(&letter.to_string(), 200) {
            let mut tex: String = s.insert.clone();
            if s.insert.contains('{') {
                let at = tex
                    .char_indices()
                    .nth(s.caret)
                    .map_or(tex.len(), |(i, _)| i);
                tex.insert(at, 'x');
                tex = tex.replace("{}", "{y}");
            }
            let r = feuillet_math::translate(&tex);
            assert!(r.is_ok(), "{tex}: {r:?}");
        }
    }
}

#[test]
fn a_line_break_is_not_the_start_of_a_command() {
    let typed = |s: &str| {
        let c: Vec<char> = s.chars().collect();
        typed(&c, 0, c.len())
    };
    assert_eq!(typed("a \\fr"), Some((2, "fr".to_owned())));
    assert_eq!(typed("a \\\\fr"), None);
    assert_eq!(typed("a fr"), None);
}
