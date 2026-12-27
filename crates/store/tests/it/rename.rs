//! Renaming a document: never over another file, with its versions, and the links to it.

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::SystemTime;

use feuillet_store::index::{Index, Reader};
use feuillet_store::library::{destinations, folders};
use feuillet_store::relink::{Names, affected, apply, relink, users};
use feuillet_store::{History, To, relocate, rename};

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

/// A library with its index.
fn library(
    files: &[(&str, &str)],
) -> Result<(tempfile::TempDir, Index), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    for (name, text) in files {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().ok_or("a folder")?)?;
        fs::write(path, text)?;
    }
    let mut reader = Reader::new(dir.path().to_path_buf());
    reader.refresh();
    let index = reader.index();
    Ok((dir, index))
}

fn apply_all(changes: &[(PathBuf, Names)]) -> Vec<bool> {
    changes.iter().map(|(p, n)| apply(p, n, None)).collect()
}

#[test]
fn a_moved_document_keeps_its_pictures_links_and_bibliography() -> Res {
    // Not in Feuillet's own form: only the addresses may change.
    let text = "---\ntitle: T   # à moi\nbibliography: refs.bib\ncsl: apa\n---\n\nTitre\n=====\n\n\
![Une vigne](attachments/ma%20vigne.png){width=50%}\n\n\
* voir [b](b.md#ici), [le web](https://example.org/b.md), ![x](<attachments/x (1).png> \"t\")\n\
* [[b]] et ![[seul.png]], [perdu](perdu.png), [ici](#titre)\n\n[r]: b.md\n";
    let (dir, index) = library(&[
        ("A/a.md", text),
        ("A/b.md", "[retour](a.md) et [[a]]\n"),
        ("A/refs.bib", ""),
        ("A/attachments/ma vigne.png", ""),
        ("A/attachments/x (1).png", ""),
        ("A/attachments/seul.png", ""),
        (
            "c.md",
            "[a](A/a.md) et [[A/a]]\n\n![](A/attachments/seul.png)\n",
        ),
    ])?;
    let root = dir.path();
    let moved = relocate(
        &root.join("A/a.md"),
        To::Folder(&root.join("B/C")),
        Some(&index),
        None,
    )?;
    assert_eq!(moved.path, root.join("B/C/a.md"));
    assert_eq!(apply_all(&moved.own), [true]);
    let wanted = text
        .replace("bibliography: refs.bib", "bibliography: ../../A/refs.bib")
        .replace("(attachments/ma%20vigne", "(../../A/attachments/ma%20vigne")
        .replace(
            "<attachments/x (1).png>",
            "<../../A/attachments/x%20%281%29.png>",
        )
        .replace("](b.md", "](../../A/b.md")
        .replace("]: b.md", "]: ../../A/b.md")
        .replace("[[seul", "[[../../A/attachments/seul");
    assert_eq!(fs::read_to_string(&moved.path)?, wanted);

    // The others change when asked, where something led to it.
    assert_eq!(apply_all(&moved.others), [true, true]);
    let b = fs::read_to_string(root.join("A/b.md"))?;
    assert_eq!(b, "[retour](../B/C/a.md) et [[a]]\n");
    let c = fs::read_to_string(root.join("c.md"))?;
    assert_eq!(c, "[a](B/C/a.md) et [[a]]\n\n![](A/attachments/seul.png)\n");
    Ok(())
}

#[test]
fn a_folder_moves_whole_with_its_versions_and_only_ways_in_and_out_change() -> Res {
    let (dir, index) = library(&[
        ("A/a.md", "![](attachments/p.png) [[b]] [c](../c.md)\n"),
        ("A/S/b.md", "[a](../a.md)\n"),
        ("A/attachments/p.png", "png"),
        ("c.md", "![](A/attachments/p.png)\n"),
        ("d.md", "rien\n"),
    ])?;
    let root = dir.path();
    let history = History::new(root.join(".history"));
    let b = root.join("A/S/b.md");
    history.take(&b, "avant", SystemTime::now())?;
    assert_eq!(users(&index, &root.join("A")), 1);

    let to = To::Folder(&root.join("X"));
    let moved = relocate(&root.join("A"), to, Some(&index), Some(&history))?;
    assert!(moved.history_error.is_none());
    assert_eq!(apply_all(&moved.own), [true]);
    assert_eq!(apply_all(&moved.others), [true]);
    let read = |p: &str| fs::read_to_string(root.join(p));
    assert_eq!(
        read("X/A/a.md")?,
        "![](attachments/p.png) [[b]] [c](../../c.md)\n"
    );
    assert_eq!(read("X/A/S/b.md")?, "[a](../a.md)\n");
    assert_eq!(read("X/A/attachments/p.png")?, "png");
    assert_eq!(read("c.md")?, "![](X/A/attachments/p.png)\n");
    assert_eq!(history.versions(&root.join("X/A/S/b.md"))?.len(), 1);
    assert!(!root.join("A").exists());
    Ok(())
}

#[test]
fn moving_replaces_nothing_and_a_folder_stays_out_of_itself() -> Res {
    let (dir, _) = library(&[
        ("a.md", "un"),
        ("B/a.md", "deux"),
        ("B/C/x.md", ""),
        ("D/x.md", ""),
    ])?;
    let root = dir.path();
    // A folder of that name, even an empty one, is not taken over.
    fs::create_dir(root.join("B/D"))?;
    let kind = |from: &str, to: &str| {
        let to = root.join(to);
        relocate(&root.join(from), To::Folder(&to), None, None)
            .err()
            .map(|e| e.kind())
    };
    assert_eq!(kind("a.md", "B"), Some(ErrorKind::AlreadyExists));
    assert_eq!(kind("D", "B"), Some(ErrorKind::AlreadyExists));
    assert_eq!(kind("B", "B/C"), Some(ErrorKind::InvalidInput));
    let renamed = relocate(&root.join("D"), To::Name("B"), None, None);
    assert!(renamed.is_err());
    assert_eq!(fs::read_to_string(root.join("a.md"))?, "un");
    assert_eq!(fs::read_to_string(root.join("B/a.md"))?, "deux");
    assert!(root.join("D/x.md").exists());
    // A dot in a folder's name isn't an extension.
    let new = relocate(&root.join("D"), To::Name("v1.2"), None, None)?;
    assert!(new.path.ends_with("v1.2") && new.path.is_dir());
    Ok(())
}

#[test]
fn a_document_goes_to_a_folder_there_is_or_a_new_one_in_the_library() -> Res {
    let (dir, _) = library(&[
        ("Projets/a.md", ""),
        ("Été/b.md", ""),
        ("Projets/S/c.md", ""),
    ])?;
    let root = dir.path();
    let all = folders(root);
    let to = |moving: &str, typed: &str| -> Vec<(String, bool)> {
        let found = destinations(root, &all, &root.join(moving), typed);
        found.into_iter().map(|d| (d.label, d.new)).collect()
    };
    let old = |s: &str| (s.to_owned(), false);
    let new = |s: &str| (s.to_owned(), true);
    // Not where it is already, nor inside itself.
    assert_eq!(to("Projets/a.md", "ete"), [old("Été"), new("ete")]);
    assert_eq!(to("Projets", ""), [old("Été")]);
    assert_eq!(to("Été/b.md", "projets/s"), [old("Projets/S")]);
    assert_eq!(to("Été/b.md", "Projets/Vigne"), [new("Projets/Vigne")]);
    for bad in ["../x", "/x", "x//y", "Projets/."] {
        assert_eq!(to("Été/b.md", bad), [], "{bad}");
    }
    Ok(())
}

#[test]
fn names_windows_keeps_for_itself_are_refused() {
    for bad in ["con", "NUL", "com1", "Lpt9.v2", "aux.notes"] {
        assert!(!feuillet_store::is_valid_name(bad), "{bad}");
    }
    for good in ["conte", "com", "com10", "Auxerre", "été"] {
        assert!(feuillet_store::is_valid_name(good), "{good}");
    }
}

#[cfg(unix)]
#[test]
fn a_moved_link_still_leads_to_its_document() -> Res {
    let dir = tempfile::tempdir()?;
    std::fs::write(dir.path().join("a.md"), "a")?;
    let link = dir.path().join("lien.md");
    std::os::unix::fs::symlink("a.md", &link)?;
    let new = feuillet_store::library::move_into(&link, &dir.path().join("sous"))?;
    assert_eq!(std::fs::read_to_string(&new)?, "a");
    assert!(std::fs::symlink_metadata(&link).is_err());
    Ok(())
}
