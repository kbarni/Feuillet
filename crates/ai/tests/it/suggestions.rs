//! An answer taken whole, in part, or not at all.

use feuillet_ai::{Passage, Suggestions, Task};
use feuillet_core::diff::Tag;
use feuillet_core::{Document, Editor, Pos, Selection};

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

struct Case {
    doc: Document,
    passage: Passage,
    suggestions: Suggestions,
}

impl Case {
    /// The answer to a task on the whole document.
    fn new(task: Task, md: &str, answer: &str) -> Res<Self> {
        let doc = feuillet_md::read(md);
        let sel = Selection {
            anchor: Pos::new(doc.first().id, 0),
            head: Pos::new(doc.last().id, doc.last().char_len()),
        };
        let passage = match task {
            Task::Change => Passage::to_change(&doc, sel),
            _ => Passage::new(&doc, sel),
        };
        let passage = passage.ok_or("something to send")?;
        let rewrite = passage.read(task, answer).map_err(|e| format!("{e:?}"))?;
        // Taken whole, it is the answer.
        let whole = passage.applied(&doc, &rewrite).ok_or("changed since")?;
        let suggestions = passage.suggestions(task, rewrite);
        let case = Self {
            doc,
            passage,
            suggestions,
        };
        let n = case.suggestions.list.len();
        assert_eq!(
            case.with(&vec![true; n])?,
            feuillet_md::write_blocks(None, &whole)
        );
        assert_eq!(
            case.with(&vec![false; n])?,
            if n == 0 {
                case.with(&[])?
            } else {
                md.to_owned()
            }
        );
        Ok(case)
    }

    /// The document with the suggestions that are on.
    fn with(&self, on: &[bool]) -> Res<String> {
        let rewrite = self.suggestions.chosen(on);
        let blocks = self.passage.applied(&self.doc, &rewrite);
        let mut ed = Editor::new(self.doc.clone());
        ed.replace_document(blocks.ok_or("changed since")?, None, 0.0);
        Ok(feuillet_md::write(ed.doc()))
    }

    /// The document with only this one.
    fn only(&self, n: usize) -> Res<String> {
        let on: Vec<bool> = (0..self.suggestions.list.len()).map(|i| i == n).collect();
        self.with(&on)
    }

    /// What each one shows: `[removed]`, `{added}`, lines separated by `/`.
    fn shown(&self) -> Vec<String> {
        let line = |l: &feuillet_ai::Pieces| -> String {
            let piece = |(tag, t): &(Tag, String)| match tag {
                Tag::Same => t.clone(),
                Tag::Removed => format!("[{t}]"),
                Tag::Added => format!("{{{t}}}"),
            };
            l.iter().map(piece).collect()
        };
        let lines =
            |s: &feuillet_ai::Suggestion| s.lines.iter().map(line).collect::<Vec<_>>().join("/");
        self.suggestions.list.iter().map(lines).collect()
    }
}

#[test]
fn each_correction_can_be_taken_alone() -> Res {
    let md = "Les **chta** dorment, il fait nuits.\n\nVoir $x^2$ et la [note](n.md) la.\n";
    let c = Case::new(
        Task::Correct,
        md,
        "Les **chats** dorment, il fait nuit.\n\nVoir ⟦1⟧ et la [note](#1) là.",
    )?;
    assert_eq!(
        c.shown(),
        [
            "Les [**chta**]{**chats**} dorment, il fait …",
            "… dorment, il fait [nuits]{nuit}.",
            "Voir $x^2$ et la note [la]{là}.",
        ]
    );
    assert_eq!(c.only(0)?, md.replace("chta", "chats"));
    assert_eq!(c.only(1)?, md.replace("nuits", "nuit"));
    assert_eq!(c.only(2)?, md.replace(" la.", " là."));
    assert_eq!(
        c.with(&[true, false, true])?,
        md.replace("chta", "chats").replace(" la.", " là.")
    );
    Ok(())
}

#[test]
fn a_text_written_anew_is_taken_by_sentences() -> Res {
    let md = "Le chat dort sur le tapis. Il pleut. Le chien mange sa soupe ce soir.\n";
    let c = Case::new(
        Task::Reformulate,
        md,
        "Le chat dort bien sur ce tapis. Il pleut. Ce soir, le chien mange de la soupe.",
    )?;
    assert_eq!(c.suggestions.list.len(), 2, "{:?}", c.shown());
    assert_eq!(c.only(0)?, md.replace("dort sur le", "dort bien sur ce"));
    assert_eq!(
        c.only(1)?,
        "Le chat dort sur le tapis. Il pleut. Ce soir, le chien mange de la soupe.\n"
    );
    Ok(())
}

#[test]
fn sentences_added_or_removed_leave_one_space_between_the_others() -> Res {
    let md = "Un chat dort.\n";
    let c = Case::new(
        Task::Change,
        md,
        "Un chat dort. La pluie tombe dehors.\n\nPersonne ne vient.",
    )?;
    assert_eq!(
        c.shown(),
        ["{La pluie tombe dehors.}", "{Personne ne vient.}"]
    );
    assert_eq!(c.only(0)?, "Un chat dort. La pluie tombe dehors.\n");
    assert_eq!(c.only(1)?, "Un chat dort.\n\nPersonne ne vient.\n");

    let md = "Un chat dort. La pluie tombe dehors. Personne ne vient ici.\n";
    let c = Case::new(Task::Reformulate, md, "Personne ne vient plus ici.")?;
    assert_eq!(c.suggestions.list.len(), 2, "{:?}", c.shown());
    assert_eq!(c.only(0)?, "Personne ne vient ici.\n");
    assert_eq!(c.only(1)?, md.replace("vient ici", "vient plus ici"));
    Ok(())
}

#[test]
fn paragraphs_of_a_developed_idea_are_taken_one_by_one() -> Res {
    let c = Case::new(
        Task::Develop,
        "Une idée.\n",
        "Une idée.\n\nPuis deux.\n\nEt trois.",
    )?;
    assert_eq!(c.shown(), ["{Puis deux.}", "{Et trois.}"]);
    assert_eq!(c.only(1)?, "Une idée.\n\nEt trois.\n");
    Ok(())
}

#[test]
fn blocks_that_become_others_are_taken_together() -> Res {
    let md = "# Titre\n\nUn, deux et trois.\n\nLa fin du texte est là.\n";
    let c = Case::new(
        Task::Change,
        md,
        "# Titre\n\n- Un\n- Deux\n- Trois\n\nLa fin du texte est proche.",
    )?;
    assert_eq!(c.suggestions.list.len(), 2, "{:?}", c.shown());
    assert_eq!(
        c.only(0)?,
        "# Titre\n\n- Un\n- Deux\n- Trois\n\nLa fin du texte est là.\n"
    );
    assert_eq!(c.only(1)?, md.replace("là", "proche"));
    Ok(())
}

#[test]
fn a_formula_or_a_citation_is_never_cut() -> Res {
    let md = "On a $a + b. c$ selon [@smith2020, p. 3] donc.\n";
    let c = Case::new(Task::Change, md, "On a selon ⟦2⟧ donc ⟦1⟧ ici.")?;
    assert_eq!(c.suggestions.list.len(), 1, "{:?}", c.shown());
    let c = Case::new(Task::Correct, md, "On a ⟦2⟧ selon ⟦1⟧ donc.")?;
    for n in 0..c.suggestions.list.len() {
        let out = c.only(n)?;
        let left = out
            .replace("$a + b. c$", "")
            .replace("[@smith2020, p. 3]", "");
        assert!(!left.contains(['$', '@', '[', '+', '3']), "{out}");
    }
    Ok(())
}

#[test]
fn an_answer_that_changes_nothing_has_no_suggestion() -> Res {
    let c = Case::new(Task::Correct, "Un *mot* juste.\n", "Un *mot* juste.")?;
    assert!(c.suggestions.list.is_empty());
    Ok(())
}

#[test]
fn a_translation_is_taken_by_paragraphs_and_keeps_links_and_formulas() -> Res {
    let md =
        "Le **chat** dort. Il pleut.\n\n## Une note\n\nVoir $x^2$ et la [note](n.md).\n\nParis.\n";
    let answer = "The **cat** sleeps. It rains.\n\nA note\n\nSee ⟦1⟧ and the [note](#1).\n\nParis.";
    let c = Case::new(Task::Translate, md, answer)?;
    assert_eq!(c.suggestions.list.len(), 3, "{:?}", c.shown());
    assert_eq!(
        c.shown()[0],
        "[Le **chat** dort. Il pleut.]/{The **cat** sleeps. It rains.}"
    );
    assert_eq!(c.only(1)?, md.replace("Une note", "A note"));
    assert_eq!(
        c.only(2)?,
        md.replace("Voir $x^2$ et la [note]", "See $x^2$ and the [note]")
    );
    let lost = answer.replace("⟦1⟧", "it");
    assert!(c.passage.read(Task::Translate, &lost).is_err());
    Ok(())
}
