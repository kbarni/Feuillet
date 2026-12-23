//! What craft-latex leaves out of a LaTeX export, added around it: pictures (craft writes a placeholder)
//! as `\includegraphics` of the document's own files, highlighting as `\hl` (soul when installed, a
//! coloured box otherwise), and the document's language as a `babel` option when installed.
//!
//! Pictures and highlights are swapped for markers in the flow before craft writes it: letters only,
//! so they come through its escaping as they are, and are then replaced by the LaTeX for them.

use std::sync::Arc;

use craft_flow::{FBlock, Flow, Inline};

use crate::images::TEXT_WIDTH;

const PICTURE: &str = "QXFEUILLETPICTURE";
const HL_START: &str = "QXFEUILLETHLSTARTQX";
const HL_END: &str = "QXFEUILLETHLENDQX";

/// What the markers in a marked flow stand for.
#[derive(Default)]
pub struct Marks {
    /// Per picture marker: the path the document gives, and the width in points.
    pictures: Vec<(String, f32)>,
    highlights: bool,
}

/// The flow with pictures and highlighted text as markers. `sources` says where each picture came
/// from; a picture not in it, or whose path TeX can't take as it is, keeps craft's placeholder.
pub fn mark(flow: &Flow, sources: &[(Arc<Vec<u8>>, String)]) -> (Flow, Marks) {
    fn walk(blocks: &mut [FBlock], sources: &[(Arc<Vec<u8>>, String)], marks: &mut Marks) {
        for b in blocks {
            match b {
                FBlock::Para(p) => {
                    for i in &mut p.inlines {
                        match i {
                            Inline::Image(img) => {
                                let Some((_, dest)) = sources
                                    .iter()
                                    .find(|(d, _)| Arc::ptr_eq(d, &img.data))
                                    .filter(|(_, dest)| tex_safe(dest))
                                else {
                                    continue;
                                };
                                marks.pictures.push((dest.clone(), img.w));
                                let marker = format!("{PICTURE}{}QX", marks.pictures.len());
                                *i = Inline::Text(marker, craft_flow::Fmt::default());
                            }
                            Inline::Text(t, fmt) if fmt.background.is_some() => {
                                fmt.background = None;
                                *t = format!("{HL_START}{t}{HL_END}");
                                marks.highlights = true;
                            }
                            Inline::Note { blocks, .. } => walk(blocks, sources, marks),
                            _ => {}
                        }
                    }
                }
                FBlock::Table(t) => {
                    for row in &mut t.rows {
                        for cell in row {
                            walk(&mut cell.blocks, sources, marks);
                        }
                    }
                }
            }
        }
    }
    let mut out = flow.clone();
    let mut marks = Marks::default();
    walk(&mut out.blocks, sources, &mut marks);
    (out, marks)
}

/// The LaTeX for the markers, with the packages it needs and the document's language.
pub fn finish(tex: String, marks: &Marks, lang: Option<&str>) -> String {
    let mut tex = tex;
    for (n, (dest, w)) in marks.pictures.iter().enumerate().rev() {
        let width = if *w >= TEXT_WIDTH * 0.99 {
            "\\linewidth".to_owned()
        } else {
            format!("{w:.1}pt")
        };
        tex = tex.replace(
            &format!("{PICTURE}{}QX", n + 1),
            &format!("\\includegraphics[width={width}]{{{dest}}}"),
        );
    }
    if marks.highlights {
        tex = tex.replace(HL_START, "\\hl{").replace(HL_END, "}");
    }
    let mut packages = Vec::new();
    // Guarded, so a TeX installation without the language (or soul, below) still builds the file.
    if let Some(language) = lang.and_then(babel) {
        packages.push(format!(
            "\\IfFileExists{{{language}.ldf}}{{\\usepackage[{language}]{{babel}}}}{{}}"
        ));
    }
    if tex.contains('\u{202f}') {
        // TeX's own list lacks the narrow no-break space. As glue, so that babel's French, which puts its
        // own space before `;`, `!` and `?`, replaces it instead of adding one.
        packages
            .push("\\DeclareUnicodeCharacter{202F}{\\nobreak\\hskip.16667em\\relax}".to_owned());
    }
    if !marks.pictures.is_empty() {
        packages.push("\\usepackage{graphicx}".to_owned());
    }
    if marks.highlights {
        if !tex.contains("{xcolor}") {
            packages.push("\\usepackage{xcolor}".to_owned());
        }
        packages.push(
            "\\IfFileExists{soul.sty}{\\usepackage{soul}\\sethlcolor{yellow}}\n  {\\newcommand{\\hl}[1]{\\colorbox{yellow}{##1}}}"
                .to_owned(),
        );
    }
    if !packages.is_empty() {
        tex = tex.replacen(
            "\\begin{document}",
            &format!("{}\n\n\\begin{{document}}", packages.join("\n")),
            1,
        );
    }
    tex
}

/// Whether `\includegraphics` takes the path as it is: a file, with no character TeX treats specially.
fn tex_safe(dest: &str) -> bool {
    !crate::images::is_remote(dest)
        && !dest
            .chars()
            .any(|c| matches!(c, '{' | '}' | '%' | '#' | '\\' | '$' | '^' | '~' | '&'))
}

/// The `babel` name of a language tag, for the languages pdfLaTeX typesets with its default fonts.
fn babel(tag: &str) -> Option<&'static str> {
    let lower = tag.to_ascii_lowercase();
    let mut parts = lower.split(['-', '_']);
    let lang = parts.next()?;
    let region = parts.next().unwrap_or("");
    Some(match (lang, region) {
        ("en", "us") => "american",
        ("en", "gb" | "uk") => "british",
        ("en", _) => "english",
        ("fr", "ca") => "canadien",
        ("fr", _) => "french",
        ("de", "ch") => "nswissgerman",
        ("de", _) => "ngerman",
        ("pt", "br") => "brazilian",
        ("pt", _) => "portuguese",
        ("es", _) => "spanish",
        ("it", _) => "italian",
        ("nl", _) => "dutch",
        ("ca", _) => "catalan",
        ("ro", _) => "romanian",
        ("pl", _) => "polish",
        ("cs", _) => "czech",
        ("sk", _) => "slovak",
        ("hu", _) => "magyar",
        ("sv", _) => "swedish",
        ("da", _) => "danish",
        ("nb" | "no", _) => "norsk",
        ("nn", _) => "nynorsk",
        ("fi", _) => "finnish",
        ("et", _) => "estonian",
        ("lt", _) => "lithuanian",
        ("lv", _) => "latvian",
        ("sl", _) => "slovene",
        ("hr", _) => "croatian",
        ("tr", _) => "turkish",
        ("eu", _) => "basque",
        ("gl", _) => "galician",
        ("ga", _) => "irish",
        ("cy", _) => "welsh",
        ("is", _) => "icelandic",
        ("la", _) => "latin",
        _ => return None,
    })
}
