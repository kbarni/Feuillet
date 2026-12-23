//! What is sent of a document, and what an answer can do to it.

use feuillet_ai::{Passage, Task, Unusable};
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
    apply_to(Task::Correct, doc, p, answer)
}

fn apply_to(
    task: Task,
    doc: Document,
    p: &Passage,
    answer: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let rewrite = p
        .read(task, answer)
        .map_err(|e| format!("{e:?}: {answer}"))?;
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
        assert_eq!(p.read(Task::Reformulate, &answer), Err(Unusable), "{what}");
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
    let answer = p.read(Task::Correct, "Un mot.").map_err(|_| "usable")?;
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

/// Develops the block that starts with `start`, or its part `sel`.
fn develop(
    md: &str,
    start: &str,
    sel: Option<(usize, usize)>,
    answer: &str,
) -> Result<String, String> {
    let doc = feuillet_md::read(md);
    let b = doc.blocks().iter().find(|b| b.text.starts_with(start));
    let id = b.ok_or("no such block")?.id;
    let (from, to) = sel.unwrap_or((0, 0));
    let sel = Selection {
        anchor: Pos::new(id, from),
        head: Pos::new(id, to),
    };
    let p = Passage::new(&doc, sel).ok_or("something to send")?;
    apply_to(Task::Develop, doc, &p, answer).map_err(|e| e.to_string())
}

#[test]
fn an_idea_developed_gets_paragraphs_after_its_own() {
    let same = |md: &str, start, sel, answer, expected: &str| {
        assert_eq!(
            develop(md, start, sel, answer).as_deref(),
            Ok(expected),
            "{md}"
        );
    };
    same(
        "Un. ^abcd\n\nFin.\n",
        "Un",
        None,
        "Un.\n\nDeux.",
        "Un. ^abcd\n\nDeux.\n\nFin.\n",
    );
    // The rest of a paragraph goes on after what was added to a part of it.
    let md = "Un. Reste **gras**.\n";
    same(
        md,
        "Un",
        Some((0, 3)),
        "Un.\n\nDeux.",
        "Un.\n\nDeux. Reste **gras**.\n",
    );
    // Under a title, which stays, repeated or not.
    let expected = "# Titre {#sec:a}\n\nUn.\n\nDeux.\n\nFin.\n";
    for answer in ["Un.\n\nDeux.", "Titre\n\nUn.\n\nDeux."] {
        same(
            "# Titre {#sec:a}\n\nFin.\n",
            "Titre",
            None,
            answer,
            expected,
        );
    }
    // An item becomes several, and keeps the items under it.
    let md = "- un\n  - sous\n- fin\n";
    same(
        md,
        "un",
        None,
        "un\n\ndeux",
        "- un\n  - sous\n- deux\n- fin\n",
    );
    // In a note, the paragraphs are the note's.
    let md = "A[^1].\n\n[^1]: Note.\n";
    same(
        md,
        "Note",
        None,
        "Note.\n\nSuite.",
        "A[^1].\n\n[^1]: Note.\n\n    Suite.\n",
    );
}

#[test]
fn only_an_idea_developed_gets_more_paragraphs_and_never_loses_a_note() -> Res {
    let doc = feuillet_md::read("# T\n\nUn[^1].\n\n[^1]: Note.\n");
    let un = Selection::caret(Pos::new(doc.blocks()[1].id, 0));
    let p = Passage::new(&doc, un).ok_or("something to send")?;
    let more = "Un⟦1⟧.\n\nDeux.";
    assert!(p.read(Task::Develop, more).is_ok());
    for (task, answer) in [
        (Task::Correct, more),
        (Task::Reformulate, more),
        (Task::Develop, "Un.\n\nDeux."),
        (Task::Develop, "Un⟦1⟧.\n\n- Deux."),
    ] {
        assert_eq!(p.read(task, answer), Err(Unusable), "{task:?} {answer}");
    }
    // A heading and its text: which one a new paragraph belongs to isn't known.
    let p = Passage::new(&doc, all(&doc)).ok_or("something to send")?;
    assert!(p.read(Task::Develop, "T\n\nUn⟦1⟧.\n\nNote.").is_ok());
    assert!(
        p.read(Task::Develop, "T\n\nUn⟦1⟧.\n\nPlus.\n\nNote.")
            .is_err()
    );
    Ok(())
}

#[test]
fn feedback_reads_the_document_with_its_structure() -> Res {
    let doc = feuillet_md::read(DOC);
    let p = Passage::document(&doc).ok_or("something to send")?;
    let sent = p.text();
    for private in ["Secret", "secret", "Budget", "plan", "smith", "x^2"] {
        assert!(!sent.contains(private), "{private} in:\n{sent}");
    }
    assert!(sent.starts_with("# Les résultat\n\nVoir "), "{sent}");
    assert!(sent.contains("\n- un *item*"), "{sent}");
    assert!(p.is_whole_document() && p.leaves_out());

    // What it says of an element shows the element; it brings in no link or picture.
    let answer = "## Points\n\n- **⟦2⟧** et ⟦99⟧ [ici](https://example.org)\n\n![](https://example.org/p.png)";
    let said = p.comments(answer);
    assert_eq!(said.len(), 3);
    // The note right after the formula goes with it.
    assert_eq!(said[1].text, "$x^2$[^1] et ⟦99⟧ ici");
    let marks = said.iter().flat_map(|b| &b.spans).map(|s| &s.mark);
    assert_eq!(marks.collect::<Vec<_>>(), [&feuillet_core::Mark::Bold]);
    Ok(())
}
