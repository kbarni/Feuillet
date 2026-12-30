//! What an export or an import couldn't do, in words for the user.

use feuillet_core::i18n::tr;

use crate::{Losses, Problem};

/// Something an export couldn't do as the document asks, in words.
pub fn problem_text(p: &Problem) -> String {
    match p {
        Problem::Formulas(n) => format!(
            "{} ({n}).",
            tr("Formulas this format can't take are left as their source")
        ),
        Problem::MissingImages(n) => format!(
            "{} ({n}).",
            tr("Images that can't be found or loaded are shown as their description")
        ),
        Problem::NoBibliography(n) => format!(
            "{} ({n}).",
            tr("Citations are left as written: the document names no bibliography file")
        ),
        Problem::Bibliography { file, error } => {
            format!("{} {file}: {error}.", tr("Can't read the bibliography"))
        }
        Problem::UnknownStyle(name) => format!(
            "{} \"{name}\"; {}",
            tr("Unknown citation style"),
            tr("the default style (APA) is used.")
        ),
        Problem::MissingParts(names) => format!(
            "{} {}.",
            tr("Documents that can't be put in this one, left as written:"),
            names.join(", ")
        ),
        Problem::UnknownLayout(name) => format!(
            "{} \"{name}\"; {}",
            tr("Unknown layout"),
            tr("that of a report is used.")
        ),
        Problem::UnknownCitations(keys) => format!(
            "{} {}.",
            tr("Not in the bibliography, left as written:"),
            keys.join(", ")
        ),
        Problem::UnknownReferences(labels) => format!(
            "{} {}.",
            tr("References to nothing in the document, left as written:"),
            labels.join(", ")
        ),
    }
}

/// What an import or a paste couldn't bring over, in words after `lead`; `None` when nothing was lost.
pub fn losses_text(lead: &str, l: &Losses) -> Option<String> {
    if l.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    if l.images > 0 {
        parts.push(format!("{} ({})", tr("images"), l.images));
    }
    if l.equations > 0 {
        parts.push(format!(
            "{} ({})",
            tr("equations, kept as text"),
            l.equations
        ));
    }
    if l.objects > 0 {
        parts.push(format!("{} ({})", tr("other objects"), l.objects));
    }
    Some(format!("{} {}.", lead, parts.join(", ")))
}
