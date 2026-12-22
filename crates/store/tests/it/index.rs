//! The library index: which document a link names, backlinks, updates and search.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use feuillet_core::find::{FindOptions, Query};
use feuillet_store::index::{Doc, Index, Indexer, Reader};

type Res = Result<(), Box<dyn std::error::Error>>;

fn write(root: &Path, files: &[(&str, &str)]) -> Res {
    for (path, text) in files {
        let p = root.join(path);
        fs::create_dir_all(p.parent().ok_or("no parent")?)?;
        fs::write(p, text)?;
    }
    Ok(())
}

/// What `target` names, as a path from the library's top.
fn to(index: &Index, target: &str, from: &str) -> Option<String> {
    let from = index.root().join(from);
    let d = index.resolve(target, Some(&from))?;
    let rel = d.path.strip_prefix(index.root()).ok()?;
    Some(rel.to_string_lossy().into_owned())
}

#[test]
fn links_name_documents_by_file_name_folder_and_nearness() -> Res {
    let dir = tempfile::tempdir()?;
    write(
        dir.path(),
        &[
            ("Note.md", ""),
            ("a/Note.md", ""),
            ("a/b/Note.md", ""),
            ("a/b/Unique.md", ""),
            ("b/Autre.md", ""),
            ("c/d/Autre.md", ""),
            ("v1.2.md", ""),
        ],
    )?;
    let mut r = Reader::new(dir.path().to_path_buf());
    r.refresh();
    let index = r.index();
    for (target, from, found) in [
        ("unique", "Note.md", Some("a/b/Unique.md")),
        ("Unique.MD", "Note.md", Some("a/b/Unique.md")),
        ("Note", "a/x.md", Some("a/Note.md")),
        ("Note", "a/b/x.md", Some("a/b/Note.md")),
        ("Note", "c/x.md", Some("Note.md")),
        ("/Note", "a/x.md", Some("Note.md")),
        ("b/Note", "x.md", Some("a/b/Note.md")),
        ("Autre", "x.md", Some("b/Autre.md")),
        ("d/autre", "x.md", Some("c/d/Autre.md")),
        ("v1.2", "x.md", Some("v1.2.md")),
        ("../Note", "a/x.md", None),
        ("z/Note", "x.md", None),
        ("Absent", "x.md", None),
        ("", "x.md", None),
    ] {
        assert_eq!(
            to(&index, target, from).as_deref(),
            found,
            "{target} from {from}"
        );
    }
    // What the app writes for a document leads back to it, from anywhere.
    for d in index.docs() {
        for from in index.docs() {
            let name = index
                .link_name(&d.path, Some(&from.path))
                .ok_or("no name")?;
            let back = index.resolve(&name, Some(&from.path)).map(|d| &d.path);
            assert_eq!(back, Some(&d.path), "{name}");
        }
    }
    let unique = dir.path().join("a/b/Unique.md");
    assert_eq!(index.link_name(&unique, None).as_deref(), Some("Unique"));
    Ok(())
}

#[test]
fn a_new_document_from_a_link_stays_in_the_library() -> Res {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("lib");
    write(&root, &[("a/Note.md", "")])?;
    fs::create_dir(dir.path().join("dehors"))?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(dir.path().join("dehors"), root.join("sortie"))?;
    let index = Reader::new(root.clone()).names();
    let from = root.join("a/Note.md");
    let new = |t: &str| index.new_path(t, Some(&from));
    assert_eq!(new("Idée v1.2"), Some(root.join("a/Idée v1.2.md")));
    assert_eq!(new("b/Idée"), Some(root.join("b/Idée.md")));
    for bad in ["../x", "a/../../x", "a//x", ".x", "a:b", " ", "sortie/x"] {
        assert_eq!(new(bad), None, "{bad}");
    }
    Ok(())
}

#[test]
fn backlinks_follow_changes_on_disk() -> Res {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    write(
        root,
        &[
            ("But.md", "[[#moi]]\n"),
            (
                "un.md",
                "---\ntitle: Le un\n---\n\nAvant [[but#x|le but]] après\n",
            ),
            ("deux.md", "rien\n"),
        ],
    )?;
    let mut r = Reader::new(root.to_path_buf());
    assert!(r.refresh());
    assert!(!r.refresh(), "nothing changed since");
    let sources = |i: &Index| -> Vec<String> {
        let links = i.backlinks(&root.join("But.md"));
        links.iter().map(|(d, _)| d.name.clone()).collect()
    };
    let first = r.index();
    assert_eq!(sources(&first), ["un"]);
    assert_eq!(
        first
            .get(&root.join("un.md"))
            .and_then(|d| d.title.clone())
            .as_deref(),
        Some("Le un")
    );

    write(root, &[("deux.md", "- voir [[But]]\n")])?;
    fs::remove_file(root.join("un.md"))?;
    assert!(r.refresh());
    assert_eq!(sources(&r.index()), ["deux"]);
    assert_eq!(sources(&first), ["un"], "a snapshot doesn't change");

    // Right after a save, even one that keeps the size and the time.
    let time = fs::metadata(root.join("deux.md"))?.modified()?;
    write(root, &[("deux.md", "- voir [[Bus]]\n")])?;
    fs::File::options()
        .write(true)
        .open(root.join("deux.md"))?
        .set_modified(time)?;
    assert!(r.read(&root.join("deux.md")));
    assert!(sources(&r.index()).is_empty());
    Ok(())
}

#[test]
fn search_ignores_case_and_accents_and_sees_unsaved_text() -> Res {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    write(
        root,
        &[
            ("a.md", "Un élève.\n\nL'ÉLÈVE et l'elevé\n"),
            ("eleves.md", "Une élève\n"),
            ("ouvert.md", "élève\n"),
        ],
    )?;
    let mut r = Reader::new(root.to_path_buf());
    r.refresh();
    let index = r.index();
    let path = root.join("ouvert.md");
    let open = Arc::new(Doc::of(&path, &feuillet_md::read("rien, puis eleve\n")));
    let find = |q: &str, opts, limit| -> Vec<(String, usize, usize)> {
        let hits = index.search(
            &Query::new(q, opts),
            Some(&open),
            limit,
            &AtomicBool::new(false),
        );
        let hits = hits.unwrap_or_default();
        hits.iter()
            .map(|h| (h.doc.name.clone(), h.matches.len(), h.total))
            .collect()
    };
    let all = find("eleve", FindOptions::default(), 100);
    let rows = |v: &[(&str, usize, usize)]| -> Vec<(String, usize, usize)> {
        v.iter()
            .map(|(n, a, b)| ((*n).to_owned(), *a, *b))
            .collect()
    };
    assert_eq!(
        all,
        rows(&[("eleves", 1, 1), ("a", 3, 3), ("ouvert", 1, 1)])
    );
    let few = find("eleve", FindOptions::default(), 3);
    assert_eq!(
        few,
        rows(&[("eleves", 1, 1), ("a", 2, 3), ("ouvert", 0, 1)])
    );
    let exact = FindOptions {
        exact: true,
        ..Default::default()
    };
    assert_eq!(
        find("élève", exact, 100).len(),
        2,
        "not in the unsaved text"
    );
    let stopped = index.search(&Query::new("e", exact), None, 9, &AtomicBool::new(true));
    assert!(stopped.is_none());
    Ok(())
}

#[test]
fn the_thread_publishes_an_index_and_its_updates() -> Res {
    let dir = tempfile::tempdir()?;
    write(dir.path(), &[("a.md", "[[b]]\n")])?;
    let indexer = Indexer::start(dir.path().to_path_buf(), || {})?;
    let wait = |ok: &dyn Fn(&Index) -> bool| {
        let end = Instant::now() + Duration::from_secs(20);
        while Instant::now() < end {
            if indexer.latest().is_some_and(|i| ok(&i)) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        false
    };
    assert!(wait(&|i| i.complete && i.docs().len() == 1));
    write(dir.path(), &[("b.md", "")])?;
    indexer.refresh();
    assert!(wait(&|i| i.backlinks(&dir.path().join("b.md")).len() == 1));
    Ok(())
}
