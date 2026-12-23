//! Converts between Markdown and DOCX as Feuillet's export and import do:
//! `cargo run -p feuillet-interop --example convert -- IN.md OUT.docx` (or `.pdf`, `.odt`, `.html`, `.tex`, `.epub`) writes the file;
//! `cargo run -p feuillet-interop --example convert -- IN.docx` prints the Markdown it imports as, and
//! what it couldn't bring over; pictures are only named, not written.

/// Gives pictures the names they could have, without writing them.
struct Named(usize, std::path::PathBuf);

impl feuillet_interop::Pictures for Named {
    fn load(&self, path: &str) -> Option<Vec<u8>> {
        feuillet_interop::load_from(self.1.parent()?)(path)
    }

    fn save(&mut self, extension: &str, bytes: &[u8]) -> Option<String> {
        self.0 += 1;
        eprintln!("picture {}: {} bytes", self.0, bytes.len());
        Some(format!("attachments/picture {}.{extension}", self.0))
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let usage =
        "usage: convert IN.md OUT.(docx|pdf|odt|html|tex|epub) | convert IN.(docx|odt|html)";
    let input = args.next().ok_or(usage)?;
    let in_format = std::path::Path::new(&input)
        .extension()
        .and_then(|e| feuillet_interop::Format::from_extension(&e.to_string_lossy()))
        .filter(|f| f.imports());
    if let Some(format) = in_format {
        let imported = feuillet_interop::import(
            &std::fs::read(&input)?,
            format,
            &mut Named(0, std::path::PathBuf::from(&input)),
        )?;
        print!("{}", feuillet_md::write(&imported.doc));
        if !imported.losses.is_empty() {
            eprintln!("not imported: {:?}", imported.losses);
        }
        return Ok(());
    }
    let output = args.next().ok_or(usage)?;
    let doc = feuillet_md::read(&std::fs::read_to_string(&input)?);
    let ext = std::path::Path::new(&output)
        .extension()
        .map(|e| e.to_string_lossy().into_owned());
    let format = ext
        .and_then(|e| feuillet_interop::Format::from_extension(&e))
        .ok_or(usage)?;
    let start = std::time::Instant::now();
    let dir = std::path::Path::new(&input)
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .to_path_buf();
    let out = feuillet_interop::export(&doc, format, &feuillet_interop::load_from(&dir))?;
    for problem in &out.problems {
        eprintln!("{problem:?}");
    }
    let bytes = out.bytes;
    eprintln!(
        "{} bytes in {:.0} ms",
        bytes.len(),
        start.elapsed().as_secs_f64() * 1000.0
    );
    std::fs::write(output, bytes)?;
    Ok(())
}
