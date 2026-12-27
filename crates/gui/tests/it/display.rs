//! The display server chosen from the variables of the session.

use std::ffi::OsStr;
use std::os::unix::net::UnixListener;

use feuillet_gui::display::{Variables, only_x11_answers};

#[test]
fn x11_is_used_when_the_wayland_compositor_is_gone() -> std::io::Result<()> {
    let dir = tempfile::tempdir()?;
    let socket = dir.path().join("wayland-1");
    let session = Variables {
        wayland: Some(OsStr::new("wayland-1")),
        runtime_dir: Some(dir.path().as_os_str()),
        x11: Some(OsStr::new(":0")),
        ..Variables::default()
    };
    // The variable is left from an earlier session, without its socket.
    assert!(only_x11_answers(session));

    let compositor = UnixListener::bind(&socket)?;
    assert!(!only_x11_answers(session), "Wayland is there");
    let by_path = Variables {
        wayland: Some(socket.as_os_str()),
        runtime_dir: None,
        ..session
    };
    assert!(!only_x11_answers(by_path));

    // A compositor that crashed leaves its socket.
    drop(compositor);
    assert!(socket.exists() && only_x11_answers(session));

    // Without an X server, or with a connection given by the compositor, the choice stays winit's.
    let no_x11 = Variables {
        x11: None,
        ..session
    };
    let given = Variables {
        wayland_socket: Some(OsStr::new("5")),
        ..session
    };
    assert!(!only_x11_answers(no_x11) && !only_x11_answers(given));
    Ok(())
}
