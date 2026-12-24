use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use feuillet_core::{BlockKind, Document};
use feuillet_proof::{Grammar, Proof, Remark};

type Res = Result<(), Box<dyn std::error::Error>>;

fn grammar(tag: &str) -> (Grammar, Receiver<()>) {
    let (wake, woken) = channel();
    let mut g = Grammar::new(move || {
        let _ = wake.send(());
    });
    g.set_language(Some(tag));
    (g, woken)
}

fn doc(md: &str) -> Document {
    feuillet_md::read(md)
}

/// The remarks on the first block, once it is checked, with the text each one is on.
fn found(
    g: &mut Grammar,
    woken: &Receiver<()>,
    d: &Document,
) -> Result<Vec<(String, Remark)>, Box<dyn std::error::Error>> {
    loop {
        g.poll();
        let r = g.remarks(d.first());
        if r.complete {
            let text = |r: &Remark| {
                let chars = d.first().text.chars();
                chars.skip(r.start).take(r.end - r.start).collect()
            };
            return Ok(r.list.into_iter().map(|r| (text(&r), r)).collect());
        }
        woken.recv_timeout(Duration::from_secs(60))?;
    }
}

fn texts(list: &[(String, Remark)]) -> Vec<&str> {
    list.iter().map(|(t, _)| t.as_str()).collect()
}

#[test]
fn a_mistake_in_english_comes_with_its_correction() -> Res {
    let (mut g, woken) = grammar("en-GB");
    // The accents and the bold text before it don't move the mistake.
    let list = found(
        &mut g,
        &woken,
        &doc("At the **café**, he go to the the bar.\n"),
    )?;
    assert_eq!(texts(&list), ["go", "the the"]);
    assert_eq!(list[0].1.fixes, ["goes"]);
    assert_eq!(list[1].1.fixes, ["the"]);
    assert!(list.iter().all(|(_, r)| !r.message.is_empty()));
    Ok(())
}

#[test]
fn only_english_is_checked() -> Res {
    let (mut g, woken) = grammar("fr");
    let d = doc("He go to the the bar.\n");
    assert!(!g.is_active());
    assert!(found(&mut g, &woken, &d)?.is_empty());
    g.set_language(Some("en"));
    assert!(g.is_active());
    assert!(!found(&mut g, &woken, &d)?.is_empty());
    Ok(())
}

#[test]
fn code_formulas_and_spelling_are_left_alone() -> Res {
    let (mut g, woken) = grammar("en");
    for md in [
        "Run `the the` and `he go` first.\n",
        "The value is the $x$ the reader expects.\n",
        "See https://example.org/the/the and the `a` a user typed.\n",
        "We recieved the vinne from Keresztes.\n",
        "- apples\n",
        "egui draws the layout, and the callback must first be on the roadmap.\n",
        "The file name and its backlinks take 30 MB, written in 3 ms by typst.\n",
    ] {
        let list = found(&mut g, &woken, &doc(md))?;
        assert!(list.is_empty(), "{md}: {list:?}");
    }
    Ok(())
}

#[test]
fn a_word_is_not_repeated_from_one_cell_to_the_next() -> Res {
    let (mut g, woken) = grammar("en");
    let d = doc("| the | the |\n|---|---|\n| yield | yield |\n");
    let list = found(&mut g, &woken, &d)?;
    assert!(list.is_empty(), "{list:?}");
    let d = doc("| he go home | x |\n|---|---|\n| it is | the the cat |\n");
    assert_eq!(texts(&found(&mut g, &woken, &d)?), ["go", "the the"]);
    Ok(())
}

#[test]
fn curly_apostrophes_are_read_and_written() -> Res {
    let (mut g, woken) = grammar("en");
    let list = found(&mut g, &woken, &doc("He don’t know.\n"))?;
    assert_eq!(texts(&list), ["don’t"]);
    assert_eq!(list[0].1.fixes, ["doesn’t"]);
    Ok(())
}

#[test]
fn an_ignored_remark_is_not_made_again() -> Res {
    let (mut g, woken) = grammar("en");
    let d = doc("He go home, and the the cat sleeps.\n");
    let list = found(&mut g, &woken, &d)?;
    g.ignore(&list[0].1.message, &list[0].0);
    assert_eq!(texts(&found(&mut g, &woken, &d)?), ["the the"]);
    Ok(())
}

#[test]
fn remarks_follow_the_text_while_it_is_typed() -> Res {
    let (mut g, woken) = grammar("en");
    let mut d = doc("He go home, then she sleeps and the the cat too.\n");
    let before = found(&mut g, &woken, &d)?;
    assert_eq!(before.len(), 2);
    let id = d.first().id;
    // Without waiting for the new check.
    let at = feuillet_core::Pos::new(id, 12);
    let mut ed = feuillet_core::Editor::new(d);
    ed.set_selection(feuillet_core::Selection::caret(at));
    ed.insert_text("now ", 0.0);
    d = ed.doc().clone();
    let now = g.remarks(d.first());
    assert!(!now.complete);
    let starts: Vec<usize> = now.list.iter().map(|r| r.start).collect();
    assert_eq!(starts, [before[0].1.start, before[1].1.start + 4]);
    Ok(())
}

#[test]
fn odd_text_does_not_stop_the_checks() -> Res {
    let (mut g, woken) = grammar("en");
    let odd = [
        "“ ’ ‘ ” … — ' \" ( [ .",
        "\u{200B}\u{AD}é\u{301} 🇫🇷👩‍🔬 the\u{A0}the",
        "1.1.1.1 1st 2th $5 5$ 3,14 10:99 -- --- ,, ;; ??!!",
        "’s ’ll don’ 'n' a an A An I i",
        "漢字 кот the עברית the",
    ];
    for text in odd {
        let d = Document::from_blocks([(BlockKind::Paragraph, text.to_owned())]);
        for (_, r) in found(&mut g, &woken, &d)? {
            assert!(r.start < r.end && r.end <= text.chars().count());
        }
    }
    assert!(!found(&mut g, &woken, &doc("He go home.\n"))?.is_empty());
    Ok(())
}

#[test]
fn a_misspelled_word_hides_the_remark_on_it() -> Res {
    let dir = tempfile::tempdir()?;
    super::write(
        dir.path(),
        "en_US",
        super::UTF8,
        &["he", "home", "the", "cat"],
    )?;
    let (wake, woken) = channel();
    let other = wake.clone();
    let mut checker = feuillet_proof::Checker::new(vec![dir.path().to_path_buf()], move || {
        let _ = other.send(());
    });
    checker.set_language(Some("en"));
    let mut g = Grammar::new(move || {
        let _ = wake.send(());
    });
    g.set_language(Some("en"));
    let mut p = Proof {
        checker: Some(checker),
        grammar: Some(g),
    };
    let d = doc("He go home, the the cat.\n");
    let all = loop {
        if let Some(c) = &mut p.checker {
            c.poll();
        }
        if let Some(g) = &mut p.grammar {
            g.poll();
        }
        let all = p.check(d.first());
        if all.complete {
            break all;
        }
        woken.recv_timeout(Duration::from_secs(60))?;
    };
    assert_eq!(all.words, [(3, 5)]);
    let on: Vec<_> = all.remarks.iter().map(|r| (r.start, r.end)).collect();
    assert_eq!(on, [(12, 19)]);
    assert_eq!(all.next(0), Some((3, 5)));
    assert_eq!(all.next(4), Some((12, 19)));
    Ok(())
}

/// Some rules of Harper print what they read: in a terminal it would be drawn over the page.
#[test]
fn the_text_is_not_printed() -> Res {
    const ALONE: &str = "FEUILLET_TEST_ALONE";
    if std::env::var_os(ALONE).is_some() {
        let (mut g, woken) = grammar("en");
        for text in [
            "The IME of the vineyard is open, and the vineyard seems like old.",
            "It is a chicken and egg vineyard, a chicken-and-egg problem.",
            "I am looking forward to see the vineyard, I look forward to hear it.",
            "He go to the the vineyard.",
        ] {
            found(&mut g, &woken, &doc(text))?;
        }
        return Ok(());
    }
    let out = std::process::Command::new(std::env::current_exe()?)
        .args(["--exact", "grammar::the_text_is_not_printed", "--nocapture"])
        .env(ALONE, "1")
        .output()?;
    let said = [out.stdout, out.stderr].concat();
    let said = String::from_utf8_lossy(&said);
    assert!(out.status.success() && said.contains("1 passed"), "{said}");
    for word in ["vineyard", "IME", "chicken", "forward", "span:", "gerund"] {
        assert!(!said.contains(word), "{said}");
    }
    Ok(())
}
