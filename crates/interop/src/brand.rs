//! craft-libs writes the name of the app it came from (WordCraft) into the files it produces. Feuillet's
//! exports name Feuillet instead: through the setting DOCX has, and by replacing the one generator line in
//! the formats that have no setting. Also LaTeX-specific fixes of craft's output, and Feuillet's own style
//! sheet for web pages.

use crate::Error;
use crate::layout::{Layout, Look};

pub const NAME: &str = "Feuillet";
const CRAFT: &str = "WordCraft";

/// For DOCX: the application name written in `docProps/app.xml`.
pub fn docx() {
    static SET: std::sync::Once = std::sync::Once::new();
    SET.call_once(|| craft_docx::set_application_name(NAME));
}

/// Feuillet's style sheet for an exported web page: plain and readable, instead of craft's
/// word-processor look. Light only: craft writes link and highlight colours inline, for a light page.
const HTML_STYLE: &str = "<style>
body{color:#1f1f1f;background:#fff;font-family:Georgia,'Noto Serif','DejaVu Serif',serif;font-size:1.05rem;line-height:1.55;max-width:42em;margin:2em auto;padding:0 1em}
h1,h2,h3,h4,h5,h6{font-family:system-ui,-apple-system,'Segoe UI','Noto Sans',sans-serif;line-height:1.25;margin:1.4em 0 .5em}
blockquote{margin:.8em 0;padding-left:.9em;border-left:3px solid #9a9a9a}
pre{padding:.6em .8em;overflow-x:auto;font-size:.9em;border-radius:4px;background:rgba(127,127,127,.12)}
code{font-family:ui-monospace,'DejaVu Sans Mono',Menlo,Consolas,monospace;font-size:.92em}
table{border-collapse:collapse;margin:.8em 0}
img{max-width:100%;height:auto}
hr{border:none;border-top:1px solid #9a9a9a;margin:1.5em 0}
</style>";

/// Added for a book. craft gives paragraphs no class, only the alignment of the centred ones (scene breaks,
/// figures); a scene break or a figure is followed by a first paragraph, which isn't indented.
const BOOK_STYLE: &str = "<style>
body{text-align:justify;hyphens:auto}
h1{text-align:center;margin:4em 0 2em}
h1:first-child{margin-top:1em}
p{margin:0}
p+p{text-indent:1.4em}
p[style*='center']{text-indent:0;margin:1.2em 0}
p[style*='center']+p,li p,td p,th p,blockquote p,hr~p{text-indent:0}
@media print{h1{break-before:page}h1:first-child{break-before:auto}}
</style>";

/// Added for a manuscript.
const MANUSCRIPT_STYLE: &str = "<style>
body{font-family:'Times New Roman',Times,serif;font-size:12pt;line-height:2}
h1,h2,h3,h4,h5,h6{font-family:inherit;font-size:1em;text-align:center;margin:3em 0 1em}
p{margin:0}
p+p{text-indent:3em}
p[style*='center'],p[style*='center']+p,li p,td p,th p,blockquote p,hr~p{text-indent:0}
@media print{h1{break-before:page}}
</style>";

/// The first pages of a book or a manuscript.
const FRONT_STYLE: &str = "<style>
.title-page{text-align:center;margin:6em 0}
.title-page h1{margin:0 0 .5em;break-before:auto}
.title-page p,.contents p,.contact p{text-indent:0}
.title-page p{margin:.5em 0}
.contents{text-align:left}
.contents .level2{margin-left:1.5em}
.contact{display:flex;justify-content:space-between;line-height:1.2}
</style>";

pub fn html(html: String, layout: &Layout, headings: &[(u8, String, String)]) -> String {
    let html = html.replacen(
        &format!("<meta name=\"generator\" content=\"{CRAFT}\">"),
        &format!("<meta name=\"generator\" content=\"{NAME}\">"),
        1,
    );
    let to: Vec<String> = headings.iter().map(|(_, _, a)| format!("#{a}")).collect();
    let lines = headings.iter().zip(&to);
    let contents = layout.contents_html(lines.map(|((l, t, _), to)| (*l, t.as_str(), to.as_str())));
    let first = format!("{}{contents}", layout.title_html());
    let html = html.replacen("<body>\n", &format!("<body>\n{first}"), 1);
    match (html.find("<style>"), html.find("</style>")) {
        (Some(a), Some(b)) if a < b => {
            format!(
                "{}{HTML_STYLE}{}{}",
                &html[..a],
                match layout.look {
                    Look::Report => String::new(),
                    Look::Book => format!("{BOOK_STYLE}{FRONT_STYLE}"),
                    Look::Manuscript => format!("{MANUSCRIPT_STYLE}{FRONT_STYLE}"),
                },
                &html[b + "</style>".len()..]
            )
        }
        _ => html,
    }
}

/// The generator comment, links without hyperref's box, and checklist boxes as symbols any TeX engine has
/// (☐ and ☒ stop pdfLaTeX).
pub fn latex(tex: String) -> String {
    let mut out = String::with_capacity(tex.len());
    let mut boxes = false;
    for (i, line) in tex.split_inclusive('\n').enumerate() {
        if i == 0 && line.starts_with("% Written by ") {
            out.push_str(&format!("% Written by {NAME}.\n"));
            continue;
        }
        let indent = &line[..line.len() - line.trim_start().len()];
        let rest = line.trim_start();
        if let Some(text) = rest.strip_prefix("\\item ☐ ") {
            out.push_str(&format!("{indent}\\item[$\\square$] {text}"));
            boxes = true;
        } else if let Some(text) = rest.strip_prefix("\\item ☒ ") {
            out.push_str(&format!("{indent}\\item[$\\boxtimes$] {text}"));
            boxes = true;
        } else {
            out.push_str(line);
        }
    }
    // Links are coloured text already; hyperref's default box around them is noise on paper.
    out = out.replacen(
        "\\usepackage{hyperref}",
        "\\usepackage[hidelinks]{hyperref}",
        1,
    );
    if boxes {
        out = out.replacen(
            "\\begin{document}",
            "\\usepackage{amssymb}\n\n\\begin{document}",
            1,
        );
    }
    out
}

/// The `meta:generator` of an ODT package. The package is rewritten with the same files and manifest.
pub fn odt(bytes: Vec<u8>) -> Result<Vec<u8>, Error> {
    use craft_odf::{Limits, Package, PackageWriter};
    let fail = |e: craft_odf::Error| Error::Write(e.to_string());
    let mut pkg = Package::open(&bytes, &Limits::default()).map_err(fail)?;
    let mime = pkg
        .mimetype()
        .unwrap_or_else(|| craft_odf::mime::TEXT.to_owned());
    let names: Vec<String> = pkg.names().map(str::to_owned).collect();
    let mut w = PackageWriter::new(&mime);
    for name in names {
        if name == "mimetype" {
            continue;
        }
        let Some(mut data) = pkg.read(&name).map_err(fail)? else {
            continue;
        };
        if name == craft_odf::MANIFEST_PATH {
            w.manifest_xml(String::from_utf8_lossy(&data).into_owned());
            continue;
        }
        if name == "meta.xml" {
            let xml = String::from_utf8_lossy(&data).replacen(
                &format!("<meta:generator>{CRAFT}</meta:generator>"),
                &format!("<meta:generator>{NAME}</meta:generator>"),
                1,
            );
            data = xml.into_bytes();
        }
        w.file(&name, "", &data);
    }
    w.finish().map_err(fail)
}
