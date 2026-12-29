//! Typography: what typing gives, character by character.

use feuillet_core::table::{self, Table};
use feuillet_core::typography::{Options, QuoteStyle, Typography};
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
        "`let s = \"l'un\"; x -> y => z`",
        "$a -> b <- c$",
        "<!-- a -->",
        "a --> b ==> c",
        "a <= b >= c",
        "x<-1 et",
        "$f'(x) \"a\"; b$",
        "[[Note: l'été",
        "[voir @a; @b]",
        "[texte](a.md \"l'un\")",
        "<a href=\"x\">",
        "![l](a.png){#fig:a alt=\"b\"}",
    ] {
        let mut plain = editor("en", Options::NONE);
        type_all(&mut plain, keys);
        for tag in ["fr", "en", "de", "sv"] {
            assert_eq!(typed(tag, keys), plain.doc().plain_text(), "{tag} {keys:?}");
        }
    }
    assert_eq!(typed("fr", "Voir ![x"), "Voir ![x", "a picture's sign");
}

#[test]
fn only_french_has_spaces_and_dashes_and_canada_has_its_own_spaces() {
    let keys = "Il dit \"oui\" ! Et l'an: 1";
    let plain = "un ! deux: trois... quatre -- cinq";
    // The second is another language that starts the same.
    for tag in ["en", "frp", "de"] {
        assert_eq!(typed(tag, plain), plain, "{tag}");
    }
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

#[test]
fn each_language_has_its_quotes() {
    let keys = "a \"b \"c\" d\" (\"e\").";
    for (tag, shown) in [
        ("en-GB", "a “b ‘c’ d” (“e”)."),
        ("de", "a „b ‚c‘ d“ („e“)."),
        ("de_CH", "a «b ‹c› d» («e»)."),
        ("hu", "a „b »c« d” („e”)."),
        ("pl", "a „b «c» d” („e”)."),
        ("ru", "a «b „c“ d» («e»)."),
        ("it", "a «b “c” d» («e»)."),
        ("pt-BR", "a “b ‘c’ d” (“e”)."),
        ("pt-PT", "a «b “c” d» («e»)."),
        ("sv", "a ”b ’c’ d” (”e”)."),
    ] {
        assert_eq!(typed(tag, keys), shown, "{tag}");
    }
}

#[test]
fn the_style_chosen_goes_before_the_language_and_closes_what_it_opens() {
    for style in QuoteStyle::ALL {
        let options = Options {
            style: Some(style),
            ..Options::ALL
        };
        let mut texts = ["en", "fr", "hu"].map(|tag| {
            let mut ed = editor(tag, options);
            type_all(&mut ed, "\"a \"b\" c\" d \"e\"");
            ed.doc().plain_text()
        });
        assert!(!texts[0].contains('"'), "{style:?}: {}", texts[0]);
        texts.sort();
        assert_eq!(texts[0], texts[2], "{style:?}");
    }
}

#[test]
fn apostrophes_and_single_quotes_are_told_apart() {
    for (tag, keys, shown) in [
        ("en", "\"I don't,\" he said", "“I don’t,” he said"),
        ("en", "'It's no.' Yes", "‘It’s no.’ Yes"),
        ("en", "\"He said 'no'\" x", "“He said ‘no’” x"),
        ("en", "'He said \"no\"' x", "‘He said “no”’ x"),
        ("en", "\"the dogs'\" x", "“the dogs’” x"),
        (
            "en",
            "'tis the '90s, rock 'n' roll",
            "’tis the ’90s, rock ’n’ roll",
        ),
        ("nl", "'s avonds in 't bos", "’s avonds in ’t bos"),
        ("de", "'Wort' und geht's", "'Wort' und geht’s"),
        ("it", "l'\"albero\" x", "l’«albero» x"),
        ("en", "a 5' wall, 6\" deep", "a 5' wall, 6\" deep"),
    ] {
        assert_eq!(typed(tag, keys), shown, "{tag} {keys:?}");
    }
}

#[test]
fn arrows_are_drawn_when_asked_for() {
    let keys = "a -> b <- c <-> d => e <=> f->g <- ";
    assert_eq!(typed("en", keys), "a → b ← c ↔ d ⇒ e ⇔ f→g ← ");
    assert_eq!(typed("fr", keys), typed("en", keys));
    let mut ed = editor("en", Options::default());
    type_all(&mut ed, keys);
    assert_eq!(ed.doc().plain_text(), keys, "off by default");

    let mut ed = editor("en", Options::ALL);
    type_all(&mut ed, "a ->");
    ed.undo();
    assert_eq!(ed.doc().plain_text(), "a ->");
}
