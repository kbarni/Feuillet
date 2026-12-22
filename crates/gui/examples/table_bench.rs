//! Time per frame in a large table: `cargo run --release -p feuillet-gui --example table_bench [-- ROWS]`.
//! Headless, like `m0_bench`: the first layout, typing in the middle of the table, adding rows, scrolling.
//! The budget (design §7) is under 8 ms from keystroke to frame.

use std::time::{Duration, Instant};

use egui::{Event, Key};
use egui_kittest::Harness;
use feuillet_core::{Pos, Selection, TableAction, table};
use feuillet_gui::{app::App, commands::Command};

fn main() {
    let rows: usize = std::env::args()
        .nth(1)
        .and_then(|n| n.parse().ok())
        .unwrap_or(100);
    let mut md = String::from(
        "Avant.\n\n| Parcelle | Variété | Rendement | Remarque |\n|---|---|--:|---|\n",
    );
    for i in 0..rows {
        md.push_str(&format!(
            "| P{i} | **Éclair** | {},{} | irriguée le {i}e jour, puis laissée sans eau jusqu'à la récolte de la fin de l'été |\n",
            i % 13,
            i % 10
        ));
    }
    let t = Instant::now();
    let mut h = Harness::builder()
        .with_size([1000.0, 760.0])
        .build_ui_state(
            |ui, app: &mut App| app.ui(ui),
            App::new(feuillet_md::read(&md)),
        );
    h.step();
    println!("{rows} rows, first frame: {:.1} ms", ms(t.elapsed()));

    let doc = h.state().view.editor.doc();
    let Some(b) = doc.blocks().get(1) else { return };
    let cell = table::grid(&b.text)[rows / 2][3].end;
    let at = Pos::new(b.id, cell);
    h.state_mut()
        .view
        .editor
        .set_selection(Selection::caret(at));
    h.step();

    let mut frames = Vec::new();
    for c in "Été déjà ".chars().cycle().take(100) {
        h.event(Event::Text(c.to_string()));
        let t = Instant::now();
        h.step();
        frames.push(t.elapsed());
    }
    report("typing", &mut frames);

    let ctx = h.ctx.clone();
    for i in 0..20 {
        let t = Instant::now();
        let add = Command::Table(TableAction::RowBelow);
        h.state_mut().view.run_command(&ctx, add, f64::from(i));
        h.step();
        frames.push(t.elapsed());
    }
    report("insert row", &mut frames);

    for _ in 0..50 {
        h.key_press(Key::PageDown);
        let t = Instant::now();
        h.step();
        frames.push(t.elapsed());
    }
    report("PageDown (scroll)", &mut frames);
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn report(what: &str, frames: &mut Vec<Duration>) {
    frames.sort();
    let p = |q: f64| ms(frames[((frames.len() - 1) as f64 * q) as usize]);
    println!(
        "{what:>20}: median {:.2} ms, p95 {:.2} ms, max {:.2} ms",
        p(0.5),
        p(0.95),
        p(1.0)
    );
    frames.clear();
}
