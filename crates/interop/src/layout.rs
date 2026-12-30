//! How a document's exports are laid out (`layout:` in the properties): as a report, as a book, or as the
//! manuscript publishers ask for. A book can have a title page and a table of contents; a manuscript starts
//! with its author, its length and its title. They are worked out here once, for all the formats.
//!
//! PDF, EPUB, web pages and LaTeX write these pages themselves. Word and OpenDocument get them as paragraphs
//! ([`Layout::add_front`]), and their styles, headers and page numbers from [`Layout::dress`].

use std::fmt::Write as _;
use std::sync::Arc;

use craft_flow::{FBlock, Flow, Fmt, Inline, Kind, Para};
use craft_wordmodel::para::{InlineObject, Paragraph};
use craft_wordmodel::props::{CharProps, LineSpacing, ParaProps, TabAlign, TabLeader, TabStop};
use craft_wordmodel::{Align, Block, Document as Word, PartKind};
use feuillet_core::count::count_document;
use feuillet_core::props::{self, Value};
use feuillet_core::{Document, props::BOOK, props::MANUSCRIPT};

use crate::book::{self, paragraph_style};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    #[default]
    Report,
    Book,
    /// Double spacing in one plain typeface, with the author, the title and the number on each page.
    Manuscript,
}

/// What the first page says.
#[derive(Clone, Debug, Default)]
pub struct Front {
    pub title: String,
    pub subtitle: String,
    pub author: String,
    /// Manuscript: who to write to, one line each.
    pub contact: Vec<String>,
    /// Manuscript: about how long the text is.
    pub length: String,
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub look: Look,
    pub front: Option<Front>,
    /// The heading of the table of contents, when there is one.
    pub contents: Option<&'static str>,
    /// Manuscript: the author and the title, before the number of each page.
    pub running: String,
}

/// The deepest headings in the contents: chapters and their parts.
pub const DEPTH: u8 = 2;

const TITLE: &str = "BookTitle";
const SUBTITLE: &str = "BookSubtitle";
const AUTHOR: &str = "BookAuthor";
const CONTACT: &str = "BookContact";

/// The faces of a manuscript, and its size.
pub const PLAIN: &str = "Times New Roman";
pub const PLAIN_SIZE: f32 = 12.0;

/// The text's width in Word and OpenDocument: A4 with margins of an inch.
const WIDTH: f32 = 595.3 - 144.0;

fn values(props: &[props::Property], key: &str) -> Vec<String> {
    let found = props.iter().find(|p| p.key == key).map(|p| &p.value);
    let all: Vec<&str> = match found {
        Some(Value::Text(t)) => t.lines().collect(),
        Some(Value::List(items)) => items.iter().map(String::as_str).collect(),
        _ => Vec::new(),
    };
    let all = all.into_iter().map(|l| l.trim().to_owned());
    all.filter(|l| !l.is_empty()).collect()
}

impl Layout {
    /// The layout the document asks for, or the name of one Feuillet doesn't have.
    pub fn of(doc: &Document, lang: Option<&str>) -> Result<Layout, String> {
        let fm = doc.front_matter.as_deref();
        let look = match props::layout(fm) {
            None => return Ok(Layout::default()),
            Some(name) => match name.as_str() {
                BOOK => Look::Book,
                MANUSCRIPT => Look::Manuscript,
                _ => return Err(name),
            },
        };
        let p = props::properties(fm);
        let line = |key: &str| values(&p, key).join(", ");
        let (title, author) = (line("title"), line("author"));
        let wanted = props::says(fm, props::TITLE_PAGE) != Some(false);
        let is_manuscript = look == Look::Manuscript;
        let front = (wanted && (is_manuscript || !title.is_empty())).then(|| Front {
            title: title.clone(),
            subtitle: line("subtitle"),
            author: author.clone(),
            contact: values(&p, "contact"),
            length: about(count_document(doc).words, lang),
        });
        let has_contents = look == Look::Book && props::says(fm, props::CONTENTS) == Some(true);
        let named = [author, title].into_iter().filter(|s| !s.is_empty());
        Ok(Layout {
            look,
            front,
            contents: has_contents.then(|| craft_epub::contents_title(lang.unwrap_or("en"))),
            running: named.collect::<Vec<_>>().join(" / "),
        })
    }

    pub fn is_report(&self) -> bool {
        self.look == Look::Report
    }

    /// Marks the paragraphs of the text (see [`book::mark`]). A first heading that only says the title again
    /// goes: the title page has it.
    pub fn mark(&self, flow: &mut Flow, format: crate::Format) {
        if self.is_report() {
            return;
        }
        if let (Some(front), Some(FBlock::Para(p))) = (&self.front, flow.blocks.first())
            && p.kind == Kind::Heading(1)
            && p.inlines.iter().all(|i| matches!(i, Inline::Text(..)))
            && plain(&p.inlines).trim() == front.title
            && !front.title.is_empty()
        {
            flow.blocks.remove(0);
        }
        book::mark(flow, format, self.look);
    }

    /// For Word, OpenDocument and web pages: gives the headings of the contents an address, and returns
    /// them (level, text, address).
    pub fn address_headings(&self, flow: &mut Flow) -> Vec<(u8, String, String)> {
        let mut out = Vec::new();
        if self.contents.is_none() {
            return out;
        }
        for b in &mut flow.blocks {
            let FBlock::Para(p) = b else { continue };
            let Kind::Heading(level @ 1..=DEPTH) = p.kind else {
                continue;
            };
            let text = plain(&p.inlines).replace('\n', " ").trim().to_owned();
            if text.is_empty() {
                continue;
            }
            let name = format!("_Toc{:08}", out.len() + 1);
            p.inlines.insert(0, Inline::Anchor(name.clone()));
            out.push((level, text, name));
        }
        out
    }

    /// Puts the first pages in the flow, for Word and OpenDocument.
    pub fn add_front(&self, flow: &mut Flow) {
        let headings = self.address_headings(flow);
        let mut pages: Vec<Para> = Vec::new();
        if let Some(f) = &self.front {
            let set = |style: &str, text: &str| {
                let mut p = Para::default();
                p.push_text(text, &Fmt::default());
                with_props(&mut p, style);
                p
            };
            if self.look == Look::Manuscript {
                for (i, l) in f.sender().iter().enumerate() {
                    let mut p = set(CONTACT, l);
                    if i == 0 {
                        p.push_text(&format!("\t{}", f.length), &Fmt::default());
                        with_tab(&mut p, TabLeader::None);
                    }
                    pages.push(p);
                }
            }
            let lines = [
                (TITLE, &f.title),
                (SUBTITLE, &f.subtitle),
                (AUTHOR, &f.author),
            ];
            let lines = lines.into_iter().filter(|(_, l)| !l.is_empty());
            pages.extend(lines.map(|(style, l)| set(style, l)));
        }
        if let Some(name) = self.contents.filter(|_| !headings.is_empty()) {
            let mut head = Para {
                page_break: !pages.is_empty(),
                ..Para::default()
            };
            head.push_text(name, &Fmt::default());
            head.inlines.push(field(
                &format!("TOC \\o \"1-{DEPTH}\" \\h \\z \\u"),
                "",
                &Fmt::default(),
            ));
            with_props(&mut head, "TOCHeading");
            pages.push(head);
            for (level, text, name) in headings {
                let link = Fmt {
                    link: Some(format!("#{name}").into()),
                    ..Fmt::default()
                };
                let mut p = Para::default();
                p.push_text(&format!("{text}\t"), &link);
                p.inlines
                    .push(field(&format!("PAGEREF {name} \\h"), "", &link));
                with_props(&mut p, &format!("TOC{level}"));
                with_tab(&mut p, TabLeader::Dot);
                pages.push(p);
            }
        }
        // A book's text starts a page of its own; a manuscript's goes on under its title.
        if self.look == Look::Book && !pages.is_empty() {
            match flow.blocks.first_mut() {
                Some(FBlock::Para(p)) => p.page_break = true,
                Some(FBlock::Table(_)) => pages.push(Para {
                    page_break: true,
                    ..Para::default()
                }),
                None => {}
            }
        }
        let pages = pages.into_iter().map(FBlock::Para);
        flow.blocks.splice(0..0, pages);
    }

    /// Gives a word-processor document the styles, the header and the page numbers of the layout.
    pub fn dress(&self, doc: &mut Word) {
        if self.is_report() {
            return;
        }
        book::dress(doc, self.look);
        let is_manuscript = self.look == Look::Manuscript;
        let centred = |before: f32, after: f32| ParaProps {
            align: Some(Align::Center),
            indent_first: Some(0.0),
            space_before: Some(before),
            space_after: Some(after),
            ..ParaProps::default()
        };
        let sized = |size: f32, bold: bool| CharProps {
            size: Some(size),
            bold: Some(bold),
            ..CharProps::default()
        };
        let front = if is_manuscript {
            [
                (TITLE, "Title Page Title", centred(190.0, 0.0), 12.0, true),
                (
                    SUBTITLE,
                    "Title Page Subtitle",
                    centred(0.0, 0.0),
                    12.0,
                    false,
                ),
                (AUTHOR, "Title Page Author", centred(0.0, 36.0), 12.0, false),
            ]
        } else {
            [
                (TITLE, "Title Page Title", centred(200.0, 12.0), 28.0, true),
                (
                    SUBTITLE,
                    "Title Page Subtitle",
                    centred(0.0, 12.0),
                    16.0,
                    false,
                ),
                (AUTHOR, "Title Page Author", centred(36.0, 0.0), 16.0, false),
            ]
        };
        let face = is_manuscript.then(|| PLAIN.to_owned());
        let styles = Arc::make_mut(&mut doc.styles);
        for (id, name, para, size, bold) in front {
            let mut s = paragraph_style(id, name, para);
            s.chr = sized(size, bold);
            s.chr.font = face.clone();
            styles.upsert(s);
        }
        if is_manuscript {
            let para = ParaProps {
                space_after: Some(0.0),
                line_spacing: Some(LineSpacing::Multiple(1.0)),
                ..ParaProps::default()
            };
            let mut s = paragraph_style(CONTACT, "Contact", para);
            s.chr.font = face.clone();
            styles.upsert(s);
        }
        for b in &mut doc.body {
            // Word works the page numbers out when it opens the file.
            if let Block::Para(p) = Arc::make_mut(b) {
                for o in &mut p.objects {
                    if let InlineObject::Field { instr, dirty, .. } = o
                        && instr.starts_with("TOC ")
                    {
                        *dirty = true;
                    }
                }
            }
        }
        let mut number = Paragraph::new();
        number.props.align = Some(if is_manuscript {
            Align::Right
        } else {
            Align::Center
        });
        number.props.indent_first = Some(0.0);
        number.props.space_after = Some(0.0);
        number.props.line_spacing = Some(LineSpacing::Multiple(1.0));
        let plain = CharProps {
            font: face,
            ..CharProps::default()
        };
        if is_manuscript && !self.running.is_empty() {
            number.push_text(&format!("{} / ", self.running), &plain);
        }
        let page = InlineObject::Field {
            instr: "PAGE".to_owned(),
            result: "1".to_owned(),
            locked: false,
            dirty: false,
            code: false,
            form: String::new(),
        };
        number.push_object(page, &plain);
        let (kind, blocks) = (
            if is_manuscript {
                PartKind::Header
            } else {
                PartKind::Footer
            },
            vec![Arc::new(Block::Para(number))],
        );
        let id = doc.add_part(kind, blocks);
        let section = &mut doc.last_section;
        if is_manuscript {
            section.headers.default = Some(id);
        } else {
            section.footers.default = Some(id);
        }
        // Neither the number nor the header on the first page.
        section.title_page = self.front.is_some();
    }

    /// The first pages of a web page, or the title page of an e-book, as XHTML; empty without one.
    pub fn title_html(&self) -> String {
        let Some(f) = &self.front else {
            return String::new();
        };
        let esc = craft_html::doc::esc;
        let mut out = String::new();
        if self.look == Look::Manuscript {
            let _ = writeln!(
                out,
                "<div class=\"contact\"><p>{}</p><p>{}</p></div>",
                f.sender()
                    .iter()
                    .map(|l| esc(l))
                    .collect::<Vec<_>>()
                    .join("<br/>"),
                esc(&f.length)
            );
        }
        out.push_str("<div class=\"title-page\">\n");
        for (open, text, close) in [
            ("<h1>", &f.title, "</h1>"),
            ("<p class=\"subtitle\">", &f.subtitle, "</p>"),
            ("<p class=\"author\">", &f.author, "</p>"),
        ] {
            if !text.is_empty() {
                let _ = writeln!(out, "{open}{}{close}", esc(text));
            }
        }
        out.push_str("</div>\n");
        out
    }

    /// The contents as XHTML: level, text and address of each heading.
    pub fn contents_html<'a>(
        &self,
        headings: impl IntoIterator<Item = (u8, &'a str, &'a str)>,
    ) -> String {
        let esc = craft_html::doc::esc;
        let mut lines = String::new();
        for (level, text, to) in headings {
            if level <= DEPTH && !text.is_empty() {
                let _ = writeln!(
                    lines,
                    "<p class=\"level{level}\"><a href=\"{}\">{}</a></p>",
                    esc(to),
                    esc(text)
                );
            }
        }
        match self.contents {
            Some(name) if !lines.is_empty() => {
                format!(
                    "<div class=\"contents\">\n<h1>{}</h1>\n{lines}</div>\n",
                    esc(name)
                )
            }
            _ => String::new(),
        }
    }
}

impl Front {
    /// Who a manuscript is from: the lines of `contact`, or the author.
    pub fn sender(&self) -> Vec<String> {
        if self.contact.is_empty() {
            // Even empty: the length goes on this line.
            return vec![self.author.clone()];
        }
        self.contact.clone()
    }
}

/// The text of a heading, without its footnotes; a formula as its source.
fn plain(inlines: &[Inline]) -> String {
    let texts = inlines.iter().filter_map(|i| match i {
        Inline::Text(t, _) => Some(t.as_str()),
        Inline::Equation { linear, .. } => Some(linear.as_str()),
        _ => None,
    });
    texts.collect()
}

fn field(instr: &str, result: &str, fmt: &Fmt) -> Inline {
    Inline::Field {
        instr: instr.to_owned(),
        result: result.to_owned(),
        fmt: fmt.clone(),
        locked: false,
    }
}

fn with_props(p: &mut Para, style: &str) {
    p.extra.get_or_insert_default().style = Some(style.to_owned());
}

/// A tab stop at the right margin.
fn with_tab(p: &mut Para, leader: TabLeader) {
    p.extra.get_or_insert_default().tabs = Some(vec![TabStop {
        pos: WIDTH,
        align: TabAlign::Right,
        leader,
    }]);
}

/// How long a text is, as publishers are told it: rounded, in the document's language.
fn about(words: usize, lang: Option<&str>) -> String {
    let step = match words {
        0..100 => 1,
        100..10_000 => 100,
        _ => 1000,
    };
    let n = (words + step / 2) / step * step;
    let lang = lang.unwrap_or("en");
    let (before, after, group) = match lang.split(['-', '_']).next().unwrap_or("en") {
        "fr" => ("Environ", "mots", "\u{202f}"),
        "de" => ("Etwa", "Wörter", "."),
        "es" => ("Unas", "palabras", "."),
        "it" => ("Circa", "parole", "."),
        "nl" => ("Ongeveer", "woorden", "."),
        "pt" => ("Cerca de", "palavras", "."),
        _ => ("About", "words", ","),
    };
    let n = if n >= 1000 {
        format!("{}{group}{:03}", n / 1000, n % 1000)
    } else {
        n.to_string()
    };
    format!("{before} {n} {after}")
}

#[cfg(test)]
mod tests {
    use super::about;

    #[test]
    fn a_length_is_rounded_and_in_the_documents_language() {
        assert_eq!(about(42, None), "About 42 words");
        assert_eq!(about(4_349, Some("en_GB")), "About 4,300 words");
        assert_eq!(about(84_600, Some("de")), "Etwa 85.000 Wörter");
        assert_eq!(about(999, Some("fr")), "Environ 1\u{202f}000 mots");
    }
}
