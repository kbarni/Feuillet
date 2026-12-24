use super::*;

use feuillet_tui::Places;

fn with_dictionary(text: &str) -> Result<Bench, Box<dyn Error>> {
    let mut b = Bench::new(&[("a.md", text)])?;
    let dir = b.dir.path().join("dictionaries");
    std::fs::create_dir(&dir)?;
    std::fs::write(
        dir.join("fr.aff"),
        "SET UTF-8\nTRY esianrtolcdugmphbyfvkwzéè\n",
    )?;
    std::fs::write(dir.join("fr.dic"), "3\nla\nforêt\nnoire\n")?;
    b.app.set_spelling(Places {
        dictionaries: vec![dir],
        words: Some(b.dir.path().join("words.txt")),
    });
    Ok(b)
}

#[test]
fn a_mistake_is_found_and_corrected_from_the_keyboard() -> Res {
    let mut b = with_dictionary("---\nlang: fr\n---\n\nla forêt noire\n\nla forêtt\n")?;
    b.wait(0.1);
    b.key(KeyCode::F(7));
    b.until(|b| b.app.page.editor.selected_text() == "forêtt");
    b.alt(';');
    b.until(|b| b.shows("Add to the dictionary") && !b.shows("Looking for"));
    b.key(KeyCode::Enter);
    assert!(
        b.text().ends_with("\n\nla forêt\n"),
        "{}\n{}",
        b.text(),
        b.screen()
    );
    Ok(())
}

#[test]
fn a_word_added_is_no_mistake_any_more() -> Res {
    let mut b = with_dictionary("---\nlang: fr\n---\n\nla Garonne\n")?;
    b.wait(0.1);
    b.key(KeyCode::F(7));
    b.until(|b| b.app.page.editor.selected_text() == "Garonne");
    b.alt(';');
    b.until(|b| b.shows("Add to the dictionary") && !b.shows("Looking for"));
    while b.app.page.editor.selected_text() == "Garonne" && b.shows("Add to the dictionary") {
        let (_, y) = b.find("Add to the dictionary")?;
        let at = b.cursor().y;
        b.key(if at < y {
            KeyCode::Down
        } else {
            KeyCode::Enter
        });
    }
    let words = std::fs::read_to_string(b.dir.path().join("words.txt"))?;
    assert!(words.contains("Garonne"));
    b.key(KeyCode::F(7));
    b.until(|b| {
        b.app
            .notice()
            .is_some_and(|n| n.contains("No spelling mistakes"))
    });
    Ok(())
}

#[test]
fn a_mistake_of_grammar_is_explained_and_corrected_from_the_keyboard() -> Res {
    let mut b = Bench::new(&[("a.md", "---\nlang: en\n---\n\nHe go home.\n")])?;
    b.app.set_spelling(Places::default());
    b.wait(0.1);
    b.key(KeyCode::F(7));
    b.until(|b| b.app.page.editor.selected_text() == "go");
    assert!(b.shows("must agree"), "what is wrong: {}", b.screen());
    b.alt(';');
    b.until(|b| b.shows("goes"));
    assert!(!b.shows("Add to the dictionary"));
    b.key(KeyCode::Enter);
    assert!(b.text().ends_with("\n\nHe goes home.\n"), "{}", b.text());
    b.key(KeyCode::F(7));
    b.until(|b| b.shows("No mistakes found"));
    Ok(())
}
