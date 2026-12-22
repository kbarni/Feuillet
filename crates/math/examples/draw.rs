//! Draws formulas to a PGM image, one under the other, and prints how long each took:
//! `cargo run -p feuillet-math --example draw -- FORMULAS.txt OUT.pgm [SCALE]` (one formula per line; a line
//! starting with `inline ` is drawn as in running text).

use std::io::Write as _;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let usage = "usage: draw FORMULAS.txt OUT.pgm [SCALE]";
    let lines = std::fs::read_to_string(args.next().ok_or(usage)?)?;
    let out = args.next().ok_or(usage)?;
    let scale: f32 = args.next().map_or(Ok(2.0), |s| s.parse())?;
    let mut drawn = Vec::new();
    for line in lines.lines().filter(|l| !l.trim().is_empty()) {
        let (tex, display) = match line.strip_prefix("inline ") {
            Some(t) => (t, false),
            None => (line, true),
        };
        let start = std::time::Instant::now();
        let result = feuillet_math::render(tex, display, 16.0, scale);
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        match result {
            Ok(b) => {
                println!(
                    "{ms:7.2} ms  {}x{} baseline {}  {tex}",
                    b.width, b.height, b.baseline
                );
                drawn.push(b);
            }
            Err(e) => println!(
                "{ms:7.2} ms  {e}: {tex}\n    {:?}",
                feuillet_math::translate(tex)
            ),
        }
    }
    let width = drawn.iter().map(|b| b.width).max().unwrap_or(1) + 20;
    let height: usize = drawn.iter().map(|b| b.height + 12).sum::<usize>() + 12;
    let mut image = vec![255u8; width * height];
    let mut y = 12;
    for b in &drawn {
        for row in 0..b.height {
            for x in 0..b.width {
                image[(y + row) * width + 10 + x] = 255 - b.alpha[row * b.width + x];
            }
        }
        y += b.height + 12;
    }
    let mut f = std::fs::File::create(out)?;
    write!(f, "P5\n{width} {height}\n255\n")?;
    f.write_all(&image)?;
    Ok(())
}
