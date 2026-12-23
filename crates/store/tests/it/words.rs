//! The user's own words.

use feuillet_store::words;

type Res = Result<(), Box<dyn std::error::Error>>;

#[test]
fn words_are_kept_with_those_added_by_another_window() -> Res {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("config").join("dictionary.txt");
    assert!(words::load(&path)?.is_empty());
    words::add(&path, "vigne")?;
    // Edited by hand, or by another window, since.
    std::fs::write(&path, "vigne\r\n\r\n  cépage \n")?;
    assert_eq!(words::add(&path, "Inrae")?, ["Inrae", "cépage", "vigne"]);
    assert_eq!(words::add(&path, "vigne")?.len(), 3, "once each");
    assert_eq!(words::remove(&path, "vigne")?, ["Inrae", "cépage"]);
    assert_eq!(words::load(&path)?, ["Inrae", "cépage"]);
    Ok(())
}

#[test]
fn a_file_that_cannot_be_read_is_not_overwritten() -> Res {
    let dir = tempfile::tempdir()?;
    // A folder in its place: reading fails, but not because it isn't there.
    let path = dir.path().join("dictionary.txt");
    std::fs::create_dir(&path)?;
    assert!(words::add(&path, "mot").is_err());
    assert!(path.is_dir());
    Ok(())
}
