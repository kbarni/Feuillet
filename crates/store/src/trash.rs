//! Moving a document to the system's trash. Nothing is ever deleted here: when the trash can't take the
//! file, it stays where it is and the error says why.

use std::io;
use std::path::Path;

/// Moves a file, or a folder with all it holds, to the system's trash (the Recycle Bin on Windows).
pub fn move_to_trash(path: &Path) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    if Path::new("/.flatpak-info").exists() {
        return portal(path);
    }
    dua_trash::trash(path).map(drop)
}

/// In a Flatpak, the application's data folder isn't the user's, so neither is the trash in it: the
/// desktop is asked to do it (the Trash portal).
#[cfg(target_os = "linux")]
fn portal(path: &Path) -> io::Result<()> {
    use zbus::zvariant::Fd;
    let file = std::fs::OpenOptions::new()
        .read(true)
        // A folder can only be opened to be read.
        .write(!path.is_dir())
        .open(path)?;
    let ask = || -> zbus::Result<u32> {
        let bus = zbus::blocking::Connection::session()?;
        let reply = bus.call_method(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.portal.Trash"),
            "TrashFile",
            &(Fd::from(&file),),
        )?;
        reply.body().deserialize()
    };
    match ask() {
        Ok(1) => Ok(()),
        Ok(_) => Err(io::Error::other("the desktop couldn't do it")),
        Err(e) => Err(io::Error::other(e)),
    }
}
