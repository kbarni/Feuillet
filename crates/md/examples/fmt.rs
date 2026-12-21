//! `cargo run -p feuillet-md --example fmt -- FILE.md`: prints the file as Feuillet would save it.
fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: fmt FILE.md");
        std::process::exit(2);
    };
    match std::fs::read_to_string(&path) {
        Ok(src) => print!("{}", feuillet_md::write(&feuillet_md::read(&src))),
        Err(e) => {
            eprintln!("fmt: {path}: {e}");
            std::process::exit(1);
        }
    }
}
