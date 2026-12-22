//! Pictures copied next to a document: names, reuse, and what must never happen (replacing a file, leaving
//! the folder).

use std::fs;
use std::path::Path;

use feuillet_store::attachments::{attach_bytes, attach_file, locate, outside};

type Res = Result<(), Box<dyn std::error::Error>>;

fn names(dir: &Path) -> Result<Vec<String>, std::io::Error> {
    let mut out: Vec<String> = fs::read_dir(dir.join("attachments"))?
        .map(|e| Ok(e?.file_name().to_string_lossy().into_owned()))
        .collect::<Result<_, std::io::Error>>()?;
    out.sort();
    Ok(out)
}

#[test]
fn a_taken_name_gets_a_number_and_the_same_content_is_kept_once() -> Res {
    let dir = tempfile::tempdir()?;
    let dir = dir.path();
    assert_eq!(
        attach_bytes(dir, "plan été.png", b"a")?,
        "attachments/plan été.png"
    );
    assert_eq!(
        attach_bytes(dir, "plan été.png", b"b")?,
        "attachments/plan été 2.png"
    );
    assert_eq!(
        attach_bytes(dir, "autre.png", b"a")?,
        "attachments/plan été.png"
    );
    assert_eq!(fs::read(dir.join("attachments/plan été.png"))?, b"a");
    // Nothing else is left behind.
    assert_eq!(names(dir)?, ["plan été 2.png", "plan été.png"]);
    Ok(())
}

#[test]
fn names_cannot_lead_out_of_the_folder() -> Res {
    let root = tempfile::tempdir()?;
    let dir = root.path().join("notes");
    fs::create_dir(&dir)?;
    for (name, expected) in [
        ("../../secret.png", "attachments/secret.png"),
        ("..\\win.png", "attachments/win.png"),
        ("a:b?.png", "attachments/a-b-.png"),
        ("", "attachments/image"),
    ] {
        assert_eq!(attach_bytes(&dir, name, name.as_bytes())?, expected);
    }
    assert_eq!(fs::read_dir(root.path())?.count(), 1);
    Ok(())
}

#[cfg(unix)]
#[test]
fn an_attachments_folder_that_is_a_link_elsewhere_is_refused() -> Res {
    let root = tempfile::tempdir()?;
    let (dir, other) = (root.path().join("notes"), root.path().join("autre"));
    fs::create_dir(&dir)?;
    fs::create_dir(&other)?;
    std::os::unix::fs::symlink(&other, dir.join("attachments"))?;
    assert!(attach_bytes(&dir, "a.png", b"a").is_err());
    assert_eq!(fs::read_dir(&other)?.count(), 0);
    Ok(())
}

#[test]
fn a_file_is_copied_unless_it_is_already_in_the_documents_folder() -> Res {
    let root = tempfile::tempdir()?;
    let dir = root.path().join("notes");
    fs::create_dir_all(dir.join("img"))?;
    fs::write(dir.join("img/a.png"), b"a")?;
    fs::write(root.path().join("b.PNG"), b"b")?;
    fs::write(root.path().join("c.txt"), b"c")?;
    fs::write(dir.join("img/50%.png"), b"50")?;
    let odd = attach_file(&dir, &dir.join("img/50%.png"))?;
    assert_eq!(locate(&dir, None, &odd), Some(dir.join("img/50%.png")));
    assert_eq!(attach_file(&dir, &dir.join("img/a.png"))?, "img/a.png");
    assert!(
        !dir.join("attachments").exists(),
        "nothing to copy, no folder"
    );
    assert_eq!(
        attach_file(&dir, &root.path().join("b.PNG"))?,
        "attachments/b.PNG"
    );
    assert_eq!(
        fs::read(root.path().join("b.PNG"))?,
        b"b",
        "the original stays"
    );
    assert!(attach_file(&dir, &root.path().join("c.txt")).is_err());
    assert!(attach_file(&dir, &root.path().join("absent.png")).is_err());
    Ok(())
}

#[test]
fn only_paths_inside_the_document_folder_or_the_library_are_found() {
    let lib = Path::new("/lib");
    let dir = Path::new("/lib/projet");
    let found = |dest: &str| locate(dir, Some(lib), dest);
    assert_eq!(
        found("attachments/a.png"),
        Some(dir.join("attachments/a.png"))
    );
    assert_eq!(found("../a.png"), Some(lib.join("a.png")));
    assert_eq!(found("/lib/b/c.png"), Some(lib.join("b/c.png")));
    for out in [
        "../../etc/a.png",
        "/etc/a.png",
        "a/../../../b.png",
        "",
        "/library/a.png",
    ] {
        assert_eq!(found(out), None, "{out}");
    }
    assert_eq!(
        found("%2e%2e/%2e%2e/etc/a.png"),
        None,
        "escapes don't hide `..`"
    );
    assert_eq!(found("mon%20plan.png"), Some(dir.join("mon plan.png")));
    assert_eq!(locate(dir, None, "../a.png"), None);
    assert_eq!(outside(dir, "../../etc/a.png"), Some("/etc/a.png".into()));
}
