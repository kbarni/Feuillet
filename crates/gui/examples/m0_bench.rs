//! M0 performance check: `cargo run --release -p feuillet-gui --example m0_bench [-- BLOCKS]`.
//! Runs the editor headless (no GPU) on the sample document and prints the time per frame for the first
//! layout, typing, Enter, and scrolling. The budget (design §7) is under 8 ms from keystroke to frame.

use std::time::{Duration, Instant};

use egui::{Event, Key};
use egui_kittest::Harness;
use feuillet_gui::{app::App, sample};

fn main() {
    let blocks = std::env::args()
        .nth(1)
        .and_then(|n| n.parse().ok())
        .unwrap_or(1000);
    let t = Instant::now();
    let mut h = Harness::builder()
        .with_size([1000.0, 760.0])
        .build_ui_state(
            |ui, app: &mut App| app.ui(ui),
            App::new(sample::document(blocks)),
        );
    h.step();
    println!(
        "{blocks} blocks, first frame (full layout): {:.1} ms",
        ms(t.elapsed())
    );

    let mut frames = Vec::new();
    for c in "Été déjà ".chars().cycle().take(200) {
        h.event(Event::Text(c.to_string()));
        let t = Instant::now();
        h.step();
        frames.push(t.elapsed());
    }
    report("typing", &mut frames);

    for _ in 0..50 {
        h.key_press(Key::Enter);
        let t = Instant::now();
        h.step();
        frames.push(t.elapsed());
    }
    report("Enter (split block)", &mut frames);

    for _ in 0..200 {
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
