use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use feuillet_core::{Block, BlockKind, Document};
use feuillet_proof::{Checker, Status, Suggestions};

use super::{UTF8, write};

type Res = Result<(), Box<dyn std::error::Error>>;

fn doc(text: &str) -> Document {
    Document::from_blocks([(BlockKind::Paragraph, text.to_owned())])
}

/// Waits for the thread until `done`.
fn wait(c: &mut Checker, woken: &Receiver<()>, done: impl Fn(&mut Checker) -> bool) -> Res {
    loop {
        c.poll();
        if done(c) {
            return Ok(());
        }
        woken.recv_timeout(Duration::from_secs(20))?;
    }
}

/// The misspelled words of a block, once they are all looked up.
fn wrong(c: &mut Checker, woken: &Receiver<()>, block: &Block) -> Result<Vec<String>, String> {
    wait(c, woken, |c| c.mistakes(block).complete).map_err(|e| e.to_string())?;
    let chars: Vec<char> = block.text.chars().collect();
    let words = c.mistakes(block).words;
    Ok(words
        .iter()
        .map(|&(a, b)| chars[a..b].iter().collect())
        .collect())
}

fn checker(folder: &std::path::Path) -> (Checker, Receiver<()>) {
    let (wake, woken) = channel();
    let c = Checker::new(vec![folder.to_path_buf()], move || {
        let _ = wake.send(());
    });
    (c, woken)
}

#[test]
fn a_block_is_checked_in_the_language_set() -> Res {
    let dir = tempfile::tempdir()?;
    write(dir.path(), "fr", UTF8, &["le", "chat", "dort"])?;
    write(dir.path(), "en_US", UTF8, &["the", "chat"])?;
    let (mut c, woken) = checker(dir.path());
    let d = doc("Le chat dortt");
    assert!(c.mistakes(d.first()).words.is_empty(), "no language yet");
    c.set_language(Some("fr"));
    wait(&mut c, &woken, |c| {
        *c.status() == Status::Ready("fr".into())
    })?;
    assert_eq!(wrong(&mut c, &woken, d.first())?, ["dortt"]);
    // What was found in French says nothing about English.
    c.set_language(Some("en-US"));
    wait(&mut c, &woken, |c| {
        *c.status() == Status::Ready("en_US".into())
    })?;
    assert_eq!(wrong(&mut c, &woken, d.first())?, ["Le", "dortt"]);
    c.set_language(Some("de"));
    wait(&mut c, &woken, |c| *c.status() == Status::Missing)?;
    assert!(wrong(&mut c, &woken, d.first())?.is_empty());
    Ok(())
}

#[test]
fn own_and_ignored_words_are_right_in_any_case_and_after_an_elision() -> Res {
    let dir = tempfile::tempdir()?;
    write(dir.path(), "fr", UTF8, &["avec", "et"])?;
    let (mut c, woken) = checker(dir.path());
    c.set_language(Some("fr"));
    wait(&mut c, &woken, |c| matches!(c.status(), Status::Ready(_)))?;
    let d = doc("Avec l’Inrae et feuillet");
    assert_eq!(wrong(&mut c, &woken, d.first())?, ["l’Inrae", "feuillet"]);
    let before = c.generation();
    c.set_own_words(&["Inrae".to_owned()]);
    assert_eq!(wrong(&mut c, &woken, d.first())?, ["feuillet"]);
    c.ignore("Feuillet");
    assert!(wrong(&mut c, &woken, d.first())?.is_empty());
    assert_ne!(c.generation(), before);
    // A word taken out of the dictionary is wrong again.
    c.set_own_words(&[]);
    assert_eq!(wrong(&mut c, &woken, d.first())?, ["l’Inrae"]);
    Ok(())
}

#[test]
fn suggestions_come_later_with_the_apostrophe_of_the_word() -> Res {
    let dir = tempfile::tempdir()?;
    write(dir.path(), "fr", UTF8, &["aujourd'hui"])?;
    let (mut c, woken) = checker(dir.path());
    c.set_language(Some("fr"));
    wait(&mut c, &woken, |c| matches!(c.status(), Status::Ready(_)))?;
    let word = "aujourd’hiu";
    assert_eq!(c.suggestions(word), Suggestions::Pending);
    wait(&mut c, &woken, |c| {
        c.suggestions(word) != Suggestions::Pending
    })?;
    assert_eq!(
        c.suggestions(word),
        Suggestions::Ready(vec!["aujourd’hui".into()])
    );
    Ok(())
}

#[test]
fn a_dictionary_that_cannot_be_read_is_said() -> Res {
    let dir = tempfile::tempdir()?;
    write(dir.path(), "fr", "SET KLINGON-1\n", &["le"])?;
    let (mut c, woken) = checker(dir.path());
    c.set_language(Some("fr"));
    wait(&mut c, &woken, |c| matches!(c.status(), Status::Failed(_)))
}
