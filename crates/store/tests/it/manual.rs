//! The manual that is part of the program, and its copy in the data folder.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use feuillet_store::{History, manual};

type Res = Result<(), Box<dyn std::error::Error>>;

#[test]
fn the_program_has_every_file_of_the_manual() -> Res {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/sample/Manual");
    let mut there = BTreeSet::new();
    for folder in ["", "attachments"] {
        for f in fs::read_dir(dir.join(folder))? {
            let f = f?;
            if f.file_type()?.is_file() {
                let name = Path::new(folder).join(f.file_name());
                there.insert(name.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let ours: BTreeSet<String> = manual::FILES.iter().map(|(n, _)| (*n).to_owned()).collect();
    assert_eq!(ours, there);
    // On its own: nothing outside its folder.
    for (name, bytes) in manual::FILES.iter().filter(|(n, _)| n.ends_with(".md")) {
        assert!(!std::str::from_utf8(bytes)?.contains("](../"), "{name}");
    }
    Ok(())
}

#[test]
fn a_changed_page_stays_until_another_manual_comes_and_is_then_kept_in_the_history() -> Res {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("manual");
    let history = History::new(tmp.path().join("history"));
    let start = manual::install(&dir, Some(&history))?;
    assert!(start.is_file());
    let page = dir.join("Practice page.md");
    let ours = fs::read_to_string(&page)?;
    fs::write(&page, "mine\n")?;
    fs::remove_file(&start)?;

    manual::install(&dir, Some(&history))?;
    assert_eq!(fs::read_to_string(&page)?, "mine\n");
    assert!(start.is_file(), "a page that is missing comes back");

    // As the copy of an older program.
    fs::write(dir.join(".version"), "older")?;
    manual::install(&dir, None)?;
    assert_eq!(fs::read_to_string(&page)?, "mine\n", "nowhere to keep it");
    fs::write(dir.join(".version"), "older")?;
    manual::install(&dir, Some(&history))?;
    assert_eq!(fs::read_to_string(&page)?, ours);
    let versions = history.versions(&page)?;
    assert_eq!(versions.len(), 1);
    assert_eq!(history.read(&page, &versions[0])?, "mine\n");
    Ok(())
}
