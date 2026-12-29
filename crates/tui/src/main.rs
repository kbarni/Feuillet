//! `feuillet-tui [FOLDER | FILE.md]`: Feuillet in the terminal. Opens a library folder, or a document (its
//! folder becomes the library unless it is inside the current one). With no argument, the last library and
//! document. This file owns the terminal; the app is in the library crate.

use std::io::{self, Write as _, stdout};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use crossterm::clipboard::CopyToClipboard;
use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::execute;
use crossterm::terminal::{SetTitle, supports_keyboard_enhancement, window_size};
use feuillet_core::i18n::use_language;
use feuillet_proof::system_language;
use feuillet_store::{History, Prefs};
use feuillet_tui::app::App;
use feuillet_tui::{Clipboard, Places};
use ratatui::DefaultTerminal;

/// How long to wait for a key before looking at files and threads.
const TICK: Duration = Duration::from_millis(200);

const USAGE: &str = "usage: feuillet-tui [FOLDER | FILE.md]

Opens a library folder or a Markdown document in the terminal.
With no argument, the last ones. Ctrl+P lists every command, Ctrl+Q quits.";

fn main() -> ExitCode {
    let mut path = None;
    for arg in std::env::args_os().skip(1) {
        match arg.to_str() {
            Some("-h" | "--help") => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            Some("-V" | "--version") => {
                println!("feuillet-tui {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            Some(a) if a.starts_with('-') => return fail(&format!("unknown option: {a}\n{USAGE}")),
            _ if path.is_some() => return fail(USAGE),
            _ => match std::fs::canonicalize(&arg) {
                Ok(p) => path = Some(p),
                Err(e) => return fail(&format!("{}: {e}", Path::new(&arg).display())),
            },
        }
    }
    let mut app = start(path);
    match run(&mut app) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => fail(&e.to_string()),
    }
}

fn fail(why: &str) -> ExitCode {
    eprintln!("feuillet-tui: {why}");
    ExitCode::from(2)
}

/// The app on a library: from `path` (a folder or a document), or the remembered one.
fn start(path: Option<PathBuf>) -> App {
    let prefs_path = Prefs::default_path();
    let prefs = prefs_path.as_deref().map(Prefs::load).unwrap_or_default();
    use_language(prefs.interface, system_language().as_deref());
    let remembered = prefs.library.clone().filter(|l| l.is_dir());
    let (library, file) = match path {
        Some(p) if p.is_dir() => (Some(p), None),
        Some(p) => {
            let inside = remembered.filter(|l| p.starts_with(l));
            let folder = p.parent().map(Path::to_path_buf);
            (inside.or(folder), Some(p))
        }
        None => {
            let inside = |r: &&PathBuf| remembered.as_ref().is_some_and(|l| r.starts_with(l));
            let last = prefs
                .recent
                .iter()
                .find(|r| inside(r) && r.is_file())
                .cloned();
            (remembered, last)
        }
    };
    let history = History::default_dir().map(History::new);
    let prefs = prefs_path.map(|p| (p, prefs));
    let mut app = App::new(library, file.as_deref(), prefs, history);
    app.background_saves = true;
    app.manual = feuillet_store::manual::default_dir();
    app.clipboard = Clipboard::system();
    app.trash = feuillet_store::move_to_trash;
    app.open_url = |url| open::that_detached(url);
    app.set_spelling(Places::system());
    app.set_assistant_keys(
        feuillet_ai::KeyStore::System,
        feuillet_ai::Key::from_environment(),
    );
    if let Some(path) = feuillet_store::Daily::default_path() {
        app.set_daily(path);
    }
    if let Some(path) = feuillet_store::UiState::default_path("terminal.txt") {
        app.set_ui_state(path);
    }
    app
}

/// Set when the terminal is closed or the process is asked to end.
fn end_signals() -> io::Result<Arc<AtomicBool>> {
    let end = Arc::new(AtomicBool::new(false));
    #[cfg(unix)]
    for signal in [
        signal_hook::consts::SIGHUP,
        signal_hook::consts::SIGTERM,
        signal_hook::consts::SIGINT,
    ] {
        signal_hook::flag::register(signal, Arc::clone(&end))?;
    }
    Ok(end)
}

fn run(app: &mut App) -> io::Result<()> {
    let end = end_signals()?;
    // Gives the terminal back on a panic too.
    let mut terminal = ratatui::try_init()?;
    quiet_threads();
    app.enhanced = matches!(supports_keyboard_enhancement(), Ok(true));
    let modes = execute!(stdout(), EnableBracketedPaste, EnableMouseCapture);
    let modes = modes.and_then(|()| {
        if app.enhanced {
            let flags = KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES;
            execute!(stdout(), PushKeyboardEnhancementFlags(flags))?;
        }
        Ok(())
    });
    let since = Instant::now();
    let clock = || since.elapsed().as_secs_f64();
    let done = modes.and_then(|()| work(app, &mut terminal, &end, &clock));
    // Whatever ended the program, the document is saved first.
    app.close(clock());
    let unsaved =
        app.has_doc() && !matches!(app.status(), Some(feuillet_store::session::Status::Saved));
    restore_terminal(app.enhanced);
    if unsaved && !app.wants_to_quit() {
        let name = app
            .path()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        eprintln!("feuillet-tui: the last changes to {name} could not be saved");
    }
    done
}

/// The checks and readers that run in threads catch their panics, or only their own result is lost: the
/// screen must stay as it is, without the message drawn over the page.
fn quiet_threads() {
    let ours = std::thread::current().id();
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if std::thread::current().id() == ours {
            hook(info);
        }
    }));
}

/// How many times higher than wide the terminal's cells are; zero when it doesn't say.
fn cell_shape() -> f32 {
    let Ok(s) = window_size() else { return 0.0 };
    if [s.width, s.height, s.columns, s.rows].contains(&0) {
        return 0.0;
    }
    let (w, h) = (
        f32::from(s.width) / f32::from(s.columns),
        f32::from(s.height) / f32::from(s.rows),
    );
    // Some terminals give sizes that can't be true.
    let shape = h / w;
    if (1.0..=4.0).contains(&shape) {
        shape
    } else {
        0.0
    }
}

fn restore_terminal(enhanced: bool) {
    // The terminal may be gone: nothing more can be done then.
    if enhanced {
        let _ = execute!(stdout(), PopKeyboardEnhancementFlags);
    }
    let _ = execute!(
        stdout(),
        DisableMouseCapture,
        DisableBracketedPaste,
        SetTitle("")
    );
    let _ = ratatui::try_restore();
}

/// Reads the terminal in a thread of its own. When the terminal is closed, crossterm's read never returns
/// (it reads the end of the file again and again): the app must still be able to save and end.
fn read_keys() -> io::Result<Receiver<io::Result<Event>>> {
    let (tx, rx) = channel();
    std::thread::Builder::new()
        .name("keys".to_owned())
        .spawn(move || {
            loop {
                let e = event::read();
                let failed = e.is_err();
                if tx.send(e).is_err() || failed {
                    return;
                }
            }
        })?;
    Ok(rx)
}

fn work(
    app: &mut App,
    terminal: &mut DefaultTerminal,
    end: &AtomicBool,
    clock: &dyn Fn() -> f64,
) -> io::Result<()> {
    let keys = read_keys()?;
    let mut title = String::new();
    let mut changed = true;
    while !app.wants_to_quit() && !end.load(Ordering::Relaxed) {
        changed |= app.tick(clock());
        if changed {
            app.cell = cell_shape();
            terminal.draw(|f| app.draw(f))?;
            // Words found on screen are checked in a thread: it wakes the app.
            let new = title_of(app);
            if new != title {
                execute!(stdout(), SetTitle(&new))?;
                title = new;
            }
        }
        changed = false;
        let mut next = match keys.recv_timeout(TICK) {
            Ok(e) => Some(e),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return Err(io::ErrorKind::BrokenPipe.into()),
        };
        // Everything waiting is taken in before drawing: keys held down, a long paste.
        while let Some(e) = next {
            app.event(e?, clock());
            changed = true;
            if app.wants_to_quit() {
                break;
            }
            next = keys.try_recv().ok();
        }
        if let Some(text) = app.clipboard.take_for_terminal() {
            execute!(stdout(), CopyToClipboard::to_clipboard_from(text))?;
            stdout().flush()?;
        }
    }
    Ok(())
}

/// The window's title. A file's name can't send commands to the terminal.
fn title_of(app: &App) -> String {
    let name = app.path().and_then(|p| p.file_stem()).unwrap_or_default();
    let name: String = name
        .to_string_lossy()
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    if name.is_empty() {
        "Feuillet".to_owned()
    } else {
        format!("{name} — Feuillet")
    }
}
