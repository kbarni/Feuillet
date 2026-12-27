//! Which display server to use on Linux and BSD. winit takes Wayland as soon as `WAYLAND_DISPLAY` is set, and
//! gives up when nothing answers there. The variable can outlive its compositor: after a Wayland session, an X
//! session of the same user may still have it. X11 is asked for then.

use std::ffi::OsStr;
use std::os::unix::net::UnixStream;
use std::path::Path;

/// The variables that say where the display servers are.
#[derive(Clone, Copy, Debug, Default)]
pub struct Variables<'a> {
    /// `WAYLAND_DISPLAY`: a socket, by its name in `runtime_dir` or its path.
    pub wayland: Option<&'a OsStr>,
    /// `WAYLAND_SOCKET`: a connection already open, given by the compositor.
    pub wayland_socket: Option<&'a OsStr>,
    /// `XDG_RUNTIME_DIR`.
    pub runtime_dir: Option<&'a OsStr>,
    /// `DISPLAY`, for X11.
    pub x11: Option<&'a OsStr>,
}

/// Whether to use X11 although the variables name a Wayland compositor: it isn't there, and an X server may be.
pub fn only_x11_answers(v: Variables<'_>) -> bool {
    let set = |v: Option<&'_ OsStr>| v.is_some_and(|v| !v.is_empty());
    let Some(name) = v.wayland.filter(|n| !n.is_empty()) else {
        return false;
    };
    if set(v.wayland_socket) || !set(v.x11) {
        return false;
    }
    // An absolute name replaces the folder.
    let socket = Path::new(v.runtime_dir.unwrap_or_default()).join(name);
    !(socket.is_absolute() && UnixStream::connect(socket).is_ok())
}

/// Makes the window use X11 when that is the only display server there is.
pub fn choose(mut options: eframe::NativeOptions) -> eframe::NativeOptions {
    use winit::platform::x11::EventLoopBuilderExtX11 as _;

    let var = std::env::var_os;
    let (wayland, wayland_socket) = (var("WAYLAND_DISPLAY"), var("WAYLAND_SOCKET"));
    let (runtime_dir, x11) = (var("XDG_RUNTIME_DIR"), var("DISPLAY"));
    let found = Variables {
        wayland: wayland.as_deref(),
        wayland_socket: wayland_socket.as_deref(),
        runtime_dir: runtime_dir.as_deref(),
        x11: x11.as_deref(),
    };
    if only_x11_answers(found) {
        options.event_loop_builder = Some(Box::new(|builder| {
            builder.with_x11();
        }));
    }
    options
}
