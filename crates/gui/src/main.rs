//! `feuillet [FOLDER | FILE.md]`: opens a library folder, or a document (its folder becomes the library
//! unless it is inside the current one). With no argument, the last library and document.
//! `feuillet --sample N` opens a generated sample document of N blocks, which is not saved.

// Without this, Windows opens a console window next to the app. Debug builds keep it, for their messages.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};

use feuillet_core::i18n::use_language;
use feuillet_gui::{app::App, sample};
use feuillet_proof::system_language;
use feuillet_store::Prefs;

/// The app icon, 256 px (`assets/icon-*.png` are the same picture at other sizes).
const ICON: &[u8] = include_bytes!("../assets/icon-256.png");

enum Start {
    Sample(usize),
    Path(PathBuf),
    Last,
}

fn main() -> eframe::Result {
    let mut start = Start::Last;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--sample") => match args.next().and_then(|n| n.to_str()?.parse().ok()) {
                Some(n) => start = Start::Sample(n),
                None => return usage("--sample needs a number of blocks"),
            },
            Some("-h" | "--help") => return usage(""),
            Some(a) if a.starts_with('-') => return usage(&format!("unknown option: {a}")),
            _ => start = Start::Path(PathBuf::from(arg)),
        }
    }
    let prefs_path = Prefs::default_path();
    let prefs = prefs_path.as_deref().map(Prefs::load).unwrap_or_default();
    // Before the app is made: it may already have something to say.
    use_language(prefs.interface, system_language().as_deref());
    let app = match start {
        Start::Sample(n) => App::new(sample::document(n)),
        Start::Path(p) => match std::fs::canonicalize(&p) {
            Ok(p) => library_app(Some(p), prefs_path, prefs),
            Err(e) => return usage(&format!("{}: {e}", p.display())),
        },
        Start::Last => library_app(None, prefs_path, prefs),
    };
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Feuillet")
        // Matches `assets/feuillet.desktop`, which is how Wayland desktops find the icon.
        .with_app_id("feuillet")
        .with_inner_size([1100.0, 760.0]);
    // The window icon (X11, Windows, macOS's dock); a broken image only loses the icon.
    if let Ok(icon) = eframe::icon_data::from_png_bytes(ICON) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let options = feuillet_gui::display::choose(options);
    eframe::run_native(
        "Feuillet",
        options,
        Box::new(move |cc| {
            let mut app = app;
            app.apply_fonts(&cc.egui_ctx);
            app.apply_theme(&cc.egui_ctx);
            app.html_clipboard = feuillet_gui::editor::HtmlClipboard::System;
            app.desk = feuillet_gui::editor::Desk::System;
            app.trash = feuillet_store::move_to_trash;
            app.printer = feuillet_store::print::print;
            feuillet_store::print::clear();
            app.set_spelling(feuillet_gui::spelling::Places::system());
            app.set_assistant_keys(
                feuillet_ai::KeyStore::System,
                feuillet_ai::Key::from_environment(),
            );
            if let Some(dir) = feuillet_store::manual::default_dir() {
                app.set_manual(dir);
            }
            let web = feuillet_gui::web::Web::default();
            app.set_updates(feuillet_gui::update::github(web.clone()));
            app.check_updates_at_start(&cc.egui_ctx);
            app.web = Some(web);
            app.background_saves = true;
            Ok(Box::new(app))
        }),
    )
}

/// The app on a library: from `path` (a folder or a document), or the remembered one.
fn library_app(path: Option<PathBuf>, prefs_path: Option<PathBuf>, prefs: Prefs) -> App {
    let remembered = prefs.library.clone().filter(|l| l.is_dir());
    let (library, file) = match path {
        Some(p) if p.is_dir() => (Some(p), None),
        Some(p) => {
            let inside = remembered.clone().filter(|l| p.starts_with(l));
            let folder = p.parent().map(Path::to_path_buf);
            (inside.or(folder), Some(p))
        }
        None => {
            let last = prefs
                .recent
                .iter()
                .find(|r| r.is_file() && remembered.as_ref().is_some_and(|l| r.starts_with(l)))
                .cloned();
            (remembered, last)
        }
    };
    let mut app = App::with_library(library, file, prefs_path.map(|p| (p, prefs)));
    if let Some(dir) = feuillet_store::History::default_dir() {
        app.set_history(dir);
    }
    if let Some(path) = feuillet_store::Daily::default_path() {
        app.set_daily(path);
    }
    if let Some(path) = feuillet_store::UiState::default_path("window.txt") {
        app.set_ui_state(path);
    }
    app
}

fn usage(err: &str) -> eframe::Result {
    if !err.is_empty() {
        eprintln!("feuillet: {err}");
    }
    eprintln!("usage: feuillet [FOLDER | FILE.md]\n       feuillet --sample BLOCKS");
    if err.is_empty() {
        Ok(())
    } else {
        std::process::exit(2)
    }
}
