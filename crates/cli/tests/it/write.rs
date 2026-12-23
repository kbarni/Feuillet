use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Output, Stdio};

use feuillet_cli::library::{Library, PropertyValue, Range};
use feuillet_store::History;

use crate::{NOTE, Res, cli, setup};

type Any<T> = Result<T, Box<dyn std::error::Error>>;

/// Runs a command with `input` on its standard input.
fn run(dir: &Path, args: &[&str], input: &str) -> Any<Output> {
    let mut child = cli(dir)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    // A command refused for its arguments ends without reading its input.
    let _ = child
        .stdin
        .take()
        .ok_or("no stdin")?
        .write_all(input.as_bytes());
    Ok(child.wait_with_output()?)
}

fn history(dir: &Path) -> History {
    History::new(dir.join("history"))
}

fn library(dir: &Path) -> Any<Library> {
    Ok(Library::open(&dir.join("lib"))?.with_history(history(dir)))
}

fn hash(lib: &Library, name: &str) -> Any<String> {
    Ok(lib.read(name, Range::default(), false)?.hash)
}

/// The Markdown of each block.
fn blocks(lib: &Library, name: &str) -> Any<Vec<String>> {
    let blocks = lib.read(name, Range::default(), true)?.blocks;
    Ok(blocks
        .unwrap_or_default()
        .into_iter()
        .map(|b| b.markdown)
        .collect())
}

#[test]
fn edits_from_the_shell_chain_on_the_hash_they_print() -> Res {
    let dir = setup()?;
    let made = run(dir.path(), &["create", "Projets/sol"], "# Sol\n\nLimon.\n")?;
    assert!(made.status.success());
    let mut hash = String::from_utf8(made.stdout)?.trim().to_owned();
    for (args, input) in [
        (vec!["append", "Projets/sol"], "Fin."),
        (vec!["insert-blocks", "Projets/sol", "--at", "1"], "Argile."),
        (
            vec![
                "replace-blocks",
                "Projets/sol",
                "--start",
                "2",
                "--limit",
                "1",
            ],
            "",
        ),
        (
            vec!["set-prop", "Projets/sol", "title", "Le sol: essai"],
            "",
        ),
        (
            vec!["set-prop", "Projets/sol", "tags", "--list", "a", "b"],
            "",
        ),
    ] {
        let args = [&args[..], &["--hash", &hash]].concat();
        let out = run(dir.path(), &args, input)?;
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "{args:?}: {err}");
        hash = String::from_utf8(out.stdout)?.trim().to_owned();
    }
    assert_eq!(
        fs::read_to_string(dir.path().join("lib/Projets/sol.md"))?,
        "---\ntitle: \"Le sol: essai\"\ntags:\n  - a\n  - b\n---\n\n# Sol\n\nArgile.\n\nFin.\n"
    );
    Ok(())
}

#[test]
fn an_edit_for_an_older_version_is_refused() -> Res {
    let dir = setup()?;
    let lib = library(dir.path())?;
    let old = hash(&lib, "note")?;
    let theirs = format!("{NOTE}\nAjouté ailleurs.\n");
    fs::write(dir.path().join("lib/note.md"), &theirs)?;
    assert!(lib.append("note", &old, "x").is_err());
    assert!(lib.insert_blocks("note", &old, 0, "x").is_err());
    assert!(lib.replace_blocks("note", &old, 0, 1, "x").is_err());
    let value = PropertyValue::Text("x".into());
    assert!(lib.set_property("note", &old, "title", value).is_err());
    assert_eq!(fs::read_to_string(dir.path().join("lib/note.md"))?, theirs);
    Ok(())
}

#[test]
fn nothing_outside_the_library_can_be_written_or_replaced() -> Res {
    let dir = setup()?;
    let lib = library(dir.path())?;
    let absolute = dir.path().join("new.md").to_string_lossy().into_owned();
    for name in [
        "../new.md",
        "Projets/../../new.md",
        absolute.as_str(),
        "up/new.md",
        ".cache/new.md",
        ".new.md",
        "Absent/new.md",
        "..",
        "",
        // Taken, by a document and by a link.
        "note.md",
        "link.md",
    ] {
        assert!(lib.create(name, "x").is_err(), "{name:?}");
    }
    assert!(!dir.path().join("new.md").exists());
    assert!(lib.append("../secret.md", "", "x").is_err());
    assert!(lib.append("link.md", "", "x").is_err());
    assert_eq!(
        fs::read_to_string(dir.path().join("secret.md"))?,
        "secret\n"
    );
    assert_eq!(fs::read_to_string(dir.path().join("lib/note.md"))?, NOTE);
    Ok(())
}

#[test]
fn an_edit_never_changes_the_blocks_around_it() -> Res {
    const DOC: &str = "---\ntitle: Essai\n---\n\n# Titre\n\nTexte\u{a0}*ici*.\n\n\u{a0}\n\n- un\n  - deux\n\n1. trois\n\n> cité\n\n| a | b |\n| - | - |\n| 1 | 2 |\n\n```rust\nlet x = 1;\n```\n\n> [!tip]- Astuce\n> Dedans.\n>\n> - point\n\nFin [^1].\n\n[^1]: Note.\n";
    let dir = setup()?;
    let lib = library(dir.path())?;
    let file = dir.path().join("lib/doc.md");
    fs::write(&file, DOC)?;
    let before = blocks(&lib, "doc")?;
    let (mut saved, mut refused) = (0, 0);
    for piece in [
        "Un paragraphe.",
        "- élément",
        "    code",
        "> citation",
        "---\nkey: value\n---",
        "```\nnot closed",
        "~~~~\nnot closed",
        "<!-- not closed",
        "<script>",
        "<div>",
        "$$\nx",
        "| a |\n| - |",
        "===",
        "[^2]: Autre note.",
        "# Titre\n\nTexte.\n\n- a\n- b",
    ] {
        for at in 0..=before.len() {
            fs::write(&file, DOC)?;
            let hash = hash(&lib, "doc")?;
            if lib.insert_blocks("doc", &hash, at, piece).is_err() {
                refused += 1;
                assert_eq!(fs::read_to_string(&file)?, DOC, "{piece:?} at {at}");
                continue;
            }
            saved += 1;
            let text = fs::read_to_string(&file)?;
            assert!(text.starts_with("---\ntitle: Essai\n---\n"), "{text}");
            for line in piece.lines().filter(|l| l.contains("note")) {
                assert!(text.contains(line), "{piece:?} at {at}: {text}");
            }
            let after = blocks(&lib, "doc")?;
            assert!(after.len() > before.len(), "{piece:?} at {at}: {text}");
            assert_eq!(after[..at], before[..at], "{piece:?} at {at}");
            let tail = before.len() - at;
            assert_eq!(
                after[after.len() - tail..],
                before[at..],
                "{piece:?} at {at}"
            );
        }
    }
    // Both happen: ordinary text goes in, an open code block before other text doesn't.
    assert!(
        saved > refused && refused > 0,
        "{saved} saved, {refused} refused"
    );
    Ok(())
}

#[test]
fn blocks_past_the_end_and_unsupported_values_are_refused() -> Res {
    let dir = setup()?;
    let lib = library(dir.path())?;
    let fm = "---\nauthor:\n  name: X\n---\n\nTexte.\n";
    fs::write(dir.path().join("lib/fm.md"), fm)?;
    let h = hash(&lib, "fm")?;
    let text = |s: &str| PropertyValue::Text(s.into());
    assert!(lib.set_property("fm", &h, "author", text("Y")).is_err());
    assert!(lib.set_property("fm", &h, "title", text("a\nb")).is_err());
    assert!(lib.set_property("fm", &h, "a: b", text("c")).is_err());
    assert!(lib.insert_blocks("fm", &h, 2, "x").is_err());
    assert!(lib.replace_blocks("fm", &h, 0, usize::MAX, "x").is_err());
    assert!(lib.append("fm", &h, " \n").is_err());
    assert_eq!(fs::read_to_string(dir.path().join("lib/fm.md"))?, fm);
    Ok(())
}

#[test]
fn an_empty_document_can_be_filled_and_emptied() -> Res {
    let dir = setup()?;
    let lib = library(dir.path())?;
    let made = lib.create("vide", "")?;
    let done = lib.append("vide", &made.hash, "Un.")?;
    let file = dir.path().join("lib/vide.md");
    assert_eq!(fs::read_to_string(&file)?, "Un.\n");
    lib.replace_blocks("vide", &done.hash, 0, 1, "")?;
    assert_eq!(fs::read_to_string(&file)?.trim(), "");
    Ok(())
}

#[test]
fn footnotes_are_kept_with_or_without_a_reference() -> Res {
    let dir = setup()?;
    let lib = library(dir.path())?;
    let file = dir.path().join("lib/doc.md");
    fs::write(&file, "Un [^1].\n\n[^1]: Note.\n")?;
    let h = hash(&lib, "doc")?;
    let done = lib.append("doc", &h, "Encore [^1], et [^2].\n\n[^2]: Deux.")?;
    assert_eq!(
        fs::read_to_string(&file)?,
        "Un [^1].\n\n[^1]: Note.\n\nEncore [^1], et [^2].\n\n[^2]: Deux.\n"
    );
    lib.replace_blocks("doc", &done.hash, 2, 2, "")?;
    assert_eq!(fs::read_to_string(&file)?, "Un [^1].\n\n[^1]: Note.\n");

    // Nothing refers to these notes; their text stays all the same.
    let done = lib.replace_blocks("doc", &h, 0, 1, "Un.")?;
    lib.append("doc", &done.hash, "[^2]: Seule.")?;
    let text = fs::read_to_string(&file)?;
    assert!(
        text.contains("[^1]: Note.") && text.contains("[^2]: Seule."),
        "{text}"
    );
    lib.create("autre", "Texte.\n\n[^2]: Seule.\n")?;
    let text = fs::read_to_string(dir.path().join("lib/autre.md"))?;
    assert!(text.contains("[^2]: Seule."), "{text}");
    Ok(())
}

#[test]
fn edits_keep_the_content_of_a_callout_inside_it() -> Res {
    const DOC: &str = "Avant.\n\n> [!note] Titre\n> Un.\n>\n> Deux.\n\nAprès.\n";
    let dir = setup()?;
    let lib = library(dir.path())?;
    let file = dir.path().join("lib/doc.md");
    fs::write(&file, DOC)?;
    let h = hash(&lib, "doc")?;
    // Its head without its content: the content would move out.
    for text in ["", "Un paragraphe."] {
        assert!(lib.replace_blocks("doc", &h, 1, 1, text).is_err());
        assert_eq!(fs::read_to_string(&file)?, DOC);
    }
    for (at, count, text, expected) in [
        (
            3,
            0,
            "Entre.",
            "> [!note] Titre\n> Un.\n>\n> Entre.\n>\n> Deux.\n\nAprès.",
        ),
        (
            3,
            1,
            "- a\n- b",
            "> [!note] Titre\n> Un.\n>\n> - a\n> - b\n\nAprès.",
        ),
        (
            1,
            1,
            "> [!tip] Autre",
            "> [!tip] Autre\n> Un.\n>\n> Deux.\n\nAprès.",
        ),
        (
            4,
            0,
            "Dehors.",
            "> [!note] Titre\n> Un.\n>\n> Deux.\n\nDehors.\n\nAprès.",
        ),
        (1, 3, "", "Après."),
    ] {
        fs::write(&file, DOC)?;
        if count == 0 {
            lib.insert_blocks("doc", &h, at, text)?;
        } else {
            lib.replace_blocks("doc", &h, at, count, text)?;
        }
        assert_eq!(
            fs::read_to_string(&file)?,
            format!("Avant.\n\n{expected}\n")
        );
    }
    Ok(())
}

#[test]
fn the_text_before_each_edit_is_in_the_version_history() -> Res {
    let dir = setup()?;
    let lib = library(dir.path())?;
    let file = dir.path().join("lib/note.md");
    let done = lib.append("note", &hash(&lib, "note")?, "Deux.")?;
    let second = fs::read_to_string(&file)?;
    lib.replace_blocks("note", &done.hash, 0, 1, "")?;
    // A refused edit keeps nothing.
    assert!(lib.append("note", &done.hash, "x").is_err());

    let history = history(dir.path());
    let kept = history.versions(&file)?;
    let texts = kept
        .iter()
        .map(|v| history.read(&file, v))
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(texts, [second.as_str(), NOTE]);
    Ok(())
}

#[test]
fn an_edit_that_could_not_be_taken_back_is_refused() -> Res {
    let dir = setup()?;
    // A file where the history folder should be.
    fs::write(dir.path().join("history"), "")?;
    let file = dir.path().join("lib/note.md");
    for lib in [
        library(dir.path())?,
        Library::open(&dir.path().join("lib"))?,
    ] {
        assert!(lib.append("note", &hash(&lib, "note")?, "x").is_err());
        assert_eq!(fs::read_to_string(&file)?, NOTE);
    }
    Ok(())
}
