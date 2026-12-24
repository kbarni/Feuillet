//! The translations of the interface.

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::Path;

use feuillet_core::i18n::Language;
use feuillet_core::slash;

/// The texts given to `tr` or `mark` in the sources of every crate, and the names of the `/` menu.
fn shown() -> Result<BTreeSet<String>, Box<dyn Error>> {
    let mut out: BTreeSet<String> = slash::entries().iter().map(|e| e.name.to_owned()).collect();
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for krate in fs::read_dir(crates)? {
        let src = krate?.path().join("src");
        if src.is_dir() {
            scan(&src, &mut out)?;
        }
    }
    Ok(out)
}

fn scan(dir: &Path, out: &mut BTreeSet<String>) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            scan(&path, out)?;
        } else if path.extension().is_some_and(|e| e == "rs") {
            let source = fs::read_to_string(&path)?;
            for call in ["tr(", "mark("] {
                for (at, _) in source.match_indices(call) {
                    let before = source[..at].chars().next_back();
                    if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                        continue;
                    }
                    let rest = source[at + call.len()..].trim_start();
                    if let Some(rest) = rest.strip_prefix('"') {
                        out.insert(literal(rest));
                    }
                }
            }
        }
    }
    Ok(())
}

/// A string literal, from after its opening quote.
fn literal(source: &str) -> String {
    let mut out = String::new();
    let mut chars = source.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => match chars.next() {
                Some('\n') => while chars.next_if(|c| c.is_whitespace()).is_some() {},
                Some(c) => out.push(c),
                None => {}
            },
            c => out.push(c),
        }
    }
    out
}

fn translated() -> impl Iterator<Item = Language> {
    Language::ALL
        .into_iter()
        .filter(|l| *l != Language::English)
}

#[test]
fn every_text_is_translated_in_every_language() -> Result<(), Box<dyn Error>> {
    let shown = shown()?;
    for language in translated() {
        let missing: Vec<&String> = shown
            .iter()
            .filter(|t| language.translation(t).is_none())
            .collect();
        assert!(missing.is_empty(), "{language:?} lacks {missing:#?}");
        let unused: Vec<&str> = language
            .translated()
            .filter(|t| !shown.contains(*t))
            .collect();
        assert!(unused.is_empty(), "{language:?} has unused {unused:#?}");
    }
    Ok(())
}

/// A key, a name between braces or a TeX command that a translation lost would mislead or show nothing.
#[test]
fn translations_keep_what_is_not_words() {
    let kept = [
        "{weekday}",
        "{day}",
        "{month}",
        "Ctrl+S",
        "Alt+A",
        "[[",
        "@fig:",
        "tbl:",
        "\\left",
        "\\right",
        ".docx",
        ".odt",
        "lang: fr",
        "en_US",
        "https://",
        "Feuillet",
    ];
    for language in translated() {
        for english in language.translated() {
            let text = language.translation(english).unwrap_or_default();
            for k in kept.iter().filter(|k| english.contains(**k)) {
                assert!(text.contains(k), "{language:?}: {k} is not in {text:?}");
            }
        }
    }
}

#[test]
fn a_language_is_found_from_the_systems_tag() {
    for tag in ["fr", "fr-FR", "fr_CA", "FR"] {
        assert_eq!(Language::from_tag(tag), Some(Language::French), "{tag}");
    }
    for tag in ["", "C", "hu-HU", "frr"] {
        assert_eq!(Language::from_tag(tag), None, "{tag}");
    }
}
