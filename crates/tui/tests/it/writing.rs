//! What helps while writing: focus and typewriter modes, and the Markdown source.

use ratatui::style::Modifier;

use super::*;

impl Bench {
    /// Whether the text is dimmed where it is on screen.
    fn is_dim(&self, text: &str) -> Result<bool, Box<dyn Error>> {
        let (x, y) = self.find(text)?;
        let cell = self.terminal.backend().buffer().cell((x, y));
        Ok(cell.is_some_and(|c| c.modifier.contains(Modifier::DIM)))
    }

    fn kept(&self) -> Prefs {
        Prefs::load(&self.dir.path().join("prefs"))
    }
}

#[test]
fn focus_mode_dims_the_blocks_not_being_written_and_is_kept() -> Res {
    let mut b = Bench::new(&[("a.md", "alpha\n\n# bravo\n\ncharlie\n")])?;
    let dim = |b: &Bench| -> Result<[bool; 3], Box<dyn Error>> {
        Ok([b.is_dim("alpha")?, b.is_dim("bravo")?, b.is_dim("charlie")?])
    };
    assert_eq!(dim(&b)?, [false; 3]);
    b.key(KeyCode::F(8));
    assert_eq!(dim(&b)?, [false, true, true]);
    b.key(KeyCode::Down);
    assert_eq!(dim(&b)?, [true, false, true]);
    // Every selected block is being worked on.
    b.press(KeyCode::Down, SHIFT);
    assert_eq!(dim(&b)?, [true, false, false]);
    assert!(b.kept().focus_mode);
    b.command("Focus mode");
    assert_eq!(dim(&b)?, [false; 3]);
    assert!(!b.kept().focus_mode);
    Ok(())
}

#[test]
fn typewriter_mode_keeps_the_line_in_the_middle_while_writing() -> Res {
    let text: String = (0..40).map(|i| format!("ligne {i}\n\n")).collect();
    let mut b = Bench::new(&[("a.md", &text)])?;
    b.press(KeyCode::End, CTRL);
    let bottom = b.cursor().y;
    b.press(KeyCode::F(8), SHIFT);
    let middle = b.cursor().y;
    assert!(middle < bottom && (8..15).contains(&middle), "{middle}");
    // At the very end of the document too.
    b.type_text("\nété\nfin");
    assert_eq!(b.cursor().y, middle, "{}", b.screen());
    b.key(KeyCode::Up);
    assert_eq!(b.cursor().y, middle);
    // A click moves the caret, not the page.
    let before = b.screen();
    b.click(10, middle - 4);
    assert_eq!(b.cursor().y, middle - 4);
    assert_eq!(b.screen(), before);
    assert!(b.kept().typewriter);
    Ok(())
}

const MARKDOWN: &str = "---\nlang: fr\n---\n\n# Titre\n\nUn **mot** [lien](x)\n\n*  Autre\n";

#[test]
fn the_source_is_the_files_own_text_and_cannot_be_changed() -> Res {
    let mut b = Bench::new(&[("a.md", MARKDOWN)])?;
    b.alt('s');
    // Not as Feuillet would write it.
    assert!(b.shows("*  Autre") && b.shows("lang: fr"), "{}", b.screen());
    assert!(b.is_dim("**mot")? && !b.is_dim("mot** [")?);
    b.press(KeyCode::End, CTRL);
    b.type_text("x\n");
    b.key(KeyCode::Backspace);
    b.key(KeyCode::Down);
    b.ctrl('b');
    b.ctrl('v');
    b.event(Event::Paste("collé".into()));
    assert!(b.app.notice().is_some_and(|n| n.contains("read")));
    b.wait(5.0);
    assert_eq!(b.file("a.md"), MARKDOWN);
    assert!(b.shows("*  Autre"));

    // It is copied as it is written.
    b.ctrl('a');
    b.ctrl('c');
    assert_eq!(b.app.clipboard.read(), MARKDOWN);
    b.key(KeyCode::Esc);
    assert!(!b.shows("**mot**") && b.shows("Autre"), "{}", b.screen());
    Ok(())
}

#[test]
fn the_source_opens_at_the_caret_and_follows_the_document() -> Res {
    let text: String = (0..60).map(|i| format!("## Titre {i}\n\n")).collect();
    let mut b = Bench::new(&[("a.md", &text)])?;
    b.press(KeyCode::End, CTRL);
    b.type_text(" fin");
    b.command("Show the Markdown source");
    assert!(b.shows("## Titre 59 fin"), "{}", b.screen());
    let y = b.find("## Titre 59 fin")?.1;
    assert_eq!(b.cursor().y, y);
    // A command on the document shows the page it changes.
    b.command("Undo");
    assert!(!b.shows("## Titre 59"), "{}", b.screen());
    assert!(!b.text().contains("fin"));
    // Another program changes the file while it is read.
    b.alt('s');
    b.wait(5.0);
    std::fs::write(b.path("a.md"), "autre **texte**\n")?;
    b.until(|b| b.shows("autre **texte**"));
    // Another document is shown as a page.
    b.command("New document");
    assert!(!b.shows("Markdown source"), "{}", b.screen());
    Ok(())
}

#[test]
fn a_daily_goal_is_kept_and_counts_what_is_written() -> Res {
    let mut b = Bench::sized(&[("a.md", "un deux\n")], 120, 24)?;
    b.type_text("avant ");
    b.wait(1.0);
    assert!(!b.shows("Today:"), "{}", b.screen());
    b.command("daily goal");
    b.type_text("beaucoup");
    b.key(KeyCode::Enter);
    assert!(b.shows("is a number"), "{}", b.screen());
    b.ctrl('u');
    b.type_text("50");
    b.key(KeyCode::Enter);
    assert_eq!(b.kept().daily_goal, Some(50));
    b.type_text("trois quatre ");
    b.wait(1.0);
    assert!(b.shows("Today: 2 of 50"), "{}", b.screen());
    Ok(())
}
