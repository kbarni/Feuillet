//! `feuillet [--sample N]`: opens the editor on a generated sample document of N blocks (default 1000).
//! Opening and saving files comes with M1.

use feuillet_gui::{app::App, fonts, sample};

fn main() -> eframe::Result {
    let mut blocks = 1000;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--sample" => match args.next().and_then(|n| n.parse().ok()) {
                Some(n) => blocks = n,
                None => return usage("--sample needs a number of blocks"),
            },
            "-h" | "--help" => return usage(""),
            other => {
                return usage(&format!(
                    "unknown argument: {other} (opening files comes with M1)"
                ));
            }
        }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Feuillet")
            .with_inner_size([1000.0, 760.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Feuillet",
        options,
        Box::new(move |cc| {
            let mut app = App::new(sample::document(blocks));
            app.set_faces(fonts::install(&cc.egui_ctx));
            Ok(Box::new(app))
        }),
    )
}

fn usage(err: &str) -> eframe::Result {
    if !err.is_empty() {
        eprintln!("feuillet: {err}");
    }
    eprintln!("usage: feuillet [--sample N]");
    if err.is_empty() {
        Ok(())
    } else {
        std::process::exit(2)
    }
}
