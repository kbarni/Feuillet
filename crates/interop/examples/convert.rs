//! Converts between Markdown and DOCX as Feuillet's export and import do:
//! `cargo run -p feuillet-interop --example convert -- IN.md OUT.docx` writes a Word file;
//! `cargo run -p feuillet-interop --example convert -- IN.docx` prints the Markdown it imports as, and
//! what it couldn't bring over.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let usage = "usage: convert IN.md OUT.docx | convert IN.docx";
    let input = args.next().ok_or(usage)?;
    if input.ends_with(".docx") {
        let imported =
            feuillet_interop::import(&std::fs::read(&input)?, feuillet_interop::Format::Docx)?;
        print!("{}", feuillet_md::write(&imported.doc));
        if !imported.losses.is_empty() {
            eprintln!("not imported: {:?}", imported.losses);
        }
        return Ok(());
    }
    let output = args.next().ok_or(usage)?;
    let doc = feuillet_md::read(&std::fs::read_to_string(input)?);
    let bytes = feuillet_interop::export(&doc, feuillet_interop::Format::Docx)?;
    std::fs::write(output, bytes)?;
    Ok(())
}
