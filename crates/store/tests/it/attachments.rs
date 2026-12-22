//! Attachments: saved next to the document, named by their content, never overwriting another one.

use std::fs;

use feuillet_store::attachments;

type Res = Result<(), Box<dyn std::error::Error>>;

#[test]
fn a_picture_goes_into_the_attachments_folder_next_to_the_document() -> Res {
    let dir = tempfile::tempdir()?;
    let doc = dir.path().join("notes.md");
    let rel = attachments::save(&doc, b"picture", "png")?;
    assert!(
        rel.starts_with("attachments/") && rel.ends_with(".png"),
        "{rel}"
    );
    assert_eq!(fs::read(dir.path().join(&rel))?, b"picture");
    // Nothing else is written: no temporary file left.
    let names: Vec<_> = fs::read_dir(dir.path().join("attachments"))?.collect();
    assert_eq!(names.len(), 1);
    Ok(())
}

#[test]
fn the_same_picture_is_saved_once_and_another_never_overwrites_it() -> Res {
    let dir = tempfile::tempdir()?;
    let doc = dir.path().join("notes.md");
    let first = attachments::save(&doc, b"picture", "png")?;
    assert_eq!(attachments::save(&doc, b"picture", "png")?, first);
    // Another file already holding that name (say, put there by hand) is kept.
    fs::write(dir.path().join(&first), b"something else")?;
    let second = attachments::save(&doc, b"picture", "png")?;
    assert_ne!(second, first);
    assert_eq!(fs::read(dir.path().join(&first))?, b"something else");
    assert_eq!(fs::read(dir.path().join(&second))?, b"picture");
    // Other content, other name.
    assert_ne!(attachments::save(&doc, b"other", "png")?, first);
    Ok(())
}
