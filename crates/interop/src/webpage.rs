//! What a web page needs before and after craft reads it: formulas are read as LaTeX (from their source
//! when the page gives it, as Wikipedia, KaTeX and Pandoc do), copies of a formula meant for the eye only
//! are left out, and pictures that aren't in the page itself keep where they come from.
//!
//! craft's reader takes only pictures it can decode. Every other one is given to it as a stand-in, a bitmap
//! header with a number after it, which [`Found::of`] recognises in the flow.

use std::cell::RefCell;
use std::sync::Arc;

use craft_flow::Flow;

use crate::Pictures;
use crate::equations::{self, Equations};

/// The header of a 100×100 bitmap, so that a page's own sizes can be told from this one.
const STAND_IN: [u8; 54] = [
    b'B', b'M', 0x66, 0x75, 0, 0, 0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0, 100, 0, 0, 0, 100, 0, 0, 0,
    1, 0, 24, 0, 0, 0, 0, 0, 0x30, 0x75, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

/// Where a picture of a page comes from.
#[derive(Debug)]
pub enum Source {
    /// Its address on the web: the document shows it from there.
    Web(String),
    /// A file next to the page: its extension and its bytes.
    File(String, Vec<u8>),
}

/// What an import sets aside while the file becomes a flow.
#[derive(Debug, Default)]
pub struct Found {
    pub equations: Equations,
    pub pictures: Vec<Source>,
}

impl Found {
    /// The source of a picture craft was given a stand-in for.
    pub fn of(&self, data: &[u8]) -> Option<&Source> {
        let n = data.strip_prefix(&STAND_IN)?;
        self.pictures
            .get(std::str::from_utf8(n).ok()?.parse::<usize>().ok()?)
    }
}

/// Reads a page. Also gives the number of pictures it has that couldn't be read.
pub fn read(html: &str, files: &dyn Pictures) -> (Flow, Found, usize) {
    let (html, equations) = prepare(html);
    let pictures = RefCell::new(Vec::new());
    let tried = RefCell::new(0usize);
    let load = |src: &str| {
        *tried.borrow_mut() += 1;
        let source = source_of(src, files)?;
        let mut all = pictures.borrow_mut();
        let mut data = STAND_IN.to_vec();
        data.extend_from_slice(all.len().to_string().as_bytes());
        all.push(source);
        Some(Arc::new(data))
    };
    let flow = craft_html::doc::parse_with(&html, &load);
    let lower = html.to_ascii_lowercase();
    // Those in the page itself craft reads alone; what it can't decode it leaves out.
    let inside = lower
        .matches("<img")
        .count()
        .saturating_sub(*tried.borrow());
    let missing = *tried.borrow() - pictures.borrow().len();
    let decoded = count(&flow).saturating_sub(pictures.borrow().len());
    let lost = missing + inside.saturating_sub(decoded);
    let pictures = pictures.into_inner();
    (
        flow,
        Found {
            equations,
            pictures,
        },
        lost,
    )
}

fn count(flow: &Flow) -> usize {
    fn walk(blocks: &[craft_flow::FBlock]) -> usize {
        let of = |b: &craft_flow::FBlock| match b {
            craft_flow::FBlock::Para(p) => p
                .inlines
                .iter()
                .filter(|i| matches!(i, craft_flow::Inline::Image(_)))
                .count(),
            craft_flow::FBlock::Table(t) => t.rows.iter().flatten().map(|c| walk(&c.blocks)).sum(),
        };
        blocks.iter().map(of).sum()
    }
    walk(&flow.blocks)
}

fn source_of(src: &str, files: &dyn Pictures) -> Option<Source> {
    let lower = src.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        return Some(Source::Web(src.to_owned()));
    }
    if src.starts_with("//") {
        return Some(Source::Web(format!("https:{src}")));
    }
    let path = src.split(['?', '#']).next().unwrap_or(src);
    let path = String::from_utf8(craft_flow::percent_decode(path)).ok()?;
    let bytes = files.load(&path)?;
    let ext = match craft_flow::sniff_image(&bytes) {
        Some(ext) => ext.to_owned(),
        None => path.rsplit_once('.')?.1.to_ascii_lowercase(),
    };
    Some(Source::File(ext, bytes))
}

/// The page with a mark for each formula, and without the drawings of formulas that stand next to them.
fn prepare(html: &str) -> (String, Equations) {
    // The same length as `html`, so positions in one are positions in the other.
    let lower = html.to_ascii_lowercase();
    let mut equations = Equations::default();
    if !lower.contains("<math") {
        return (html.to_owned(), equations);
    }
    let mut out = String::with_capacity(html.len());
    let mut at = 0;
    while let Some(i) = lower[at..].find('<').map(|i| at + i) {
        out.push_str(&html[at..i]);
        let end = lower[i..].find('>').map_or(html.len(), |e| i + e + 1);
        let tag = &lower[i..end];
        at = if is_tag(tag, "math")
            && let Some(close) = lower[i..].find("</math>").map(|c| i + c)
            && let Some((tex, display)) = formula(html, &lower, i, close)
        {
            out.push_str(&equations.mathml(tex, display));
            close + "</math>".len()
        } else if is_tag(tag, "span") && tag.contains("katex-html") {
            end_of_span(&lower, i)
        } else if is_tag(tag, "img") && tag.contains("mwe-math-fallback") {
            end
        } else {
            out.push_str(&html[i..end]);
            end
        };
    }
    out.push_str(&html[at..]);
    (out, equations)
}

/// The LaTeX of the `<math>` element from `at` to its end tag at `close`, and whether it stands on its own.
fn formula(html: &str, lower: &str, at: usize, close: usize) -> Option<(String, bool)> {
    let read = equations::of_mathml(html.get(at..close + "</math>".len())?);
    if let Some(tex) = annotation(&html[at..close], &lower[at..close]) {
        let tag = lower[at..close].split('>').next()?;
        let block = tag.contains("display=\"block\"") || tag.contains("display='block'");
        // A source that Feuillet can't read is worth less than what the page shows.
        if read.is_none() || feuillet_math::translate(&tex).is_ok() {
            return Some((tex, block));
        }
    }
    read
}

fn is_tag(tag: &str, name: &str) -> bool {
    tag.strip_prefix('<')
        .and_then(|t| t.strip_prefix(name))
        .is_some_and(|t| t.starts_with(|c: char| c.is_whitespace() || c == '>' || c == '/'))
}

/// Where the span that starts at `from` ends, the spans in it included.
fn end_of_span(lower: &str, from: usize) -> usize {
    let mut depth = 0usize;
    let mut at = from;
    while let Some(i) = lower[at..].find('<').map(|i| at + i) {
        let end = lower[i..].find('>').map_or(lower.len(), |e| i + e + 1);
        if is_tag(&lower[i..end], "span") {
            depth += 1;
        } else if lower[i..end].starts_with("</span") {
            depth -= 1;
            if depth == 0 {
                return end;
            }
        }
        at = end;
    }
    lower.len()
}

/// The LaTeX source in a `<math>` element's annotations.
fn annotation(math: &str, lower: &str) -> Option<String> {
    let mut at = 0;
    while let Some(i) = lower[at..].find("<annotation").map(|i| at + i) {
        let start = i + lower[i..].find('>')? + 1;
        let end = start + lower[start..].find("</annotation")?;
        if lower[i..start].contains("application/x-tex") {
            let source = clean(&math[start..end]);
            return (!source.is_empty()).then_some(source);
        }
        at = end;
    }
    None
}

/// A source as Feuillet keeps it: without HTML's escapes and Wikipedia's wrapping, on one line.
fn clean(source: &str) -> String {
    let mut s = source
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&");
    if let Some(inner) = s
        .trim()
        .strip_prefix("{\\displaystyle")
        .or_else(|| s.trim().strip_prefix("{\\textstyle"))
        .and_then(|r| r.strip_suffix('}'))
    {
        s = inner.to_owned();
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
