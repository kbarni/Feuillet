//! EPUB export (design §2.5): the flow as EPUB 3 content documents, packaged by craft-epub.
//!
//! A new chapter starts at each level-1 heading, and the table of contents lists the headings down to
//! level 3. Pictures are files of the book, footnotes are EPUB footnotes (`epub:type="footnote"`) at the
//! end of their chapter, and a small style sheet keeps the look plain so reading systems can apply
//! their own.

use std::fmt::Write as _;

use craft_epub::{Book, Metadata, Nav, NavItem, Resource};
use craft_flow::{FBlock, FTable, Flow, Fmt, Inline, Kind, Para};
use craft_wordmodel::Align;

use crate::Error;
use crate::layout::{Layout, Look};

const CSS: &str = "body { font-family: serif; line-height: 1.4; }
h1, h2, h3, h4, h5, h6 { font-family: sans-serif; line-height: 1.2; }
p.center { text-align: center; text-indent: 0; }
p.right { text-align: right; text-indent: 0; }
img { max-width: 100%; }
blockquote { margin: 0.5em 1.5em; padding-left: 0.8em; border-left: 2px solid #b4b4b4; }
pre { white-space: pre-wrap; font-size: 0.9em; }
code { font-family: monospace; }
table { border-collapse: collapse; margin: 0.5em 0; }
td, th { border: 1px solid #999; padding: 0.2em 0.5em; vertical-align: top; }
span.u { text-decoration: underline; }
aside.footnote { font-size: 0.9em; }
";

/// Added for a book: `p.first` is a paragraph after anything that isn't one of the text.
const BOOK_CSS: &str = "p { margin: 0; text-indent: 1.4em; text-align: justify; hyphens: auto; -webkit-hyphens: auto; }
p.first, blockquote p, aside.footnote p { text-indent: 0; }
p.center, p.right { margin: 1em 0; hyphens: none; -webkit-hyphens: none; }
p.center { text-align: center; }
p.right { text-align: right; }
p.scene { margin: 1.2em 0; text-indent: 0; text-align: center; page-break-after: avoid; break-after: avoid; }
h1 { margin: 3em 0 2em; text-align: center; }
";

/// Added for a manuscript, after the style of a book.
const MANUSCRIPT_CSS: &str = "body { line-height: 2; }
p { text-align: left; hyphens: none; -webkit-hyphens: none; }
h1, h2, h3, h4, h5, h6 { font-family: serif; font-size: 1em; text-align: center; }
";

/// The first pages of a book or a manuscript.
const FRONT_CSS: &str = "div.title-page { margin: 4em 0; text-align: center; }
div.title-page h1 { margin: 0 0 0.5em; }
div.title-page p { margin: 0.5em 0; text-indent: 0; text-align: center; }
div.contents p, div.contact p { text-indent: 0; text-align: left; }
div.contents p.level2 { margin-left: 1.5em; }
div.contact { line-height: 1.2; }
";

/// Writes the flow as an EPUB. `modified` is the book's modification time (`CCYY-MM-DDThh:mm:ss`).
pub fn epub(
    flow: &Flow,
    lang: Option<&str>,
    modified: &str,
    layout: &Layout,
) -> Result<Vec<u8>, Error> {
    let lang = lang.unwrap_or("und");
    let title = book_title(flow);
    let mut w = Writer {
        is_book: !layout.is_report(),
        ..Writer::default()
    };
    let title_page = layout.title_html();
    if layout.look == Look::Manuscript {
        // Its text goes on under the title.
        w.out = title_page;
    } else if !title_page.is_empty() {
        w.done.push(title_page);
    }
    // The addresses in it are known once the chapters are written.
    let contents = layout.contents.map(|_| {
        w.done.push(String::new());
        w.done.len() - 1
    });
    w.chapters(&flow.blocks);
    if let Some(at) = contents {
        let items = w.toc.iter();
        w.done[at] =
            layout.contents_html(items.map(|i| (i.level, i.label.as_str(), i.href.as_str())));
        if w.done[at].is_empty() {
            // No heading: an empty page is better than another numbering of the files.
            w.done[at].push_str("<p></p>\n");
        }
    }

    let css = format!(
        "{CSS}{}",
        match layout.look {
            Look::Report => String::new(),
            Look::Book => format!("{BOOK_CSS}{FRONT_CSS}"),
            Look::Manuscript => format!("{BOOK_CSS}{MANUSCRIPT_CSS}{FRONT_CSS}"),
        }
    );
    let mut resources = vec![Resource::new(
        "css",
        "style.css",
        "text/css",
        css.as_bytes(),
    )];
    let mut spine = Vec::new();
    for (i, body) in w.done.iter().enumerate() {
        let id = format!("ch{}", i + 1);
        let page = craft_epub::xhtml(
            lang,
            &title,
            "<link rel=\"stylesheet\" type=\"text/css\" href=\"style.css\"/>",
            "",
            body,
        );
        // The package must say which pages hold MathML.
        let properties = if body.contains("<math ") {
            "mathml"
        } else {
            ""
        };
        resources.push(
            Resource::new(
                id.clone(),
                format!("{id}.xhtml"),
                "application/xhtml+xml",
                page.into_bytes(),
            )
            .with_properties(properties),
        );
        spine.push(id);
    }
    for (i, (path, ext, data)) in w.images.iter().enumerate() {
        resources.push(
            Resource::new(
                format!("img{}", i + 1),
                path.clone(),
                craft_flow::mime_of(ext),
                data.as_slice(),
            )
            .stored(),
        );
    }
    let m = &flow.meta;
    let seed = format!("{}\u{0}{}", title, m.author);
    let book = Book {
        metadata: Metadata {
            identifier: craft_epub::urn_uuid(&seed),
            title: title.clone(),
            language: lang.to_owned(),
            creators: vec![m.author.trim().to_owned()],
            subjects: m
                .keywords
                .split([',', ';'])
                .map(|k| k.trim().to_owned())
                .filter(|k| !k.is_empty())
                .collect(),
            description: Some(m.description.trim().to_owned()).filter(|d| !d.is_empty()),
            modified: modified.to_owned(),
            generator: Some("Feuillet".to_owned()),
        },
        resources,
        spine,
        nav: Nav {
            heading: craft_epub::contents_title(lang).to_owned(),
            items: w.toc,
            ..Nav::default()
        },
        ncx: true,
        ..Book::default()
    };
    craft_epub::write(&book).map_err(|e| Error::Write(e.to_string()))
}

/// The title from the properties, else the first heading, else the first text.
fn book_title(flow: &Flow) -> String {
    if !flow.meta.title.trim().is_empty() {
        return flow.meta.title.trim().to_owned();
    }
    let text = |p: &Para| plain(&p.inlines);
    let paras = flow.blocks.iter().filter_map(|b| match b {
        FBlock::Para(p) => Some(p),
        FBlock::Table(_) => None,
    });
    paras
        .clone()
        .find(|p| matches!(p.kind, Kind::Heading(_) | Kind::Title) && !text(p).trim().is_empty())
        .or_else(|| paras.clone().find(|p| !text(p).trim().is_empty()))
        .map_or_else(|| "Document".to_owned(), |p| text(p).trim().to_owned())
}

fn plain(inlines: &[Inline]) -> String {
    inlines
        .iter()
        .filter_map(|i| match i {
            Inline::Text(t, _) => Some(t.as_str()),
            _ => None,
        })
        .collect()
}

/// Text as XML character data: escaped, without the control characters XML forbids.
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

#[derive(Default)]
struct Writer {
    is_book: bool,
    /// Finished chapters' bodies.
    done: Vec<String>,
    /// The chapter being written.
    out: String,
    /// Its footnotes, written at its end.
    /// The chapter's notes: number, and the XHTML of each paragraph.
    notes: Vec<(usize, Vec<String>)>,
    note_count: usize,
    heading_count: usize,
    toc: Vec<NavItem>,
    /// Pictures: path in the book, extension, bytes.
    images: Vec<(String, String, std::sync::Arc<Vec<u8>>)>,
    /// Open lists: ordered, and whether an item is open in it.
    lists: Vec<(bool, bool)>,
}

impl Writer {
    fn chapters(&mut self, blocks: &[FBlock]) {
        let mut code: Vec<String> = Vec::new();
        for b in blocks {
            if let FBlock::Para(p) = b
                && p.kind == Kind::Code
            {
                code.push(plain(&p.inlines));
                continue;
            }
            self.flush_code(&mut code);
            if !matches!(b, FBlock::Para(p) if p.list.is_some()) {
                self.close_lists(0);
            }
            if let FBlock::Para(p) = b
                && p.kind == Kind::Heading(1)
                && !self.out.trim().is_empty()
            {
                self.end_chapter();
            }
            match b {
                FBlock::Para(p) => self.para(p),
                FBlock::Table(t) => self.table(t),
            }
        }
        self.flush_code(&mut code);
        self.close_lists(0);
        self.end_chapter();
        if self.done.is_empty() {
            self.done.push("<p></p>\n".to_owned());
        }
    }

    fn end_chapter(&mut self) {
        if !self.notes.is_empty() {
            self.out.push_str("<hr/>\n");
            for (n, body) in std::mem::take(&mut self.notes) {
                // The back link before the first paragraph.
                let mut paras = body.iter();
                let first = paras.next().map(String::as_str).unwrap_or("");
                let rest: String = paras.map(|p| format!("<p>{p}</p>")).collect();
                let _ = writeln!(
                    self.out,
                    "<aside class=\"footnote\" epub:type=\"footnote\" role=\"doc-footnote\" id=\"fn{n}\"><p><a href=\"#fnref{n}\">{n}.</a> {first}</p>{rest}</aside>"
                );
            }
        }
        if !self.out.trim().is_empty() {
            self.done.push(std::mem::take(&mut self.out));
        }
    }

    fn flush_code(&mut self, code: &mut Vec<String>) {
        if code.is_empty() {
            return;
        }
        self.close_lists(0);
        let _ = writeln!(
            self.out,
            "<pre><code>{}</code></pre>",
            esc(&code.join("\n"))
        );
        code.clear();
    }

    /// Closes lists until `keep` are open.
    fn close_lists(&mut self, keep: usize) {
        while self.lists.len() > keep {
            if let Some((ordered, item_open)) = self.lists.pop() {
                if item_open {
                    self.out.push_str("</li>");
                }
                self.out
                    .push_str(if ordered { "</ol>\n" } else { "</ul>\n" });
            }
        }
    }

    fn para(&mut self, p: &Para) {
        let body = self.inlines(&p.inlines);
        if let Some(list) = &p.list {
            let level = usize::from(list.level);
            self.close_lists(level + 1);
            // The same level in the other kind of list: a new list.
            if self.lists.len() == level + 1 && self.lists[level].0 != list.ordered {
                self.close_lists(level);
            }
            while self.lists.len() < level + 1 {
                // A list nested in an item goes inside it.
                if let Some(parent) = self.lists.last_mut()
                    && !parent.1
                {
                    self.out.push_str("<li>");
                    parent.1 = true;
                }
                self.out
                    .push_str(if list.ordered { "<ol>" } else { "<ul>" });
                self.lists.push((list.ordered, false));
            }
            if let Some(top) = self.lists.last_mut() {
                if top.1 {
                    self.out.push_str("</li>\n");
                }
                top.1 = true;
            }
            let _ = write!(self.out, "<li>{body}");
            return;
        }
        match p.kind {
            Kind::Rule => self.out.push_str("<hr/>\n"),
            Kind::Heading(_) | Kind::Title if !body.is_empty() || p.kind != Kind::Title => {
                let n = if let Kind::Heading(n) = p.kind {
                    n.clamp(1, 6)
                } else {
                    1
                };
                self.heading_count += 1;
                let id = format!("h{}", self.heading_count);
                if n <= 3 {
                    self.toc.push(NavItem {
                        href: format!("ch{}.xhtml#{id}", self.done.len() + 1),
                        label: plain(&p.inlines).trim().to_owned(),
                        level: n,
                    });
                }
                let _ = writeln!(self.out, "<h{n} id=\"{id}\">{body}</h{n}>");
            }
            Kind::Quote => {
                let _ = writeln!(self.out, "<blockquote><p>{body}</p></blockquote>");
            }
            _ if crate::book::is_scene_break(p) => {
                let _ = writeln!(self.out, "<p class=\"scene\">{body}</p>");
            }
            _ if p.align == Some(Align::Center) => {
                let _ = writeln!(self.out, "<p class=\"center\">{body}</p>");
            }
            _ if p.align == Some(Align::Right) => {
                let _ = writeln!(self.out, "<p class=\"right\">{body}</p>");
            }
            _ if self.is_book && !body.is_empty() && !crate::book::is_indented(p) => {
                let _ = writeln!(self.out, "<p class=\"first\">{body}</p>");
            }
            _ if !body.is_empty() => {
                let _ = writeln!(self.out, "<p>{body}</p>");
            }
            _ => {}
        }
    }

    fn table(&mut self, t: &FTable) {
        self.out.push_str("<table>\n");
        for row in &t.rows {
            self.out.push_str("<tr>");
            for cell in row.iter().filter(|c| !c.covered) {
                let tag = if cell.header { "th" } else { "td" };
                let mut attrs = String::new();
                if cell.colspan > 1 {
                    let _ = write!(attrs, " colspan=\"{}\"", cell.colspan);
                }
                if cell.rowspan > 1 {
                    let _ = write!(attrs, " rowspan=\"{}\"", cell.rowspan);
                }
                match crate::flow::alignment(cell) {
                    Some(Align::Center) => attrs.push_str(" style=\"text-align: center\""),
                    Some(Align::Right) => attrs.push_str(" style=\"text-align: right\""),
                    _ => {}
                }
                let parts: Vec<String> = cell
                    .blocks
                    .iter()
                    .filter_map(|b| match b {
                        FBlock::Para(p) => Some(self.inlines(&p.inlines)),
                        FBlock::Table(_) => None,
                    })
                    .collect();
                let _ = write!(self.out, "<{tag}{attrs}>{}</{tag}>", parts.join("<br/>"));
            }
            self.out.push_str("</tr>\n");
        }
        self.out.push_str("</table>\n");
    }

    fn inlines(&mut self, inlines: &[Inline]) -> String {
        let mut out = String::new();
        for i in inlines {
            match i {
                Inline::Text(t, fmt) => out.push_str(&styled(t, fmt)),
                Inline::Ruby { base, fmt, .. } => out.push_str(&styled(base, fmt)),
                Inline::Control { text, fmt, .. } => out.push_str(&styled(text, fmt)),
                Inline::Field { result, .. } => out.push_str(&styled(result, &Fmt::default())),
                Inline::Equation { linear, display } => {
                    let mathml = craft_math::mathml::linear_to_mathml(linear, *display);
                    out.push_str(&mathml);
                }
                Inline::Image(img) => {
                    let path = format!("images/img{}.{}", self.images.len() + 1, img.ext);
                    self.images
                        .push((path.clone(), img.ext.clone(), img.data.clone()));
                    let _ = write!(
                        out,
                        "<img src=\"{path}\" alt=\"{}\" style=\"width: {:.1}pt\"/>",
                        esc(&img.alt),
                        img.w
                    );
                }
                Inline::Note { blocks, .. } => {
                    self.note_count += 1;
                    let n = self.note_count;
                    let body: Vec<String> = blocks
                        .iter()
                        .filter_map(|b| match b {
                            FBlock::Para(p) => Some(self.inlines(&p.inlines)),
                            FBlock::Table(_) => None,
                        })
                        .collect();
                    self.notes.push((n, body));
                    let _ = write!(
                        out,
                        "<sup><a epub:type=\"noteref\" role=\"doc-noteref\" id=\"fnref{n}\" href=\"#fn{n}\">{n}</a></sup>"
                    );
                }
                _ => {}
            }
        }
        out
    }
}

/// Formatted text as XHTML.
fn styled(text: &str, f: &Fmt) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut s = esc(text).replace('\n', "<br/>");
    let wrap = |s: String, open: &str, close: &str| format!("{open}{s}{close}");
    if f.code {
        s = wrap(s, "<code>", "</code>");
    }
    if f.background.is_some() {
        s = wrap(s, "<mark>", "</mark>");
    }
    if f.strike {
        s = wrap(s, "<s>", "</s>");
    }
    if f.underline && f.link.is_none() {
        s = wrap(s, "<span class=\"u\">", "</span>");
    }
    if f.sup {
        s = wrap(s, "<sup>", "</sup>");
    }
    if f.sub {
        s = wrap(s, "<sub>", "</sub>");
    }
    if f.italic {
        s = wrap(s, "<em>", "</em>");
    }
    if f.bold {
        s = wrap(s, "<strong>", "</strong>");
    }
    if let Some(url) = &f.link {
        s = format!("<a href=\"{}\">{s}</a>", esc(url));
    }
    s
}
