//! What is sent of a document, and what an answer can do to it.

use feuillet_ai::{Passage, Unusable};
use feuillet_core::{Document, Editor, Pos, Selection};

type Res = Result<(), Box<dyn std::error::Error>>;

const DOC: &str = "---\ntitle: Secret title\nlang: fr\n---\n\n\
# Les résultat {#sec:res}\n\n\
Voir [[Notes privées/Budget|le budjet]], [la note](../secret/plan.md) et **[la note](../secret/plan.md)** \
de $x^2$[^1], dans @fig:un et [@smith2020, p. 3]. ^abc123\n\n\
| a | b |\n|---|---|\n| 1 | 2 |\n\n\
- un *item* `code_1`\n- deux <kbd>K</kbd> ⟦3⟧\n\n\
```rust\nlet secret = 1;\n```\n\n\
[^1]: La notte.\n";

fn all(doc: &Document) -> Selection {
    Selection {
        anchor: Pos::new(doc.first().id, 0),
        head: Pos::new(doc.last().id, doc.last().char_len()),
    }
}

/// Applies an answer the way the app does.
fn apply(doc: Document, p: &Passage, answer: &str) -> Result<String, Box<dyn std::error::Error>> {
    let rewrite = p.read(answer).map_err(|e| format!("{e:?}: {answer}"))?;
    let blocks = p.applied(&doc, &rewrite).ok_or("changed since")?;
    let fm = doc.front_matter.clone();
    let mut ed = Editor::new(doc);
    ed.replace_document(blocks, fm, 0.0);
    Ok(feuillet_md::write(ed.doc()))
}

#[test]
fn names_paths_properties_and_code_stay_here() -> Res {
    let doc = feuillet_md::read(DOC);
    let p = Passage::new(&doc, all(&doc)).ok_or("something to send")?;
    let sent = p.text();
    for private in [
        "Secret", "secret", "priv", "Budget", "plan", "abc123", "sec:res", "smith", "x^2", "kbd",
        "|", "fig:un",
    ] {
        assert!(!sent.contains(private), "{private} in:\n{sent}");
    }
    assert!(sent.starts_with("Les résultat\n\nVoir "), "{sent}");
    assert!(sent.contains("[la note](#1)"), "{sent}");
    assert!(p.is_whole_document() && p.leaves_out());
    Ok(())
}

#[test]
fn the_same_text_back_changes_nothing_and_a_correction_only_itself() -> Res {
    let doc = || feuillet_md::read(DOC);
    let canonical = feuillet_md::write(&doc());
    let d = doc();
    let p = Passage::new(&d, all(&d)).ok_or("something to send")?;
    let sent = p.text().to_owned();
    assert_eq!(apply(d, &p, &sent)?, canonical);

    for wrap in ["```markdown\n", "```\n"] {
        let d = doc();
        let p = Passage::new(&d, all(&d)).ok_or("something to send")?;
        let answer = sent
            .replace("Les résultat", "Les résultats")
            .replace("La notte", "La note");
        let expected = canonical
            .replace("Les résultat", "Les résultats")
            .replace("La notte", "La note");
        assert_eq!(apply(d, &p, &format!("{wrap}{answer}\n```"))?, expected);
    }
    Ok(())
}

#[test]
fn an_answer_that_loses_or_adds_something_is_refused() -> Res {
    let doc = feuillet_md::read(DOC);
    let p = Passage::new(&doc, all(&doc)).ok_or("something to send")?;
    let sent = p.text();
    let first = sent.find('⟦').ok_or("an element")?;
    let end = first + sent[first..].find('⟧').ok_or("its end")? + '⟧'.len_utf8();
    let element = &sent[first..end];
    for (what, answer) in [
        ("an element lost", sent.replace(element, "")),
        (
            "an element twice",
            sent.replace(element, &format!("{element}{element}")),
        ),
        ("an unknown element", sent.replace(element, "⟦99⟧")),
        ("a link lost", sent.replace("(#1)", "")),
        ("a paragraph lost", sent.replacen("\n\n", " ", 1)),
        ("a comment", format!("Here it is:\n\n{sent}")),
        ("a heading", format!("# {sent}")),
        ("nothing", String::new()),
    ] {
        assert_eq!(p.read(&answer), Err(Unusable), "{what}");
    }
    Ok(())
}

#[test]
fn an_answer_brings_in_no_link_picture_or_html() -> Res {
    let doc = feuillet_md::read("Un mot.\n");
    let p = Passage::new(&doc, all(&doc)).ok_or("something to send")?;
    let answer = "Un [mot](https://example.org) ![](https://example.org/p.png) <kbd>x</kbd>.";
    let out = feuillet_md::read(&apply(doc, &p, answer)?);
    assert!(out.first().spans.is_empty(), "{:?}", out.first().spans);
    Ok(())
}

#[test]
fn only_the_selection_is_sent_and_changed() -> Res {
    let doc = feuillet_md::read("Il **mange** des pome. Il boivent.\n\nSuite.\n");
    let id = doc.first().id;
    let sel = Selection {
        anchor: Pos::new(id, 19),
        head: Pos::new(id, 0),
    };
    // The caret alone means its whole block.
    let p = Passage::new(&doc, Selection::caret(sel.anchor)).ok_or("something to send")?;
    assert_eq!(p.text(), "Il **mange** des pome. Il boivent.");
    let p = Passage::new(&doc, sel).ok_or("something to send")?;
    assert_eq!(p.text(), "Il **mange** des pome.");
    assert!(!p.is_whole_document());
    assert_eq!(
        apply(doc, &p, "Il **mange** des pommes.")?,
        "Il **mange** des pommes. Il boivent.\n\nSuite.\n"
    );
    Ok(())
}

#[test]
fn an_answer_for_a_text_changed_since_is_not_applied() -> Res {
    let mut ed = Editor::new(feuillet_md::read("Un mott.\n\nAutre.\n"));
    let first = ed.doc().first().id;
    let p = Passage::new(ed.doc(), Selection::caret(Pos::new(first, 0))).ok_or("a passage")?;
    let answer = p.read("Un mot.").map_err(|_| "usable")?;
    // Elsewhere it doesn't matter.
    ed.set_selection(Selection::caret(Pos::new(ed.doc().last().id, 0)));
    ed.insert_text("Et ", 0.0);
    assert!(p.applied(ed.doc(), &answer).is_some());
    ed.set_selection(Selection::caret(Pos::new(first, 0)));
    ed.insert_text("Et ", 0.0);
    assert!(p.applied(ed.doc(), &answer).is_none());
    Ok(())
}

#[test]
fn nothing_to_correct_is_nothing_to_send() {
    for md in ["", "$x$ [[Note]]\n", "```\ncode\n```\n", "***\n"] {
        let doc = feuillet_md::read(md);
        assert!(Passage::new(&doc, all(&doc)).is_none(), "{md:?}");
    }
}
