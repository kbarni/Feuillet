//! `cargo run --release -p feuillet-store --example index_bench -- FOLDER [FILES]`: times the library index.
//! With FILES, first writes that many generated documents into FOLDER, which must be empty or absent.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use feuillet_core::find::{FindOptions, Query};
use feuillet_store::index::Reader;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let root = PathBuf::from(args.next().ok_or("usage: index_bench FOLDER [FILES]")?);
    if let Some(n) = args.next() {
        let n: usize = n.to_str().ok_or("FILES is a number")?.parse()?;
        if root.exists() && std::fs::read_dir(&root)?.next().is_some() {
            return Err("the folder isn't empty".into());
        }
        for i in 0..n {
            let mut t = format!("---\ntitle: Document {i}\n---\n\n# Partie {i}\n");
            for k in 0..20 {
                let to = (i * 31 + k * 977) % n;
                writeln!(
                    t,
                    "\nLe **rendement** de la parcelle {k} dépend de la densité des ceps, comme le montre \
                     [[Note {to}]] ; l'élève a mesuré la canopée à l'été, puis en automne. Les écarts \
                     restent faibles d'une année à l'autre."
                )?;
            }
            let dir = root.join(format!("Dossier {}", i % 50));
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join(format!("Note {i}.md")), t)?;
        }
    }
    let time = |what: &str, start: Instant| {
        println!("{what}: {:.1} ms", start.elapsed().as_secs_f64() * 1000.0);
    };
    let mut reader = Reader::new(root);
    let t = Instant::now();
    let names = reader.names();
    time(&format!("names of {} documents", names.docs().len()), t);
    let t = Instant::now();
    reader.refresh();
    time("read all", t);
    let t = Instant::now();
    let index = reader.index();
    time("link", t);
    let t = Instant::now();
    reader.refresh();
    time("refresh with nothing changed", t);
    for q in ["densite", "absent partout", "e"] {
        let t = Instant::now();
        let query = Query::new(q, FindOptions::default());
        let hits = index.search(&query, None, 300, &AtomicBool::new(false));
        let found = hits.map_or(0, |h| h.iter().map(|h| h.total).sum::<usize>());
        time(&format!("search \"{q}\" ({found} matches)"), t);
    }
    Ok(())
}
