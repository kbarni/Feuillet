//! French typography: what typing gives, character by character.

use feuillet_core::table::{self, Table};
use feuillet_core::typography::{Options, Typography};
use feuillet_core::{Align, BlockKind, Document, Editor, Mark, Motion};

fn editor(tag: &str, options: Options) -> Editor {
    let mut ed = Editor::new(Document::from_blocks([(
        BlockKind::Paragraph,
        String::new(),
    )]));
    ed.set_typography(Typography::new(tag, options));
    ed
}

fn type_all(ed: &mut Editor, keys: &str) {
    for c in keys.chars() {
        if c == '\n' {
            ed.newline(0.0);
        } else {
            ed.type_text(&c.to_string(), 0.0);
        }
    }
}

fn typed(tag: &str, keys: &str) -> String {
    let mut ed = editor(tag, Options::ALL);
    type_all(&mut ed, keys);
    // Visible stand-ins: `~` for the no-break space, `_` for the narrow one.
    ed.doc()
        .plain_text()
        .replace('\u{a0}', "~")
        .replace('\u{202f}', "_")
}

#[test]
fn french_text_gets_its_signs_whether_or_not_the_spaces_are_typed() {
    for (keys, shown) in [
        ("Il dit \"oui\" ici", "Il dit «~oui~» ici"),
        ("Il dit « oui » ici", "Il dit «~oui~» ici"),
        ("Il dit «oui» ici", "Il dit «~oui~» ici"),
        ("l'\"arbre\"", "l’«~arbre~»"),
        ("\"Il dit \"non\" ici\"", "«~Il dit “non” ici~»"),
        (
            "Quoi ? Oui ! Bon ; voici : un",
            "Quoi_? Oui_! Bon_; voici~: un",
        ),
        ("Quoi? Oui! Bon; voici: un", "Quoi_? Oui_! Bon_; voici~: un"),
        ("Quoi ?! Vraiment", "Quoi_?! Vraiment"),
        ("Voici:\nun", "Voici~:\nun"),
        ("C'est l'été...", "C’est l’été…"),
        ("un -- deux --- trois", "un – deux — trois"),
        ("-- Bonjour", "– Bonjour"),
        ("pages 12--15", "pages 12–15"),
    ] {
        assert_eq!(typed("fr", keys), shown, "typed {keys:?}");
    }
}

#[test]
fn times_addresses_and_source_stay_as_typed() {
    for keys in [
        "à 12:30",
        "http://a.fr/x?y=1;z",
        "www.a.fr?x",
        "cargo --release",
        "R&amp;D",
        "un écran de 12\"",
        "`let s = \"l'un\"; x`",
        "$f'(x) \"a\"; b$",
        "[[Note: l'été",
        "[voir @a; @b]",
        "[texte](a.md \"l'un\")",
        "<a href=\"x\">",
        "![l](a.png){#fig:a alt=\"b\"}",
    ] {
        let mut plain = editor("en", Options::ALL);
        type_all(&mut plain, keys);
        assert_eq!(typed("fr", keys), plain.doc().plain_text(), "{keys:?}");
    }
    assert_eq!(typed("fr", "Voir ![x"), "Voir ![x", "a picture's sign");
}

#[test]
fn only_french_documents_change_and_canada_has_its_own_spaces() {
    let keys = "Il dit \"oui\" ! Et l'an: 1";
    assert_eq!(typed("en", keys), keys);
    assert_eq!(
        typed("frp", keys),
        keys,
        "another language that starts the same"
    );
    assert_eq!(typed("fr-CA", keys), "Il dit «~oui~» ! Et l’an~: 1");
}

#[test]
fn each_rule_can_be_off() {
    let keys = "l'\"un\" ! a -- b...";
    let count = |options| {
        let mut ed = editor("fr", options);
        type_all(&mut ed, keys);
        let text = ed.doc().plain_text();
        ["’", "«", "\u{202f}", "–", "…"].map(|s| text.contains(s))
    };
    assert_eq!(count(Options::ALL), [true; 5]);
    assert_eq!(count(Options::NONE), [false; 5]);
    for (i, options) in [
        Options {
            apostrophes: false,
            ..Options::ALL
        },
        Options {
            quotes: false,
            ..Options::ALL
        },
        Options {
            spaces: false,
            ..Options::ALL
        },
        Options {
            dashes: false,
            ..Options::ALL
        },
        Options {
            ellipsis: false,
            ..Options::ALL
        },
    ]
    .into_iter()
    .enumerate()
    {
        let mut expected = [true; 5];
        expected[i] = false;
        assert_eq!(count(options), expected, "{options:?}");
    }
}

#[test]
fn undo_gives_back_what_was_typed_and_marks_are_kept() {
    let mut ed = editor("fr", Options::ALL);
    type_all(&mut ed, "a \"");
    ed.undo();
    assert_eq!(ed.doc().first().text, "a \"");

    let mut ed = editor("fr", Options::ALL);
    ed.toggle_mark(Mark::Bold, 0.0);
    type_all(&mut ed, "\"l'un\" !");
    let b = ed.doc().first();
    let bold: Vec<_> = b.spans.iter().map(|s| (s.start, s.end)).collect();
    assert_eq!(bold, [(0, b.char_len())], "{:?}", b.text);
}

#[test]
fn the_text_after_the_caret_and_the_other_cells_dont_count() {
    let mut ed = editor("fr", Options::ALL);
    ed.insert_text("un» deux", 0.0);
    ed.move_caret(Motion::BlockStart, false);
    ed.type_text("\"", 0.0);
    assert_eq!(ed.doc().first().text, "«\u{a0}un» deux");

    // A quote opened in the first cell isn't closed by one in the second.
    let text = format!("«\u{a0}a{}", table::empty_text(1, 2));
    let mut ed = Editor::new(Document::from_blocks([(
        BlockKind::Table(Table {
            aligns: vec![Align::None; 2],
            ..Table::default()
        }),
        text.clone(),
    )]));
    ed.set_typography(Typography::new("fr", Options::ALL));
    ed.move_caret(Motion::BlockEnd, false);
    type_all(&mut ed, "\"b\" ?");
    assert_eq!(
        ed.doc().first().text,
        format!("{text}«\u{a0}b\u{a0}»\u{202f}?")
    );
}
