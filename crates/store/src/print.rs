//! Printing a PDF Feuillet has made: with the desktop's own print window on Linux (the Print portal, which
//! works in a Flatpak too). Elsewhere, and where there is no portal, the PDF is left in the cache folder for
//! the system's viewer, which can print; it is deleted at the next start or the next time something is printed.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Seek as _, Write as _};
use std::path::{Path, PathBuf};

use crate::library::is_valid_name;

/// What became of a document to print.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Printed {
    /// The user chose a printer.
    Sent,
    Cancelled,
    /// There is no print window here: this file is to be opened in a viewer.
    Viewer(PathBuf),
}

/// Prints a PDF named `title`. Waits for the user, so it is for a thread.
pub fn print(title: &str, pdf: &[u8]) -> io::Result<Printed> {
    let dir = folder().ok_or(io::ErrorKind::NotFound)?;
    #[cfg(target_os = "linux")]
    if let Some(done) = portal(&dir, title, pdf)? {
        return Ok(done);
    }
    leave(&dir, title, pdf).map(Printed::Viewer)
}

/// Deletes what was left for a viewer.
pub fn clear() {
    if let Some(dir) = folder() {
        clear_in(&dir);
    }
}

fn folder() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "Feuillet").map(|d| d.cache_dir().join("print"))
}

/// Deletes the PDFs in `dir`. One a viewer keeps open may stay (Windows), until the next time.
fn clear_in(dir: &Path) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        if path.extension().is_some_and(|x| x == "pdf") {
            let _ = fs::remove_file(path);
        }
    }
}

/// Writes the PDF in `dir`, readable by the user only, in place of those left before.
pub fn leave(dir: &Path, title: &str, pdf: &[u8]) -> io::Result<PathBuf> {
    clear_in(dir);
    let name = if is_valid_name(title) {
        title
    } else {
        "Feuillet"
    };
    let (path, _) = create(dir, name, pdf)?;
    Ok(path)
}

/// A new file in `dir` holding the PDF, and ready to be read.
fn create(dir: &Path, name: &str, pdf: &[u8]) -> io::Result<(PathBuf, File)> {
    crate::history::create_private_dir(dir)?;
    let mut n = 1;
    loop {
        let path = match n {
            1 => dir.join(format!("{name}.pdf")),
            n => dir.join(format!("{name} {n}.pdf")),
        };
        let mut options = OpenOptions::new();
        options.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        match options.open(&path) {
            Ok(mut file) => {
                let written = file.write_all(pdf).and_then(|()| file.rewind());
                if let Err(e) = written {
                    let _ = fs::remove_file(&path);
                    return Err(e);
                }
                return Ok((path, file));
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && n < 1000 => n += 1,
            Err(e) => return Err(e),
        }
    }
}

/// Asks the desktop to print. `None` when it can't.
#[cfg(target_os = "linux")]
fn portal(dir: &Path, title: &str, pdf: &[u8]) -> io::Result<Option<Printed>> {
    // The desktop reads the open file: it needs no name, and nothing is left when both have closed it.
    let (path, file) = create(dir, "window", pdf)?;
    fs::remove_file(path)?;
    Ok(match ask(title, &file) {
        Ok(0) => Some(Printed::Sent),
        Ok(1) => Some(Printed::Cancelled),
        // The desktop has no print window, or it failed.
        Ok(_) | Err(_) => None,
    })
}

/// Shows the desktop's print window and returns its answer: 0 for printed, 1 for cancelled.
#[cfg(target_os = "linux")]
fn ask(title: &str, file: &File) -> zbus::Result<u32> {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicU32, Ordering};
    use zbus::zvariant::{Fd, OwnedValue, Value};

    const DESKTOP: &str = "org.freedesktop.portal.Desktop";
    static ASKED: AtomicU32 = AtomicU32::new(0);

    let bus = zbus::blocking::Connection::session()?;
    let token = format!("feuillet{}", ASKED.fetch_add(1, Ordering::Relaxed));
    let me = bus.unique_name().map(|n| n.as_str()).unwrap_or_default();
    let me = me.trim_start_matches(':').replace('.', "_");
    // The answer comes as a signal of this object: listened to before asking, or it could be missed.
    let request = format!("/org/freedesktop/portal/desktop/request/{me}/{token}");
    let request =
        zbus::blocking::Proxy::new(&bus, DESKTOP, request, "org.freedesktop.portal.Request")?;
    let mut answers = request.receive_signal("Response")?;
    let options = HashMap::from([("handle_token", Value::from(token.as_str()))]);
    bus.call_method(
        Some(DESKTOP),
        "/org/freedesktop/portal/desktop",
        Some("org.freedesktop.portal.Print"),
        "Print",
        &("", title, Fd::from(file), options),
    )?;
    let answer = answers
        .next()
        .ok_or_else(|| zbus::Error::Failure("no answer".to_owned()))?;
    let (code, _): (u32, HashMap<String, OwnedValue>) = answer.body().deserialize()?;
    Ok(code)
}
