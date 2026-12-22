//! Import and export (design §2.5): a Feuillet document to and from other formats, through the craft-libs
//! flow model (`core::Document` ⇄ `craft_flow::Flow` ⇄ format). This is the only crate that depends on
//! craft-libs, so they can be swapped out.
//!
//! Export never changes the document. Import builds a new document and reports what it couldn't bring
//! over, so the UI can say so instead of dropping it silently.

mod brand;
mod flow;
mod images;
mod pdf;

use feuillet_core::Document;

pub use flow::{from_flow, to_flow};
pub use images::load_from;

/// The formats Feuillet reads and writes besides Markdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    /// Word (Office Open XML).
    Docx,
    /// PDF, typeset with typst. Export only.
    Pdf,
    /// OpenDocument text (LibreOffice). Export only for now.
    Odt,
    /// A standalone web page. Export only for now.
    Html,
    /// A LaTeX article that compiles with any TeX distribution. Export only.
    Latex,
}

impl Format {
    pub const ALL: [Format; 5] = [
        Format::Docx,
        Format::Pdf,
        Format::Odt,
        Format::Html,
        Format::Latex,
    ];

    /// The file extension, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Format::Docx => "docx",
            Format::Pdf => "pdf",
            Format::Odt => "odt",
            Format::Html => "html",
            Format::Latex => "tex",
        }
    }

    /// Whether files in this format can be imported.
    pub fn imports(self) -> bool {
        self == Format::Docx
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

/// An exported file.
#[derive(Debug)]
pub struct Exported {
    pub bytes: Vec<u8>,
    /// Images that couldn't go in the file (not found, outside the document's folder, not a picture, or
    /// on the network), and are shown as their alt text instead.
    pub missing_images: usize,
}

/// Writes the document in `format`. `load` gives the bytes of a picture from the path the document
/// writes (see [`load_from`]), or `None`.
pub fn export(
    doc: &Document,
    format: Format,
    load: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Exported, Error> {
    let (flow, missing_images) = to_flow(doc, load);
    let bytes = write(doc, &flow, format)?;
    Ok(Exported {
        bytes,
        missing_images,
    })
}

fn write(doc: &Document, flow: &craft_flow::Flow, format: Format) -> Result<Vec<u8>, Error> {
    match format {
        Format::Docx => {
            brand::docx();
            let word = craft_flow::to_doc(flow);
            craft_docx::write(&word).map_err(|e| Error::Write(e.to_string()))
        }
        Format::Pdf => pdf::pdf(flow, lang(doc).as_deref()),
        Format::Odt => {
            let bytes = craft_odf::text::export(&craft_flow::to_doc(flow)).map_err(Error::Write)?;
            brand::odt(bytes)
        }
        Format::Html => {
            let lang = lang(doc).unwrap_or_else(|| "en".to_owned());
            Ok(brand::html(craft_html::doc::export_flow(flow, &lang)).into_bytes())
        }
        Format::Latex => {
            Ok(brand::latex(craft_latex::export(&craft_flow::to_doc(flow))).into_bytes())
        }
    }
}

/// The document's language (`lang:` in the front matter), when it is a plain language tag.
fn lang(doc: &Document) -> Option<String> {
    let props = feuillet_core::props::properties(doc.front_matter.as_deref());
    match &props.iter().find(|p| p.key == "lang")?.value {
        feuillet_core::props::Value::Text(t)
            if !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') =>
        {
            Some(t.to_ascii_lowercase())
        }
        _ => None,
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
        Format::Pdf | Format::Odt | Format::Html | Format::Latex => {
            return Err(Error::Read(format!(
                "{} files can't be imported yet",
                format.extension()
            )));
        }
    };
    let (doc, losses) = from_flow(&flow);
    Ok(Imported { doc, losses })
}
