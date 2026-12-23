//! `cargo run --release -p feuillet-proof --example check -- LANG FILE.md [suggest]`: prints the words of a
//! document the installed dictionary doesn't know, and with `suggest` what it proposes for each.

use std::collections::BTreeSet;
use std::time::Instant;

use feuillet_proof::{Dictionary, find, system_folders, words};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [lang, file, rest @ ..] = args.as_slice() else {
        return Err("usage: check LANG FILE.md [suggest]".into());
    };
    let files = find(&system_folders(), lang).ok_or("no dictionary for this language")?;
    let start = Instant::now();
    let dictionary = Dictionary::open(&files)?;
    let loaded = start.elapsed();
    let doc = feuillet_md::read(&std::fs::read_to_string(file)?);
    let start = Instant::now();
    let all: Vec<_> = doc.blocks().iter().flat_map(words).collect();
    let wrong: BTreeSet<&str> = all
        .iter()
        .map(|w| w.text.as_str())
        .filter(|w| !dictionary.is_correct(w))
        .collect();
    let checked = start.elapsed();
    for w in &wrong {
        if rest.is_empty() {
            println!("{w}");
        } else {
            println!("{w}: {}", dictionary.suggest(w, 5).join(", "));
        }
    }
    eprintln!(
        "{}: loaded in {loaded:.0?}, {} words checked in {checked:.0?}, {} unknown",
        files.name,
        all.len(),
        wrong.len()
    );
    Ok(())
}
