//! The PDF left for a viewer where there is no print window.

use std::fs;

use feuillet_store::print::leave;

#[test]
fn a_pdf_left_for_the_viewer_replaces_the_last_one_and_is_private()
-> Result<(), Box<dyn std::error::Error>> {
    let cache = tempfile::tempdir()?;
    let dir = cache.path().join("print");
    let first = leave(&dir, "Été", b"un")?;
    let second = leave(&dir, "a/b", b"deux")?;
    assert!(!first.exists());
    assert_eq!(second.parent(), Some(dir.as_path()));
    assert_eq!(fs::read(&second)?, b"deux");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        for p in [&dir, &second] {
            assert_eq!(fs::metadata(p)?.permissions().mode() & 0o077, 0);
        }
    }
    Ok(())
}
