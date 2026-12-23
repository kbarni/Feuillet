//! What a LaTeX export adds to craft's output: the document's pictures, highlighting and language.

use feuillet_interop::{Format, export};

/// A 1×1 PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xff, 0xff, 0x3f,
    0x00, 0x05, 0xfe, 0x02, 0xfe, 0x0d, 0xef, 0x46, 0xb8, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

fn files(dest: &str) -> Option<Vec<u8>> {
    dest.starts_with("attachments/").then(|| PNG.to_vec())
}

fn tex(md: &str) -> Result<String, Box<dyn std::error::Error>> {
    let out = export(&feuillet_md::read(md), Format::Latex, &files)?;
    Ok(String::from_utf8(out.bytes)?)
}

fn preamble(tex: &str) -> &str {
    tex.split("\\begin{document}").next().unwrap_or("")
}

#[test]
fn pictures_are_the_documents_own_files() -> Result<(), Box<dyn std::error::Error>> {
    let t =
        tex("![Figure](attachments/fig.png){width=50%}\n\nVoir ![petit](attachments/dot.png).\n")?;
    assert!(
        t.contains("\\includegraphics[width=") && t.contains("]{attachments/fig.png}"),
        "{t}"
    );
    assert!(t.contains("]{attachments/dot.png}"), "{t}");
    assert!(!t.contains("[Picture"), "no placeholder left: {t}");
    assert!(preamble(&t).contains("\\usepackage{graphicx}"));
    // Half the text width is narrower than the whole.
    assert!(!t.contains("width=\\linewidth]{attachments/fig.png}"));
    Ok(())
}

#[test]
fn a_path_tex_cant_take_and_a_missing_picture_keep_their_text()
-> Result<(), Box<dyn std::error::Error>> {
    let t = tex("![Odd](attachments/50%#.png)\n\n![Gone](elsewhere/x.png)\n")?;
    assert!(!t.contains("\\includegraphics"), "{t}");
    assert!(t.contains("Odd") && t.contains("Gone"));
    assert!(!preamble(&t).contains("graphicx"));
    Ok(())
}

#[test]
fn highlighting_and_the_language_come_through() -> Result<(), Box<dyn std::error::Error>> {
    let t = tex("---\nlang: fr-FR\n---\n\nUn mot ==surligné== et *==les deux==*.\n")?;
    assert!(t.contains("\\hl{surligné}"), "{t}");
    assert!(t.contains("\\textit{\\hl{les deux}}"), "{t}");
    let pre = preamble(&t);
    assert!(
        pre.contains("\\usepackage[french]{babel}") && pre.contains("soul.sty"),
        "{pre}"
    );
    // A language pdfLaTeX has no babel name for here, and none at all: no babel.
    for front in ["---\nlang: ja\n---\n\n", ""] {
        let t = tex(&format!("{front}Texte.\n"))?;
        assert!(!t.contains("babel") && !t.contains("soul"), "{t}");
    }
    Ok(())
}

#[test]
fn the_narrow_space_of_french_is_declared_when_used() -> Result<(), Box<dyn std::error::Error>> {
    let declared = |t: &str| preamble(t).contains("\\DeclareUnicodeCharacter{202F}");
    assert!(declared(&tex("---\nlang: fr\n---\n\nQuoi\u{202f}?\n")?));
    assert!(!declared(&tex("What?\n")?));
    Ok(())
}
