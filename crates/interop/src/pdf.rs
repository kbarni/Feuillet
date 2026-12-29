//! PDF export through typst (design §5.6, option A): the flow is written as typst markup and compiled
//! in-process. Every piece of document text goes in as a typst string literal (`#"…"`), so nothing a
//! document contains can be read as typst syntax.
//!
//! The typst world is closed: the main file and the document's images are its only files, it has no
//! packages (nothing is ever downloaded), no clock, and the system's fonts, found once per run.

use std::collections::HashMap;
use std::fmt::Write as _;

use craft_flow::{Cell, FBlock, FTable, Flow, Fmt, Inline, Kind, Para};
use craft_wordmodel::Align;
use feuillet_math::fonts;
use typst::diag::{FileError, FileResult, Severity};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::visualize::{ExchangeFormat, RasterImage};
use typst::{Library, LibraryExt as _, World};
use typst_layout::PagedDocument;

use crate::Error;
use crate::math::{self, Formula};

/// Serif faces common on Linux, macOS and Windows, in order of preference; typst falls back to any other
/// font for glyphs they lack.
const FONTS: &[&str] = &[
    "Libertinus Serif",
    "Source Serif 4",
    "Noto Serif",
    "DejaVu Serif",
    "Liberation Serif",
    "Georgia",
    "Times New Roman",
];
/// Matches the DOCX export's highlight and link colours.
const HIGHLIGHT: &str = "rgb(\"#fff078\")";
const LINK: &str = "rgb(\"#0563c1\")";

/// Whether a picture can go in the PDF.
pub fn can_show(picture: &[u8]) -> bool {
    ExchangeFormat::detect(picture)
        .is_some_and(|f| RasterImage::plain(Bytes::new(picture.to_vec()), f).is_ok())
}

/// Compiles the flow to a PDF.
pub fn pdf(
    flow: &Flow,
    formulas: &[Formula],
    lang: Option<&str>,
    is_book: bool,
) -> Result<Vec<u8>, Error> {
    let doc = typeset(flow, formulas, lang, is_book)?;
    typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default())
        .map_err(|errors| Error::Write(first_message(&errors)))
}

/// Lays the flow out in pages.
fn typeset(
    flow: &Flow,
    formulas: &[Formula],
    lang: Option<&str>,
    is_book: bool,
) -> Result<PagedDocument, Error> {
    let mut w = Writer {
        out: String::new(),
        files: Vec::new(),
        formulas,
        is_book,
    };
    let source = w.document(flow, lang);
    let world = Closed::new(source, w.files)?;
    typst::compile::<PagedDocument>(&world)
        .output
        .map_err(|errors| Error::Write(first_message(&errors)))
}

fn first_message(errors: &[typst::diag::SourceDiagnostic]) -> String {
    errors
        .iter()
        .find(|e| e.severity == Severity::Error)
        .or(errors.first())
        .map_or_else(
            || "typesetting failed".to_owned(),
            |e| e.message.to_string(),
        )
}

// ---- the world -------------------------------------------------------------------------------------

struct Closed {
    library: LazyHash<Library>,
    main: Source,
    files: HashMap<FileId, Bytes>,
}

fn file_id(path: &str) -> Result<FileId, Error> {
    let vpath = VirtualPath::new(path).map_err(|e| Error::Write(format!("{e:?}")))?;
    Ok(RootedPath::new(VirtualRoot::Project, vpath).intern())
}

impl Closed {
    fn new(source: String, files: Vec<(String, Bytes)>) -> Result<Self, Error> {
        let mut map = HashMap::new();
        for (p, b) in files {
            map.insert(file_id(&p)?, b);
        }
        Ok(Closed {
            library: LazyHash::new(Library::default()),
            main: Source::new(file_id("/main.typ")?, source),
            files: map,
        })
    }
}

impl World for Closed {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        fonts().book()
    }

    fn main(&self) -> FileId {
        self.main.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            Ok(self.main.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.files.get(&id).cloned().ok_or(FileError::AccessDenied)
    }

    fn font(&self, index: usize) -> Option<Font> {
        fonts().font(index)
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}

// ---- markup ----------------------------------------------------------------------------------------

/// A typst string literal: the text, never read as markup.
fn lit(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

const PAGE: &str = "paper: \"a4\", margin: 2.5cm";
/// Wide margins, for lines as short as a book's on a sheet any printer takes.
const BOOK_PAGE: &str = "paper: \"a4\", margin: (x: 4.4cm, top: 3.5cm, bottom: 4cm)";
/// typst indents a paragraph only when it follows another, as a book does. Its chapters start a page; the first
/// one starts no new page when nothing is before it.
const BOOK_RULES: &str = "#set par(first-line-indent: 1.4em, spacing: 0.65em)
#show heading.where(level: 1): it => { pagebreak(weak: true); v(2.5cm); align(center, it); v(1cm) }
";

struct Writer<'a> {
    out: String,
    /// Images, as files of the world.
    files: Vec<(String, Bytes)>,
    formulas: &'a [Formula],
    is_book: bool,
}

impl Writer<'_> {
    fn document(&mut self, flow: &Flow, lang: Option<&str>) -> String {
        let m = &flow.meta;
        let mut doc = vec![];
        if !m.title.trim().is_empty() {
            doc.push(format!("title: {}", lit(m.title.trim())));
        }
        if !m.author.trim().is_empty() {
            doc.push(format!("author: ({},)", lit(m.author.trim())));
        }
        let keywords: Vec<String> = m
            .keywords
            .split([',', ';'])
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .map(lit)
            .collect();
        if !keywords.is_empty() {
            doc.push(format!("keywords: ({},)", keywords.join(", ")));
        }
        if !doc.is_empty() {
            let _ = writeln!(self.out, "#set document({})", doc.join(", "));
        }
        let fonts: Vec<String> = FONTS.iter().map(|f| lit(f)).collect();
        let _ = writeln!(
            self.out,
            "#set page({}, numbering: \"1\")",
            if self.is_book { BOOK_PAGE } else { PAGE }
        );
        let _ = write!(
            self.out,
            "#set text(font: ({}), size: 11pt",
            fonts.join(", ")
        );
        // A language code sets hyphenation and quotes; only letters are passed on.
        if let Some(l) = lang
            .and_then(|l| l.split('-').next())
            .filter(|l| (2..=3).contains(&l.len()) && l.chars().all(|c| c.is_ascii_lowercase()))
        {
            let _ = write!(self.out, ", lang: {}", lit(l));
        }
        self.out.push_str(")\n");
        self.out.push_str("#set par(justify: true)\n");
        if self.is_book {
            self.out.push_str(BOOK_RULES);
        }
        let _ = writeln!(
            self.out,
            "#show link: it => underline(text(fill: {LINK}, it))"
        );
        // Quotes with a bar on the left, as in the editor.
        self.out.push_str(
            "#show quote.where(block: true): it => block(inset: (left: 0.9em, y: 0.2em), stroke: (left: 2pt + luma(180)), it.body)\n",
        );
        self.out.push_str("#show raw: set text(font: (\"DejaVu Sans Mono\", \"Liberation Mono\", \"Noto Sans Mono\", \"Menlo\", \"Consolas\"))\n\n");
        if !self.formulas.is_empty() {
            self.out.push_str(&math::typst_fonts());
        }
        self.blocks(&flow.blocks);
        std::mem::take(&mut self.out)
    }

    fn blocks(&mut self, blocks: &[FBlock]) {
        let mut code: Vec<String> = Vec::new();
        let mut in_list = false;
        for b in blocks {
            if let FBlock::Para(p) = b
                && p.kind == Kind::Code
            {
                code.push(self.plain(&p.inlines));
                continue;
            }
            if !code.is_empty() {
                let _ = writeln!(self.out, "#raw(block: true, {})\n", lit(&code.join("\n")));
                code.clear();
            }
            let is_item = matches!(b, FBlock::Para(p) if p.list.is_some());
            if in_list && !is_item {
                self.out.push('\n');
            }
            in_list = is_item;
            match b {
                FBlock::Para(p) => self.para(p),
                FBlock::Table(t) => self.table(t),
            }
        }
        if !code.is_empty() {
            let _ = writeln!(self.out, "#raw(block: true, {})\n", lit(&code.join("\n")));
        }
    }

    fn para(&mut self, p: &Para) {
        let body = self.inlines(&p.inlines);
        if let Some(list) = &p.list {
            let indent = "  ".repeat(usize::from(list.level));
            let marker = if list.ordered { '+' } else { '-' };
            // `#[…]` keeps the item one line whatever it holds.
            let _ = writeln!(self.out, "{indent}{marker} #[{body}]");
            return;
        }
        match p.kind {
            Kind::Rule => {
                self.out
                    .push_str("#line(length: 100%, stroke: 0.5pt + gray)\n\n");
            }
            Kind::Heading(n) => {
                let _ = writeln!(self.out, "#heading(level: {})[{body}]\n", n.clamp(1, 6));
            }
            Kind::Title => {
                let _ = writeln!(
                    self.out,
                    "#align(center, text(size: 1.8em, weight: \"bold\")[{body}])\n"
                );
            }
            Kind::Quote => {
                let _ = writeln!(self.out, "#quote(block: true)[{body}]\n");
            }
            Kind::Normal | Kind::Code => {
                let align = match p.align {
                    Some(Align::Center) => Some("center"),
                    Some(Align::Right) => Some("right"),
                    _ => None,
                };
                // A figure and its caption, or a caption and its table, on the same page.
                let sticky = if p.keep_next { ", sticky: true" } else { "" };
                if crate::book::is_scene_break(p) {
                    let _ = writeln!(
                        self.out,
                        "#block(width: 100%, above: 1.8em, below: 1.8em, sticky: true, align(center)[{body}])\n"
                    );
                } else if let Some(align) = align {
                    let _ = writeln!(
                        self.out,
                        "#block(width: 100%{sticky}, align({align})[{body}])\n"
                    );
                } else if p.keep_next {
                    let _ = writeln!(self.out, "#block(width: 100%{sticky})[{body}]\n");
                } else if self.is_book && !body.is_empty() && !crate::book::is_text(p) {
                    // A picture or a formula alone: not a paragraph, which would be indented.
                    let _ = writeln!(self.out, "#block(width: 100%)[{body}]\n");
                } else if !body.is_empty() {
                    let _ = writeln!(self.out, "#[{body}]\n");
                }
            }
        }
    }

    /// The plain text of inlines (for code).
    fn plain(&self, inlines: &[Inline]) -> String {
        inlines
            .iter()
            .filter_map(|i| match i {
                Inline::Text(t, _) => Some(t.as_str()),
                _ => None,
            })
            .collect()
    }

    fn inlines(&mut self, inlines: &[Inline]) -> String {
        let mut out = String::new();
        for i in inlines {
            match i {
                Inline::Text(t, fmt) => out.push_str(&styled(t, fmt)),
                Inline::Ruby { base, fmt, .. } => out.push_str(&styled(base, fmt)),
                Inline::Control { text, fmt, .. } => out.push_str(&styled(text, fmt)),
                Inline::Field { result, .. } => out.push_str(&styled(result, &Fmt::default())),
                Inline::Equation { linear, .. } => {
                    out.push_str(&math::typst(linear, self.formulas));
                }
                Inline::Image(img) => {
                    let name = format!("/image-{}.{}", self.files.len(), img.ext);
                    self.files
                        .push((name.clone(), Bytes::new(img.data.as_ref().clone())));
                    let width = if img.w > 0.0 && img.w < 450.0 {
                        format!("{:.1}pt", img.w)
                    } else {
                        "100%".to_owned()
                    };
                    let _ = write!(
                        out,
                        "#box(image({}, width: {width}, alt: {}))",
                        lit(&name),
                        lit(&img.alt)
                    );
                }
                Inline::Note { blocks, .. } => {
                    let body: Vec<String> = blocks
                        .iter()
                        .filter_map(|b| match b {
                            FBlock::Para(p) => Some(self.inlines(&p.inlines)),
                            FBlock::Table(_) => None,
                        })
                        .collect();
                    // A blank line between paragraphs: a paragraph break in typst markup.
                    let _ = write!(out, "#footnote[{}]", body.join("\n\n"));
                }
                _ => {}
            }
        }
        out
    }

    fn table(&mut self, t: &FTable) {
        let cols = t.rows.first().map_or(0, |r| {
            r.iter().map(|c| c.colspan.max(1) as usize).sum::<usize>()
        });
        if cols == 0 {
            return;
        }
        let _ = writeln!(self.out, "#table(columns: {cols}, align: left,");
        let is_header = |row: &&Vec<Cell>| row.iter().any(|c| c.header);
        let header = t.rows.iter().take_while(is_header).count();
        let (head, body) = t.rows.split_at(header);
        let mut cells = |rows: &[Vec<Cell>]| -> Vec<String> {
            let shown = rows.iter().flatten().filter(|c| !c.covered);
            shown.map(|c| self.cell(c)).collect()
        };
        let (head, body) = (cells(head), cells(body));
        if !head.is_empty() {
            let _ = writeln!(self.out, "  table.header({}),", head.join(", "));
        }
        for c in body {
            let _ = writeln!(self.out, "  {c},");
        }
        self.out.push_str(")\n\n");
    }

    fn cell(&mut self, c: &Cell) -> String {
        let parts: Vec<String> = c
            .blocks
            .iter()
            .filter_map(|b| match b {
                FBlock::Para(p) => Some(self.inlines(&p.inlines)),
                FBlock::Table(_) => None,
            })
            .collect();
        let body = parts.join(" #parbreak() ");
        let mut args = Vec::new();
        if c.colspan > 1 {
            args.push(format!("colspan: {}", c.colspan));
        }
        if c.rowspan > 1 {
            args.push(format!("rowspan: {}", c.rowspan));
        }
        match crate::flow::alignment(c) {
            Some(Align::Center) => args.push("align: center".to_owned()),
            Some(Align::Right) => args.push("align: right".to_owned()),
            _ => {}
        }
        let body = if c.header {
            format!("#strong[{body}]")
        } else {
            body
        };
        if args.is_empty() {
            format!("[{body}]")
        } else {
            format!("table.cell({})[{body}]", args.join(", "))
        }
    }
}

/// A run of text with its formatting, as typst function calls around a string literal.
fn styled(text: &str, f: &Fmt) -> String {
    if text.is_empty() {
        return String::new();
    }
    if f.code {
        return format!("#raw({})", lit(text));
    }
    // Line breaks inside a paragraph.
    let mut s = text
        .split('\n')
        .map(|part| {
            if part.is_empty() {
                String::new()
            } else {
                format!("#{}", lit(part))
            }
        })
        .collect::<Vec<_>>()
        .join("#linebreak()");
    let wrap = |s: String, f: &str| format!("#{f}[{s}]");
    if f.background.is_some() {
        s = wrap(s, &format!("highlight(fill: {HIGHLIGHT})"));
    }
    if f.strike {
        s = wrap(s, "strike");
    }
    if f.underline && f.link.is_none() {
        s = wrap(s, "underline");
    }
    if f.sup {
        s = wrap(s, "super");
    }
    if f.sub {
        s = wrap(s, "sub");
    }
    if f.italic {
        s = wrap(s, "emph");
    }
    if f.bold {
        s = wrap(s, "strong");
    }
    if let Some(url) = &f.link {
        s = wrap(s, &format!("link({})", lit(url)));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use typst::layout::{Frame, FrameItem};

    fn para(text: &str) -> FBlock {
        let mut p = Para::default();
        p.push_text(text, &Fmt::default());
        FBlock::Para(p)
    }

    /// Typst code in a document is text: if it ran, the page would be tiny (many pages) or reading the
    /// file would fail the compile.
    #[test]
    fn typst_code_in_a_document_is_printed_not_run() -> Result<(), Error> {
        let flow = Flow {
            blocks: vec![
                para("#set page(height: 1cm)"),
                para("#read(\"/etc/passwd\")"),
                para("#import \"@preview/cetz:0.3.0\""),
                para("] #pagebreak() ["),
            ],
            ..Flow::default()
        };
        let doc = typeset(&flow, &[], None, false)?;
        assert_eq!(doc.pages().len(), 1);
        Ok(())
    }

    #[test]
    fn text_is_always_a_string_literal() {
        let s = styled(
            "#set page(width: 1pt) \"quoted\" \\ [x] *y*",
            &Fmt::default(),
        );
        assert_eq!(s, "#\"#set page(width: 1pt) \\\"quoted\\\" \\\\ [x] *y*\"");
    }

    /// The page each text is first on.
    fn page_of(doc: &PagedDocument, text: &str) -> Option<usize> {
        fn holds(frame: &Frame, text: &str) -> bool {
            frame.items().any(|(_, item)| match item {
                FrameItem::Group(g) => holds(&g.frame, text),
                FrameItem::Text(t) => t.text.contains(text),
                _ => false,
            })
        }
        doc.pages().iter().position(|p| holds(&p.frame, text))
    }

    #[test]
    fn a_table_starts_on_the_page_of_its_caption() -> Result<(), Error> {
        let cell = |text: &str, header| Cell {
            blocks: vec![para(text)],
            header,
            ..Cell::default()
        };
        let mut caption = Para {
            align: Some(Align::Left),
            keep_next: true,
            ..Para::default()
        };
        caption.push_text("Caption", &Fmt::default());
        let mut pages = Vec::new();
        for before in 20..45 {
            let mut blocks: Vec<FBlock> = (0..before).map(|_| para("line")).collect();
            blocks.push(FBlock::Para(caption.clone()));
            blocks.push(FBlock::Table(FTable {
                rows: (0..5)
                    .map(|r| vec![cell(if r == 0 { "Head" } else { "Row" }, r == 0)])
                    .collect(),
                ..FTable::default()
            }));
            let flow = Flow {
                blocks,
                ..Flow::default()
            };
            let doc = typeset(&flow, &[], None, false)?;
            let at = page_of(&doc, "Caption");
            assert!(at.is_some());
            assert_eq!(at, page_of(&doc, "Row"), "after {before} lines");
            pages.push(at);
        }
        // The end of the page was in between.
        assert_ne!(pages.first(), pages.last());
        Ok(())
    }
}
