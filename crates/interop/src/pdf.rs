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
use crate::layout::{DEPTH, Layout, Look, PLAIN};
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
    layout: &Layout,
) -> Result<Vec<u8>, Error> {
    let doc = typeset(flow, formulas, lang, layout)?;
    typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default())
        .map_err(|errors| Error::Write(first_message(&errors)))
}

/// Lays the flow out in pages.
fn typeset(
    flow: &Flow,
    formulas: &[Formula],
    lang: Option<&str>,
    layout: &Layout,
) -> Result<PagedDocument, Error> {
    let mut w = Writer {
        out: String::new(),
        files: Vec::new(),
        formulas,
        layout,
        is_listed: false,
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

/// Lines an inch and a half apart from the next but one: a line is 24 points, whatever the typeface.
const MANUSCRIPT_RULES: &str =
    "#set text(size: 12pt, top-edge: 0.8em, bottom-edge: -0.2em, hyphenate: false)
#set par(first-line-indent: 1.27cm, justify: false, leading: 1em, spacing: 1em)
#show heading: set text(size: 12pt)
#show heading.where(level: 1): it => { pagebreak(weak: true); v(6cm); align(center, it); v(1cm) }
";
/// The faces of a manuscript, or others of the same widths.
const PLAIN_FONTS: &[&str] = &[PLAIN, "Liberation Serif", "Tinos", "Nimbus Roman", "Times"];

struct Writer<'a> {
    out: String,
    /// Images, as files of the world.
    files: Vec<(String, Bytes)>,
    formulas: &'a [Formula],
    layout: &'a Layout,
    /// Writing a heading that the contents list.
    is_listed: bool,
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
        let is_manuscript = self.layout.look == Look::Manuscript;
        let faces = PLAIN_FONTS.iter().filter(|_| is_manuscript).chain(FONTS);
        let fonts: Vec<String> = faces.map(|f| lit(f)).collect();
        let page = if self.layout.look == Look::Book {
            BOOK_PAGE
        } else {
            PAGE
        };
        let _ = write!(self.out, "#set page({page}");
        if is_manuscript {
            let named = Some(&self.layout.running).filter(|r| !r.is_empty());
            let named = named.map_or_else(String::new, |r| format!("#{}", lit(&format!("{r} / "))));
            // Not on the first page when it says the same.
            let from = if self.layout.front.is_some() { 1 } else { 0 };
            let _ = writeln!(
                self.out,
                ", header: context if counter(page).get().first() > {from} {{ align(right)[{named}#counter(page).display()] }})"
            );
        } else {
            self.out.push_str(", numbering: \"1\")\n");
        }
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
        match self.layout.look {
            Look::Report => {}
            Look::Book => self.out.push_str(BOOK_RULES),
            Look::Manuscript => self.out.push_str(MANUSCRIPT_RULES),
        }
        let _ = writeln!(
            self.out,
            "#show link: it => if type(it.dest) == str {{ underline(text(fill: {LINK}, it)) }} else {{ it }}"
        );
        // Quotes with a bar on the left, as in the editor.
        self.out.push_str(
            "#show quote.where(block: true): it => block(inset: (left: 0.9em, y: 0.2em), stroke: (left: 2pt + luma(180)), it.body)\n",
        );
        self.out.push_str("#show raw: set text(font: (\"DejaVu Sans Mono\", \"Liberation Mono\", \"Noto Sans Mono\", \"Menlo\", \"Consolas\"))\n\n");
        if !self.formulas.is_empty() {
            self.out.push_str(&math::typst_fonts());
        }
        self.front();
        self.blocks(&flow.blocks);
        std::mem::take(&mut self.out)
    }

    /// The title page and the contents of a book, or the top of a manuscript.
    fn front(&mut self) {
        let set = |size: &str, text: &str| match text {
            "" => String::new(),
            t => format!(
                "#block(above: 1.4em, below: 1.4em, text({size})[#{}])",
                lit(t)
            ),
        };
        if let Some(f) = &self.layout.front {
            if self.layout.look == Look::Manuscript {
                let sender: Vec<String> =
                    f.sender().iter().map(|l| format!("#{}", lit(l))).collect();
                let _ = writeln!(
                    self.out,
                    "#[#set par(leading: 0.2em)\n#grid(columns: (1fr, auto), [{}], [#{}])]\n#v(6cm)\n#align(center)[{}{}{}]\n#v(1cm)\n",
                    sender.join("#linebreak()"),
                    lit(&f.length),
                    set("weight: \"bold\"", &f.title),
                    set("", &f.subtitle),
                    set("", &f.author)
                );
            } else {
                let _ = writeln!(
                    self.out,
                    "#page(numbering: none)[#set par(justify: false)\n#set text(hyphenate: false)\n#v(1fr)\n#align(center)[{}{}#v(1cm){}]\n#v(2fr)]\n",
                    set("size: 2.4em, weight: \"bold\"", &f.title),
                    set("size: 1.4em", &f.subtitle),
                    set("size: 1.4em", &f.author)
                );
            }
        }
        if let Some(name) = self.layout.contents {
            // The notes of headings are not in the contents, where they would be counted twice.
            self.out.push_str(
                "#let listing = state(\"listing\", false)\n#show outline: it => { listing.update(true); it; listing.update(false) }\n",
            );
            let _ = writeln!(
                self.out,
                "#outline(title: [#{}], depth: {DEPTH})\n#pagebreak(weak: true)\n",
                lit(name)
            );
        }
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
        self.is_listed = self.layout.contents.is_some() && matches!(p.kind, Kind::Heading(_));
        let body = self.inlines(&p.inlines);
        self.is_listed = false;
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
                } else if !self.layout.is_report() && !body.is_empty() && !crate::book::is_text(p) {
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
                    let note = format!("#footnote[{}]", body.join("\n\n"));
                    if self.is_listed {
                        let _ = write!(out, "#context if not listing.get() [{note}]");
                    } else {
                        out.push_str(&note);
                    }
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
        let doc = typeset(&flow, &[], None, &Layout::default())?;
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
    fn a_heading_in_the_contents_leaves_its_note_on_its_own_page() -> Result<(), Error> {
        let md =
            "---\ntitle: T\nlayout: book\ntoc: true\n---\n\n# One[^1]\n\nText.\n\n[^1]: Remark.\n";
        let doc = feuillet_md::read(md);
        let layout = Layout::of(&doc, None).map_err(Error::Write)?;
        let flow = crate::flow::build(&doc, &|_| None).flow;
        let doc = typeset(&flow, &[], None, &layout)?;
        assert!(page_of(&doc, "Contents") < page_of(&doc, "Text."));
        assert_eq!(page_of(&doc, "Remark."), page_of(&doc, "Text."));
        Ok(())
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
            let doc = typeset(&flow, &[], None, &Layout::default())?;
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
