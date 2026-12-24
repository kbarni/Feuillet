//! `cargo run --release -p feuillet-proof --example grammar -- LANG FILE.md`: prints what the grammar check
//! says of a document in English.

use std::sync::mpsc::channel;
use std::time::Instant;

use feuillet_proof::Grammar;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [lang, file] = args.as_slice() else {
        return Err("usage: grammar LANG FILE.md".into());
    };
    let doc = feuillet_md::read(&std::fs::read_to_string(file)?);
    let (wake, woken) = channel();
    let mut grammar = Grammar::new(move || {
        let _ = wake.send(());
    });
    grammar.set_language(Some(lang));
    if !grammar.is_active() {
        return Err("only English is checked".into());
    }
    let start = Instant::now();
    for b in doc.blocks() {
        grammar.remarks(b);
    }
    let mut count = 0;
    for b in doc.blocks() {
        while !grammar.remarks(b).complete {
            woken.recv()?;
            grammar.poll();
            if !grammar.is_active() {
                return Err("the grammar check stopped".into());
            }
        }
        let chars: Vec<char> = b.text.chars().collect();
        for r in grammar.remarks(b).list {
            count += 1;
            let text = |a: usize, b: usize| chars[a..b].iter().collect::<String>();
            println!(
                "{}[{}]{}\n    {} {:?}",
                text(r.start.saturating_sub(30), r.start),
                text(r.start, r.end),
                text(r.end, chars.len().min(r.end + 20)),
                r.message,
                r.fixes
            );
        }
    }
    eprintln!("{count} remarks in {:.0?}", start.elapsed());
    Ok(())
}
