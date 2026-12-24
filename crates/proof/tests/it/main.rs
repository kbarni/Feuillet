//! Spelling and grammar, with small dictionaries written here: what the system has installed doesn't matter.

mod checker;
mod dictionary;
mod grammar;
mod words;

use std::path::Path;

/// Writes a dictionary: `aff` rules and one word per item of `words` (with its flags).
fn write(folder: &Path, name: &str, aff: &str, words: &[&str]) -> std::io::Result<()> {
    std::fs::write(folder.join(format!("{name}.aff")), aff)?;
    let list = format!("{}\n{}\n", words.len(), words.join("\n"));
    std::fs::write(folder.join(format!("{name}.dic")), list)
}

const UTF8: &str = "SET UTF-8\nTRY esianrtolcdugmphbyfvkw\n";
