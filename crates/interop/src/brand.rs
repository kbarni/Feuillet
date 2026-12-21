//! craft-libs writes the name of the app it came from (WordCraft) into the files it produces. Feuillet's
//! exports name Feuillet instead: through the setting DOCX has, and by replacing the one generator line in
//! the formats that have no setting. Also LaTeX-specific fixes of craft's output.

use crate::Error;

pub const NAME: &str = "Feuillet";
const CRAFT: &str = "WordCraft";

/// For DOCX: the application name written in `docProps/app.xml`.
pub fn docx() {
    static SET: std::sync::Once = std::sync::Once::new();
    SET.call_once(|| craft_docx::set_application_name(NAME));
}

pub fn html(html: String) -> String {
    html.replacen(
        &format!("<meta name=\"generator\" content=\"{CRAFT}\">"),
        &format!("<meta name=\"generator\" content=\"{NAME}\">"),
        1,
    )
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
