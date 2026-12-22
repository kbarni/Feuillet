//! Version history on real files, in temporary folders only.

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use feuillet_store::{History, Version};

type Res = Result<(), Box<dyn std::error::Error>>;

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

/// `secs` after a fixed moment.
fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_700_000_000 + secs)
}

fn seconds_between(newer: &Version, older: &Version) -> u64 {
    let d = newer.time().duration_since(older.time());
    d.unwrap_or_default().as_secs()
}

fn files_in(dir: &Path) -> std::io::Result<usize> {
    Ok(fs::read_dir(dir)?.count())
}

#[test]
fn versions_come_back_newest_first_and_never_twice_in_a_row() -> Res {
    let dir = tempfile::tempdir()?;
    let doc = dir.path().join("note.md");
    fs::write(&doc, "un\n")?;
    let history = History::new(dir.path().join("data/history"));
    assert!(history.versions(&doc)?.is_empty());

    assert!(history.take(&doc, "un\n", at(0))?.is_some());
    assert!(history.take(&doc, "un\n", at(10))?.is_none(), "identical");
    // Two at the same instant are both kept.
    assert!(history.take(&doc, "deux\n", at(20))?.is_some());
    assert!(history.take(&doc, "trois\n", at(20))?.is_some());
    let versions = history.versions(&doc)?;
    let texts: Vec<String> = versions
        .iter()
        .map(|v| history.read(&doc, v))
        .collect::<Result<_, _>>()?;
    assert_eq!(texts, ["trois\n", "deux\n", "un\n"]);

    // The folder says whose history it is, and nothing was written next to the document.
    let named = fs::read_to_string(history.folder(&doc).join("path.txt"))?;
    assert!(named.trim_end().ends_with("note.md"));
    assert_eq!(files_in(dir.path())?, 2, "the document and the data folder");
    Ok(())
}

#[cfg(unix)]
#[test]
fn only_the_user_can_read_the_history() -> Res {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("history");
    // A folder that already exists, open to others.
    fs::create_dir(&root)?;
    fs::set_permissions(&root, fs::Permissions::from_mode(0o755))?;
    let doc = dir.path().join("note.md");
    let history = History::new(root.clone());
    history.take(&doc, "secret\n", at(0))?;
    let mode = |p: &Path| fs::metadata(p).map(|m| m.permissions().mode() & 0o777);
    let folder = history.folder(&doc);
    assert_eq!(mode(&root)?, 0o700);
    assert_eq!(mode(&folder)?, 0o700);
    for e in fs::read_dir(&folder)? {
        assert_eq!(mode(&e?.path())?, 0o600);
    }
    Ok(())
}

#[test]
fn old_versions_are_thinned_out() -> Res {
    let dir = tempfile::tempdir()?;
    let doc = dir.path().join("note.md");
    let history = History::new(dir.path().join("history"));
    // Edited for an hour every day for 200 days, a version every ten minutes.
    let mut taken = 0;
    let mut now = at(0);
    for day in 0..200 {
        for i in 0..6 {
            now = at(day * DAY + i * 10 * MINUTE);
            history.take(&doc, &format!("jour {day}, version {i}\n"), now)?;
            taken += 1;
        }
    }
    let versions = history.versions(&doc)?;
    let age = |v: &Version| now.duration_since(v.time()).unwrap_or_default().as_secs();
    let today = versions.iter().filter(|v| age(v) < DAY).count();
    assert!(today >= 6, "the last day is whole");
    for pair in versions.windows(2) {
        let gap = seconds_between(&pair[0], &pair[1]);
        let younger = age(&pair[0]);
        if younger > 100 * DAY {
            assert!(gap > DAY, "about one a week after three months: {gap} s");
        } else if younger > 8 * DAY {
            assert!(gap > HOUR, "about one a day after a week: {gap} s");
        }
    }
    assert!(versions.len() < taken / 5);
    let oldest = versions.last().map(age).unwrap_or_default();
    assert!(oldest > 180 * DAY, "the past is still there: {oldest} s");
    Ok(())
}

#[test]
fn the_oldest_versions_go_when_the_history_is_too_large() -> Res {
    let dir = tempfile::tempdir()?;
    let doc = dir.path().join("note.md");
    let history = History::new(dir.path().join("history"));
    for i in 0..5 {
        history.take(&doc, &format!("version {i}\n"), at(i))?;
    }
    let versions = history.versions(&doc)?;
    let removed = feuillet_store::history::unneeded(&versions, at(5), 25);
    assert_eq!(removed, versions[2..], "the two newest fit");
    let removed = feuillet_store::history::unneeded(&versions, at(5), 0);
    assert_eq!(removed, versions[1..], "the newest always stays");
    Ok(())
}

#[test]
fn foreign_and_damaged_files_do_no_harm() -> Res {
    let dir = tempfile::tempdir()?;
    let doc = dir.path().join("note.md");
    let history = History::new(dir.path().join("history"));
    history.take(&doc, "un\n", at(0))?;
    let folder = history.folder(&doc);
    for name in ["notes.md", "12.txt", "-5.md", "99999999999999999999999.md"] {
        fs::write(folder.join(name), "autre chose")?;
    }
    fs::create_dir(folder.join("34.md"))?;
    let versions = history.versions(&doc)?;
    assert_eq!(versions.len(), 1);

    // A damaged version is an error to show, and the next one is kept all the same.
    let first = versions[0];
    let millis = first.time().duration_since(UNIX_EPOCH)?.as_millis();
    fs::write(folder.join(format!("{millis}.md")), [0xff, 0xfe, 0x00])?;
    assert!(history.read(&doc, &first).is_err());
    history.take(&doc, "un\n", at(60))?;
    assert_eq!(history.versions(&doc)?.len(), 2);
    assert!(folder.join("notes.md").exists(), "not ours to remove");
    Ok(())
}

#[test]
fn deleting_one_history_leaves_the_others_and_the_document() -> Res {
    let dir = tempfile::tempdir()?;
    let (a, b) = (dir.path().join("a.md"), dir.path().join("b.md"));
    fs::write(&a, "a\n")?;
    let history = History::new(dir.path().join("history"));
    history.take(&a, "a\n", at(0))?;
    history.take(&b, "b\n", at(0))?;
    history.delete(&a)?;
    assert!(history.versions(&a)?.is_empty());
    assert_eq!(history.versions(&b)?.len(), 1);
    assert_eq!(fs::read_to_string(&a)?, "a\n");
    history.delete(&a)?; // nothing left to delete is fine
    Ok(())
}
