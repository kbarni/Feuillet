use feuillet_core::typography::QuoteStyle;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use feuillet_store::{DiskState, OpenFile, Prefs, Saved, Theme, write_atomic};

/// Moves a file's modification time, as a slow external edit would; some file systems keep only seconds.
fn age(path: &std::path::Path, secs: u64) -> std::io::Result<()> {
    let f = fs::File::options().write(true).open(path)?;
    f.set_modified(SystemTime::now() - Duration::from_secs(secs))
}

#[test]
fn atomic_writes_replace_the_file_and_leave_nothing_behind()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let doc = dir.path().join("note.md");
    fs::write(&doc, "ancien")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&doc, fs::Permissions::from_mode(0o640))?;
    }
    write_atomic(&doc, "nouveau".as_bytes())?;
    assert_eq!(fs::read_to_string(&doc)?, "nouveau");
    let names: Vec<_> = fs::read_dir(dir.path())?
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(names.len(), 1, "no temporary file is left: {names:?}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&doc)?.permissions().mode() & 0o777;
        assert_eq!(mode, 0o640, "the document keeps its permissions");
        // A link to a document stays a link; the document it points to is written.
        let link = dir.path().join("lien.md");
        std::os::unix::fs::symlink(&doc, &link)?;
        write_atomic(&link, "par le lien".as_bytes())?;
        assert!(fs::symlink_metadata(&link)?.file_type().is_symlink());
        assert_eq!(fs::read_to_string(&doc)?, "par le lien");
    }
    Ok(())
}

#[test]
fn names_as_long_as_the_system_takes_can_be_saved() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    for name in ["x".repeat(250), "é".repeat(125)] {
        let doc = dir.path().join(format!("{name}.md"));
        std::fs::write(&doc, "avant")?;
        write_atomic(&doc, b"apres")?;
        assert_eq!(std::fs::read_to_string(&doc)?, "apres");
    }
    let picture = format!("{}.png", "日".repeat(120));
    let path = feuillet_store::attachments::attach_bytes(dir.path(), &picture, b"x")?;
    assert!(dir.path().join(path).is_file());
    Ok(())
}

#[test]
fn only_changes_by_other_programs_are_reported() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("note.md");
    fs::write(&path, "un\n")?;
    let (mut file, text) = OpenFile::open(&path)?;
    assert_eq!(text, "un\n");
    assert_eq!(file.check(), None);

    // Our own save is not a change.
    assert_eq!(file.save("deux\n")?, Saved::Written);
    assert_eq!(file.check(), None);
    assert_eq!(file.save("deux\n")?, Saved::Unchanged);

    // A touch that keeps the content is not a change either.
    age(&path, 30)?;
    assert_eq!(file.check(), None);

    // Another program's edit is reported once.
    fs::write(&path, "trois\n")?;
    age(&path, 20)?;
    assert_eq!(file.check(), Some(DiskState::Changed("trois\n".to_owned())));
    assert_eq!(file.check(), None);

    fs::remove_file(&path)?;
    assert_eq!(file.check(), Some(DiskState::Missing));
    Ok(())
}

#[test]
fn a_save_never_overwrites_an_unseen_external_change() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("note.md");
    fs::write(&path, "début\n")?;
    let (mut file, _) = OpenFile::open(&path)?;
    fs::write(&path, "modifié ailleurs\n")?;
    age(&path, 10)?;
    assert_eq!(file.save("mon texte\n")?, Saved::Conflict);
    assert_eq!(fs::read_to_string(&path)?, "modifié ailleurs\n");
    // Keeping one's own version is an explicit choice.
    file.overwrite("mon texte\n")?;
    assert_eq!(fs::read_to_string(&path)?, "mon texte\n");
    assert_eq!(file.check(), None);
    Ok(())
}

#[test]
fn files_that_are_not_text_are_refused() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("image.md");
    fs::write(&path, [0xff, 0xfe, 0x00])?;
    assert!(matches!(
        OpenFile::open(&path),
        Err(feuillet_store::ReadError::NotText)
    ));
    Ok(())
}

#[test]
fn preferences_round_trip_and_keep_recent_documents_unique()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("config").join("prefs.txt");
    let mut p = Prefs {
        library: Some(dir.path().join("Notes")),
        ..Prefs::default()
    };
    for name in ["a.md", "b.md", "a.md"] {
        p.opened(&dir.path().join(name));
    }
    assert_eq!(p.recent, [dir.path().join("a.md"), dir.path().join("b.md")]);
    p.save(&path)?;
    p.toggle_favourite(Path::new("/n/b.md"));
    p.theme = Theme::Dark;
    p.spelling_off = true;
    p.grammar_off = true;
    p.frames_off = true;
    p.updates_off = true;
    p.focus_mode = true;
    p.typography.dashes = false;
    p.typography.arrows = true;
    p.typography.style = Some(QuoteStyle::Hungarian);
    p.system_fonts = true;
    p.typewriter = true;
    p.zoom = p.zoom.larger();
    p.daily_goal = Some(500);
    p.assistant.model_reasoning = true;
    p.language = Some("en_GB".to_owned());
    p.use_library(Path::new("/n"));
    p.moved(Path::new("/n/b.md"), Some(Path::new("/n/c.md")));
    assert_eq!(p.favourites, [Path::new("/n/c.md")]);
    p.save(&path)?;
    assert_eq!(Prefs::load(&path), p);
    assert_eq!(
        Prefs::load(&dir.path().join("absent.txt")),
        Prefs::default()
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_read_only_file_is_left_as_it_is() -> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir()?;
    let doc = dir.path().join("note.md");
    fs::write(&doc, "ancien")?;
    fs::set_permissions(&doc, fs::Permissions::from_mode(0o444))?;
    let refused = write_atomic(&doc, "nouveau".as_bytes());
    assert!(refused.is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied));
    assert_eq!(fs::read_to_string(&doc)?, "ancien");
    assert_eq!(fs::read_dir(dir.path())?.count(), 1, "no temporary file");
    Ok(())
}
