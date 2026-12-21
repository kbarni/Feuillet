//! `feuillet [FOLDER | FILE.md]`: opens a library folder, or a document (its folder becomes the library
//! unless it is inside the current one). With no argument, the last library and document.
//! `feuillet --sample N` opens a generated sample document of N blocks, which is not saved.

use std::path::{Path, PathBuf};

use feuillet_gui::{app::App, fonts, sample};
use feuillet_store::Prefs;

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
    let app = match start {
        Start::Sample(n) => App::new(sample::document(n)),
        Start::Path(p) => match std::fs::canonicalize(&p) {
            Ok(p) => library_app(Some(p)),
            Err(e) => return usage(&format!("{}: {e}", p.display())),
        },
        Start::Last => library_app(None),
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Feuillet")
            .with_inner_size([1100.0, 760.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Feuillet",
        options,
        Box::new(move |cc| {
            let mut app = app;
            app.set_faces(fonts::install(&cc.egui_ctx));
            Ok(Box::new(app))
        }),
    )
}

/// The app on a library: from `path` (a folder or a document), or the remembered one.
fn library_app(path: Option<PathBuf>) -> App {
    let prefs_path = Prefs::default_path();
    let prefs = prefs_path.as_deref().map(Prefs::load).unwrap_or_default();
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
    App::with_library(library, file, prefs_path.map(|p| (p, prefs)))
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
