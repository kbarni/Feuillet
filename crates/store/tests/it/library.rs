use std::fs;

use feuillet_store::{free_name, scan};

#[test]
fn the_library_lists_documents_folders_first_without_hidden_or_empty_folders()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    for (path, text) in [
        ("Zèbre.md", ""),
        ("alpha.md", ""),
        ("image.png", ""),
        ("Projets/vigne.md", ""),
        ("Projets/Archives/2025.markdown", ""),
        ("Vide/notes.txt", ""),
        (".cache/caché.md", ""),
    ] {
        let p = root.join(path);
        fs::create_dir_all(p.parent().ok_or("no parent")?)?;
        fs::write(p, text)?;
    }
    let entries = scan(root);
    let names: Vec<(usize, &str, bool)> = entries
        .iter()
        .map(|e| (e.depth, e.name.as_str(), e.is_dir))
        .collect();
    assert_eq!(
        names,
        [
            (0, "Projets", true),
            (1, "Archives", true),
            (2, "2025", false),
            (1, "vigne", false),
            (0, "alpha", false),
            (0, "Zèbre", false),
        ]
    );
    Ok(())
}

#[test]
fn new_documents_get_a_free_name() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let first = free_name(dir.path(), "Sans titre");
    assert_eq!(first, dir.path().join("Sans titre.md"));
    fs::write(&first, "")?;
    assert_eq!(
        free_name(dir.path(), "Sans titre"),
        dir.path().join("Sans titre 2.md")
    );
    Ok(())
}
