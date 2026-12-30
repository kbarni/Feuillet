//! Import and export (design §2.5): a Feuillet document to and from other formats, through the craft-libs
//! flow model (`core::Document` ⇄ `craft_flow::Flow` ⇄ format). This is the only crate that depends on
//! craft-libs, so they can be swapped out.
//!
//! Export never changes the document. Import builds a new document and reports what it couldn't bring
//! over, so the UI can say so instead of dropping it silently.

pub mod bibliography;
mod book;
mod brand;
mod cells;
mod cite;
mod epub;
mod equations;
mod flow;
mod images;
mod latex;
mod layout;
mod math;
mod pdf;
mod refs;
mod tex;
mod webpage;
mod words;

use feuillet_core::Document;

use layout::Layout;

pub use flow::{from_flow, to_flow};
pub use images::load_from;
pub use words::{losses_text, problem_text};

/// The formats Feuillet reads and writes besides Markdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    /// Word (Office Open XML).
    Docx,
    /// PDF, typeset with typst. Export only.
    Pdf,
    /// OpenDocument text (LibreOffice).
    Odt,
    /// A web page.
    Html,
    /// A LaTeX article that compiles with any TeX distribution. Export only.
    Latex,
    /// An EPUB 3 e-book. Export only.
    Epub,
}

impl Format {
    pub const ALL: [Format; 6] = [
        Format::Docx,
        Format::Pdf,
        Format::Odt,
        Format::Html,
        Format::Latex,
        Format::Epub,
    ];

    /// The file extension, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Format::Docx => "docx",
            Format::Pdf => "pdf",
            Format::Odt => "odt",
            Format::Html => "html",
            Format::Latex => "tex",
            Format::Epub => "epub",
        }
    }

    /// Whether files in this format can be imported.
    pub fn imports(self) -> bool {
        matches!(self, Format::Docx | Format::Html | Format::Odt)
    }

    /// The format of a file name's extension.
    pub fn from_extension(ext: &str) -> Option<Format> {
        if ext.eq_ignore_ascii_case("htm") {
            return Some(Format::Html);
        }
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

/// Where an import finds and keeps pictures.
pub trait Pictures {
    /// The bytes of a file a web page refers to, by its path from the page.
    fn load(&self, _path: &str) -> Option<Vec<u8>> {
        None
    }

    /// Keeps a picture of the file with the document. Gives the path to write in the document, or `None`
    /// when it can't be kept.
    fn save(&mut self, extension: &str, bytes: &[u8]) -> Option<String>;
}

/// Keeps no picture: each one is a loss.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoPictures;

impl Pictures for NoPictures {
    fn save(&mut self, _: &str, _: &[u8]) -> Option<String> {
        None
    }
}

/// What an import couldn't bring over, by kind, with how many of each.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Losses {
    pub images: usize,
    /// Those that have no LaTeX form Feuillet can show, kept as text.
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
    /// What didn't come out as the document asks; the file is written all the same.
    pub problems: Vec<Problem>,
}

/// Something an export couldn't do as the document asks, for the UI to say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Images that couldn't go in the file (not found, outside the document's folder, not a picture,
    /// or on the network), shown as their alt text instead.
    MissingImages(usize),
    /// Citation groups in a document with no `bibliography:`, left as written.
    NoBibliography(usize),
    /// A bibliography file that couldn't be read.
    Bibliography { file: String, error: String },
    /// A `csl:` style that is neither bundled nor a readable `.csl` file; the default style is used.
    UnknownStyle(String),
    /// Documents this one is made of (`![[Chapter 1]]`) that couldn't go in it, left as written. The caller
    /// of [`export`], who puts them together, says so.
    MissingParts(Vec<String>),
    /// A `layout:` that isn't one Feuillet has; the usual one is used.
    UnknownLayout(String),
    /// Cited keys the bibliography doesn't have; their citations are left as written.
    UnknownCitations(Vec<String>),
    /// Formulas that use something Feuillet can't read, left as their source.
    Formulas(usize),
    /// Cross-references (`@fig:x`) and footnotes (`[^x]`) to nothing in the document, left as written.
    UnknownReferences(Vec<String>),
}

/// Writes the document in `format`. `load` gives the bytes of a file the document refers to (an image,
/// a bibliography, a citation style) from the path it writes (see [`load_from`]), or `None`.
pub fn export(
    doc: &Document,
    format: Format,
    load: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Exported, Error> {
    // Block ids (` ^id`) name blocks for links between Markdown files; a reader never sees them.
    let doc = &feuillet_core::anchors::without_block_ids(doc);
    // One picture typst can't read (damaged, or a BMP) would make the whole PDF fail: it counts as missing.
    let readable =
        |dest: &str| load(dest).filter(|b| craft_flow::image_px(b).is_none() || pdf::can_show(b));
    let load = if format == Format::Pdf {
        &readable
    } else {
        load
    };
    let mut built = flow::build(doc, load);
    built
        .problems
        .extend(math::refused(&built.formulas, format));
    let layout = Layout::of(doc, lang(doc).as_deref()).unwrap_or_else(|name| {
        built.problems.push(Problem::UnknownLayout(name));
        Layout::default()
    });
    layout.mark(&mut built.flow, format);
    let bytes = write(doc, &built, format, &layout)?;
    Ok(Exported {
        bytes,
        problems: built.problems,
    })
}

fn write(
    doc: &Document,
    built: &flow::Built,
    format: Format,
    layout: &Layout,
) -> Result<Vec<u8>, Error> {
    let to_doc = |mut flow: craft_flow::Flow| {
        layout.add_front(&mut flow);
        let mut word = craft_flow::to_doc(&flow);
        layout.dress(&mut word);
        word
    };
    let office;
    let flow = if matches!(format, Format::Pdf | Format::Latex) {
        &built.flow
    } else {
        office = math::office(&built.flow, &built.formulas);
        &office
    };
    match format {
        Format::Docx => {
            brand::docx();
            craft_docx::write(&to_doc(flow.clone())).map_err(|e| Error::Write(e.to_string()))
        }
        Format::Pdf => pdf::pdf(flow, &built.formulas, lang(doc).as_deref(), layout),
        Format::Odt => {
            let bytes = craft_odf::text::export(&to_doc(flow.clone())).map_err(Error::Write)?;
            brand::odt(bytes)
        }
        // craft's HTML and LaTeX writers drop footnotes: they become notes at the end.
        Format::Html => {
            let lang = lang(doc).unwrap_or_else(|| "en".to_owned());
            let mut flow = flow.clone();
            let headings = layout.address_headings(&mut flow);
            let flow = flow::endnotes(&flow);
            let html = craft_html::doc::export_flow(&flow, &lang);
            Ok(brand::html(html, layout, &headings).into_bytes())
        }
        Format::Epub => {
            let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S").to_string();
            epub::epub(flow, lang(doc).as_deref(), &now, layout)
        }
        Format::Latex => {
            let mut flow = flow::endnotes(flow);
            math::mark(&mut flow);
            let (flow, marks) = latex::mark(&flow, &built.sources);
            let tex = brand::latex(craft_latex::export(&craft_flow::to_doc(&flow)));
            let tex = if layout.is_report() {
                tex
            } else {
                book::latex(&tex, layout)
            };
            let tex = latex::finish(tex, &marks, lang(doc).as_deref());
            Ok(math::finish(tex, &built.formulas).into_bytes())
        }
    }
}

/// The document's language (`lang:` in the front matter), when it is a plain language tag.
fn lang(doc: &Document) -> Option<String> {
    feuillet_core::props::language(doc.front_matter.as_deref())
}

/// Reads a file in `format` into a new document, its pictures kept by `pictures`.
pub fn import(
    bytes: &[u8],
    format: Format,
    pictures: &mut dyn Pictures,
) -> Result<Imported, Error> {
    let mut found = webpage::Found::default();
    let flow = match format {
        Format::Docx => {
            craft_flow::begin_import();
            let mut word = craft_docx::read(bytes).map_err(|e| Error::Read(e.to_string()))?;
            found.equations = equations::Equations::of_word(&mut word);
            // With its footnotes and endnotes, which craft leaves out unless asked.
            let opts = craft_flow::FlowOpts {
                notes: true,
                ..craft_flow::FlowOpts::default()
            };
            craft_flow::from_doc_with(&word, opts)
        }
        Format::Html => return Ok(import_html(&String::from_utf8_lossy(bytes), pictures)),
        Format::Odt => {
            craft_flow::begin_import();
            let marked = equations::Equations::of_odt(bytes);
            let bytes = match &marked {
                Some((bytes, _)) => bytes,
                None => bytes,
            };
            let flow = craft_odf::text::parse(bytes).map_err(Error::Read)?;
            found.equations = marked.map(|(_, e)| e).unwrap_or_default();
            flow
        }
        Format::Pdf | Format::Latex | Format::Epub => {
            return Err(Error::Read(format!(
                "{} files can't be imported yet",
                format.extension()
            )));
        }
    };
    let (doc, losses) = flow::read(&flow, &found, pictures);
    Ok(Imported { doc, losses })
}

/// Reads HTML (a web page, or what a browser or a word processor puts on the clipboard) into a new
/// document. Pictures on the web stay there: the document gives their address.
pub fn import_html(html: &str, pictures: &mut dyn Pictures) -> Imported {
    let (flow, found, lost) = webpage::read(fragment(html), pictures);
    let (doc, mut losses) = flow::read(&flow, &found, pictures);
    losses.images += lost;
    Imported { doc, losses }
}

/// The part of clipboard HTML that was copied: between the `StartFragment`/`EndFragment` comments when
/// present (Windows' clipboard format, and some browsers), without the header Windows puts before it.
fn fragment(html: &str) -> &str {
    if let Some((_, rest)) = html.split_once("<!--StartFragment-->")
        && let Some((inner, _)) = rest.split_once("<!--EndFragment-->")
    {
        return inner;
    }
    if html.starts_with("Version:") {
        return html.find('<').map_or("", |i| &html[i..]);
    }
    html
}
