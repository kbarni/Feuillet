//! Import and export (design §2.5): a Feuillet document to and from other formats, through the craft-libs
//! flow model (`core::Document` ⇄ `craft_flow::Flow` ⇄ format). This is the only crate that depends on
//! craft-libs, so they can be swapped out.
//!
//! Export never changes the document. Import builds a new document and reports what it couldn't bring
//! over, so the UI can say so instead of dropping it silently.

mod flow;
mod pdf;

use feuillet_core::Document;

pub use flow::{from_flow, to_flow};

/// The formats Feuillet reads and writes besides Markdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    /// Word (Office Open XML).
    Docx,
    /// PDF, typeset with typst. Export only.
    Pdf,
}

impl Format {
    pub const ALL: [Format; 2] = [Format::Docx, Format::Pdf];

    /// The file extension, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Format::Docx => "docx",
            Format::Pdf => "pdf",
        }
    }

    /// Whether files in this format can be imported.
    pub fn imports(self) -> bool {
        self != Format::Pdf
    }

    /// The format of a file name's extension.
    pub fn from_extension(ext: &str) -> Option<Format> {
        Format::ALL
            .into_iter()
            .find(|f| f.extension().eq_ignore_ascii_case(ext))
    }
}

#[derive(Debug)]
pub enum Error {
    /// The file isn't in the format, or is damaged.
    Read(String),
    /// The document couldn't be written in the format.
    Write(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Read(e) => write!(f, "could not read the file: {e}"),
            Error::Write(e) => write!(f, "could not write the file: {e}"),
        }
    }
}

impl std::error::Error for Error {}

/// What an import couldn't bring over, by kind, with how many of each.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Losses {
    pub images: usize,
    pub equations: usize,
    /// Fields, comments, text boxes and other objects with no place in a Markdown document.
    pub objects: usize,
}

impl Losses {
    pub fn is_empty(&self) -> bool {
        *self == Losses::default()
    }
}

/// An imported document and what it lost.
#[derive(Debug)]
pub struct Imported {
    pub doc: Document,
    pub losses: Losses,
}

/// Writes the document in `format`.
pub fn export(doc: &Document, format: Format) -> Result<Vec<u8>, Error> {
    let flow = to_flow(doc);
    match format {
        Format::Docx => {
            let word = craft_flow::to_doc(&flow);
            craft_docx::write(&word).map_err(|e| Error::Write(e.to_string()))
        }
        Format::Pdf => {
            let props = feuillet_core::props::properties(doc.front_matter.as_deref());
            let lang = props
                .iter()
                .find(|p| p.key == "lang")
                .and_then(|p| match &p.value {
                    feuillet_core::props::Value::Text(t) => Some(t.as_str()),
                    _ => None,
                });
            pdf::pdf(&flow, lang)
        }
    }
}

/// Reads a file in `format` into a new document.
pub fn import(bytes: &[u8], format: Format) -> Result<Imported, Error> {
    let flow = match format {
        Format::Docx => {
            craft_flow::begin_import();
            let word = craft_docx::read(bytes).map_err(|e| Error::Read(e.to_string()))?;
            craft_flow::from_doc(&word)
        }
        Format::Pdf => return Err(Error::Read("PDF files can't be imported".to_owned())),
    };
    let (doc, losses) = from_flow(&flow);
    Ok(Imported { doc, losses })
}
