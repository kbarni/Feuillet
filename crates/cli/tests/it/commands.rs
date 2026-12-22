use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::{NOTE, Res, cli, setup};

fn ok(dir: &Path, args: &[&str]) -> Result<String, Box<dyn std::error::Error>> {
    let out = cli(dir).args(args).output()?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into());
    }
    Ok(String::from_utf8(out.stdout)?)
}

#[test]
fn list_shows_only_documents_that_are_really_in_the_library() -> Res {
    let dir = setup()?;
    assert_eq!(ok(dir.path(), &["list"])?, "Projets/vigne.md\nnote.md\n");
    Ok(())
}

#[test]
fn read_gives_the_file_as_it_is() -> Res {
    let dir = setup()?;
    assert_eq!(ok(dir.path(), &["read", "note.md"])?, NOTE);
    assert_eq!(ok(dir.path(), &["read", "Projets/vigne"])?, "La vigne.\n");
    Ok(())
}

#[test]
fn nothing_outside_the_library_can_be_read() -> Res {
    let dir = setup()?;
    let outside = dir.path().join("secret.md");
    let absolute = outside.to_string_lossy().into_owned();
    for name in [
        "../secret.md",
        "Projets/../../secret.md",
        absolute.as_str(),
        "link.md",
        "up/secret.md",
        ".cache/hidden.md",
        "data.txt",
    ] {
        for cmd in ["read", "outline", "props"] {
            let out = cli(dir.path()).args([cmd, name]).output()?;
            assert!(!out.status.success(), "{cmd} {name}");
            assert!(out.stdout.is_empty(), "{cmd} {name}");
        }
    }
    assert_eq!(ok(dir.path(), &["search", "secret"])?, "");
    Ok(())
}

#[test]
fn outline_and_search_give_block_numbers_that_read_accepts() -> Res {
    let dir = setup()?;
    let outline: Value = serde_json::from_str(&ok(dir.path(), &["--json", "outline", "note"])?)?;
    let second = &outline["headings"][1];
    assert_eq!(second["text"], "Deux");
    let from = second["block"].to_string();
    let text = ok(
        dir.path(),
        &["read", "note", "--start", &from, "--limit", "1"],
    )?;
    assert_eq!(text, "## Deux\n");

    let found: Value = serde_json::from_str(&ok(dir.path(), &["search", "eleve", "--json"])?)?;
    assert_eq!(found["hits"][0]["path"], "note.md");
    let from = found["hits"][0]["block"].to_string();
    let args = ["read", "note", "--blocks", "--start", &from, "--limit", "1"];
    let read: Value = serde_json::from_str(&ok(dir.path(), &args)?)?;
    assert_eq!(read["blocks"][0]["markdown"], "Un *élève*.\n");
    assert_eq!(read["blocks"][0]["index"], found["hits"][0]["block"]);
    // Past the end: nothing, not an error.
    assert_eq!(ok(dir.path(), &["read", "note", "--start", "999"])?, "");
    Ok(())
}

#[test]
fn the_hash_changes_with_the_file() -> Res {
    let dir = setup()?;
    let hash = || -> Result<Value, Box<dyn std::error::Error>> {
        let v: Value = serde_json::from_str(&ok(dir.path(), &["read", "note", "--json"])?)?;
        Ok(v["hash"].clone())
    };
    let before = hash()?;
    assert_eq!(hash()?, before);
    fs::write(dir.path().join("lib/note.md"), format!("{NOTE}\nPlus.\n"))?;
    assert_ne!(hash()?, before);
    Ok(())
}

#[test]
fn search_says_when_it_left_something_out() -> Res {
    let dir = setup()?;
    fs::write(dir.path().join("lib/latin1.md"), b"vigne \xe9\n")?;
    let text = ok(dir.path(), &["search", "vigne", "--limit", "0", "--json"])?;
    let found: Value = serde_json::from_str(&text)?;
    assert_eq!(found["truncated"], true);
    let found: Value = serde_json::from_str(&ok(dir.path(), &["search", "zzz", "--json"])?)?;
    assert_eq!(found["unreadable"], serde_json::json!(["latin1.md"]));
    assert_eq!(found["truncated"], false);
    Ok(())
}
