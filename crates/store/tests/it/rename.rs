//! Renaming a document: never over another file, with its versions, and the links to it.

use std::fs;
use std::io::ErrorKind;
use std::time::SystemTime;

use feuillet_store::index::Reader;
use feuillet_store::relink::{affected, relink};
use feuillet_store::{History, rename};

type Res = Result<(), Box<dyn std::error::Error>>;

#[test]
fn renaming_never_replaces_another_file() -> Res {
    let dir = tempfile::tempdir()?;
    let (a, b) = (dir.path().join("a.md"), dir.path().join("b.md"));
    fs::write(&a, "un\n")?;
    fs::write(&b, "deux\n")?;
    let taken = rename(&a, "b").err().map(|e| e.kind());
    assert_eq!(taken, Some(ErrorKind::AlreadyExists));
    for bad in ["", " ", "x/y", "../x", ".x", "x:y", "x."] {
        assert!(rename(&a, bad).is_err(), "{bad:?}");
    }
    assert_eq!(fs::read_to_string(&a)?, "un\n");
    assert_eq!(fs::read_to_string(&b)?, "deux\n");
    // A dot in a name isn't an extension.
    let new = rename(&a, "Été v1.2")?;
    assert_eq!(new, dir.path().join("Été v1.2.md"));
    assert!(!a.exists());
    assert_eq!(fs::read_to_string(&new)?, "un\n");
    Ok(())
}

#[test]
fn versions_follow_a_renamed_document() -> Res {
    let dir = tempfile::tempdir()?;
    let history = History::new(dir.path().join("history"));
    let old = dir.path().join("a.md");
    fs::write(&old, "x")?;
    // Left by an earlier document of the new name.
    let day = std::time::Duration::from_secs(3600);
    history.take(&dir.path().join("b.md"), "ancien", SystemTime::now() - day)?;
    history.take(&old, "un", SystemTime::now())?;
    let folder = history.folder(&old);
    let new = rename(&old, "b")?;
    history.moved(&folder, &new)?;
    let texts: Result<Vec<String>, _> = history
        .versions(&new)?
        .iter()
        .map(|v| history.read(&new, v))
        .collect();
    assert_eq!(texts?, ["un", "ancien"]);
    assert!(!folder.exists());
    Ok(())
}

#[test]
fn links_get_the_new_name_and_nothing_else_changes() -> Res {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::create_dir(root.join("Projets"))?;
    // Not in Feuillet's own form: it must stay as it is.
    let linking = "Titre\n=====\n\n* voir [[Vieux#Partie 1|ici]],  [[vieux]] et [[Autre]]\n\n\
                   | a | b |\n|--|:-:|\n| [[Projets/Vieux\\|v]] | ![[Vieux]] |\n";
    fs::write(root.join("a.md"), linking)?;
    fs::write(root.join("code.md"), "[[Vieux]]\n\n```\n[[Vieux]]\n```\n")?;
    fs::write(root.join("Autre.md"), "[[a]]\n")?;
    fs::write(root.join("Projets/Vieux.md"), "[[Vieux#Partie 1]]\n")?;
    // Another document that has the new name already, higher up.
    fs::write(root.join("Neuf.md"), "\n")?;
    let mut reader = Reader::new(root.to_path_buf());
    reader.refresh();
    let (old, new) = (root.join("Projets/Vieux.md"), root.join("Projets/Neuf.md"));
    let found = affected(&reader.index(), &old, &new);
    let paths: Vec<_> = found.iter().map(|(p, _)| p.clone()).collect();
    assert_eq!(paths, [new, root.join("a.md"), root.join("code.md")]);

    let names = &found[1].1;
    assert_eq!(
        relink(linking, names).as_deref(),
        Some(
            linking
                .replace("[[Vieux", "[[Projets/Neuf")
                .replace("[[vieux", "[[Projets/Neuf")
                .replace("[[Projets/Vieux", "[[Projets/Neuf")
                .as_str()
        )
    );
    // The same words in code are not a link: rather than change them, nothing is done.
    let code = fs::read_to_string(root.join("code.md"))?;
    assert_eq!(relink(&code, &found[2].1), None);
    Ok(())
}
