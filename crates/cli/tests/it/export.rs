use std::fs;
use std::path::Path;

use feuillet_cli::library::Library;

use crate::{Res, cli, setup};

/// The smallest PNG: one pixel.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0,
    1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1f, 0x15, 0xc4, 0x89, 0, 0, 0, 0x0d, 0x49, 0x44, 0x41, 0x54,
    0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0, 0x1f, 0, 5, 0, 1, 0xff, 0x56, 0xc7, 0x2f, 0x0d, 0, 0,
    0, 0, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

fn export_html(
    lib: &Library,
    dir: &Path,
    text: &str,
) -> Result<(String, Vec<String>), Box<dyn std::error::Error>> {
    fs::write(dir.join("lib/Projets/doc.md"), text)?;
    let out = dir.join("lib/doc.html");
    let _ = fs::remove_file(&out);
    let done = lib.export("Projets/doc", "doc.html")?;
    Ok((fs::read_to_string(out)?, done.problems))
}

#[test]
fn an_export_never_replaces_a_file_unless_the_user_says_so() -> Res {
    let dir = setup()?;
    let out = dir.path().join("note.docx");
    let to = out.to_string_lossy().into_owned();
    let run = |args: &[&str]| cli(dir.path()).args(args).output();
    assert!(run(&["export", "note", &to])?.status.success());
    assert!(fs::read(&out)?.starts_with(b"PK"));

    fs::write(&out, "mine")?;
    assert!(!run(&["export", "note", &to])?.status.success());
    assert_eq!(fs::read(&out)?, b"mine");
    assert!(
        run(&["export", "note", &to, "--overwrite"])?
            .status
            .success()
    );
    assert!(fs::read(&out)?.starts_with(b"PK"));

    // The document itself has no export format, so it can't be the target.
    assert!(
        !run(&["export", "note", "note.md", "--overwrite"])?
            .status
            .success()
    );
    Ok(())
}

#[test]
fn an_agent_exports_only_to_new_visible_files_of_the_library() -> Res {
    let dir = setup()?;
    let lib = Library::open(&dir.path().join("lib"))?;
    let outside = dir.path().join("a.html").to_string_lossy().into_owned();
    for to in [
        "../a.html",
        outside.as_str(),
        "up/a.html",
        ".cache/a.html",
        ".a.html",
        "Absent/a.html",
        "a.md",
        "a",
    ] {
        assert!(lib.export("note", to).is_err(), "{to}");
    }
    assert!(!dir.path().join("a.html").exists());
    assert!(lib.export("../secret", "a.html").is_err());
    assert_eq!(lib.export("note", "Projets/a.html")?.path, "Projets/a.html");
    assert!(lib.export("note", "Projets/a.html").is_err());
    Ok(())
}

#[test]
fn an_export_takes_pictures_of_the_library_and_nothing_else() -> Res {
    let dir = setup()?;
    let lib = Library::open(&dir.path().join("lib"))?;
    fs::write(dir.path().join("lib/ici.png"), PNG)?;
    fs::write(dir.path().join("lib/.cache/hidden.png"), PNG)?;
    fs::write(dir.path().join("secret.png"), PNG)?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        dir.path().join("secret.png"),
        dir.path().join("lib/link.png"),
    )?;

    let (html, problems) = export_html(&lib, dir.path(), "![Une image](../ici.png)\n")?;
    assert!(
        html.contains("data:image/png") && problems.is_empty(),
        "{problems:?}"
    );
    let absolute = dir.path().join("secret.png").to_string_lossy().into_owned();
    for path in [
        "../link.png",
        "../../secret.png",
        "../up/secret.png",
        "../.cache/hidden.png",
        &absolute,
        "https://example.org/a.png",
    ] {
        let (html, problems) = export_html(&lib, dir.path(), &format!("![Une image]({path})\n"))?;
        assert!(!html.contains("data:image/png"), "{path}");
        assert_eq!(problems.len(), 1, "{path}: {problems:?}");
    }
    Ok(())
}

#[test]
fn a_document_in_several_files_takes_only_those_of_the_library() -> Res {
    let dir = setup()?;
    let lib = Library::open(&dir.path().join("lib"))?;
    fs::write(dir.path().join("secret.md"), "Outside.\n")?;
    fs::write(dir.path().join("lib/Chapter.md"), "# Inside\n")?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        dir.path().join("secret.md"),
        dir.path().join("lib/Linked.md"),
    )?;
    let text = "![[Chapter]]\n\n![[Linked]]\n\n![[../../secret]]\n";
    let (html, problems) = export_html(&lib, dir.path(), text)?;
    assert!(
        html.contains("Inside") && !html.contains("Outside"),
        "{html}"
    );
    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("Linked, ../../secret"), "{problems:?}");
    Ok(())
}
