//! Formulas in every format: equations a reader can use, wherever they stand in the document.

use feuillet_interop::{Format, Problem, export};

use crate::no_images;

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Formulas in a heading, a paragraph, a table and its caption, a callout, a footnote and a picture's
/// caption: eight of them, one labelled.
const PAPER: &str = "# Titre $a_1$

Soit $a_2$ et la note[^1], voir @eq:e.

$$ a_3 = \\frac{1}{2} $$ {#eq:e}

| $a_4$ | b |
|---|---|
| c | d |

: Valeurs de $a_5$ {#tbl:t}

> [!note] Un $a_6$
> Texte.

![Figure $a_8$](x.png){#fig:x}

[^1]: Avec $a_7$.
";

fn bytes(md: &str, format: Format) -> Res<(Vec<u8>, Vec<Problem>)> {
    let out = export(&feuillet_md::read(md), format, &no_images)?;
    let kept = |p: &Problem| !matches!(p, Problem::MissingImages(_));
    Ok((out.bytes, out.problems.into_iter().filter(kept).collect()))
}

/// The markup of an export: the XML parts that hold its text, or the file itself.
fn markup(md: &str, format: Format) -> Res<(String, Vec<Problem>)> {
    let (bytes, problems) = bytes(md, format)?;
    let parts: &[&str] = match format {
        Format::Docx => &["word/document.xml", "word/footnotes.xml"],
        Format::Epub => &["OEBPS/ch1.xhtml"],
        Format::Odt => &["content.xml"],
        _ => return Ok((String::from_utf8(bytes)?, problems)),
    };
    let mut pkg = craft_odf::Package::open(&bytes, &craft_odf::Limits::default())?;
    let mut all = String::new();
    for part in parts {
        all.push_str(&String::from_utf8(pkg.read(part)?.ok_or(*part)?)?);
    }
    Ok((all, problems))
}

#[test]
fn every_formula_is_an_equation_wherever_it_stands() -> Res {
    for (format, equation) in [
        (Format::Docx, "<m:oMath>"),
        (Format::Html, "<math "),
        (Format::Epub, "<math "),
        (Format::Odt, "<draw:object "),
        (Format::Latex, "a_"),
    ] {
        let (seen, problems) = markup(PAPER, format)?;
        assert_eq!(seen.matches(equation).count(), 8, "{format:?}: {seen}");
        assert_eq!(problems, [], "{format:?}");
        // Neither our markers nor Markdown's signs are left.
        assert!(!seen.contains(['\u{e9a0}', '\u{e9a1}']), "{format:?}");
        assert!(!seen.contains("$$") && !seen.contains("QX"), "{format:?}");
    }
    let (_, problems) = bytes(PAPER, Format::Pdf)?;
    assert_eq!(problems, []);
    Ok(())
}

#[test]
fn latex_gets_the_formula_as_written_with_its_label() -> Res {
    let md = "$$ \\begin{align} a &= \\maCommande{b} \\\\ c &= d \\end{align} $$ {#eq:x}\n";
    let (tex, problems) = markup(md, Format::Latex)?;
    assert!(tex.contains("\\begin{equation}\\label{eq:x}"), "{tex}");
    // `align` can't stand in `equation`.
    assert!(tex.contains("\\begin{aligned} a &= \\maCommande{b} \\\\ c &= d \\end{aligned}"));
    assert!(tex.contains("\\usepackage{amsmath}"));
    assert_eq!(problems, []);
    Ok(())
}

#[test]
fn a_broken_formula_does_not_break_the_file() -> Res {
    let md = "Soit $\\frac{a$ ici et $\\foo$ là.\n";
    for format in [Format::Docx, Format::Pdf, Format::Html] {
        let (_, problems) = bytes(md, format)?;
        assert_eq!(problems, [Problem::Formulas(2)], "{format:?}");
    }
    let (html, _) = markup(md, Format::Html)?;
    assert!(html.contains("$\\frac{a$"), "{html}");
    // An open brace in a LaTeX file would swallow the rest of it.
    let (tex, _) = markup(md, Format::Latex)?;
    assert!(
        tex.contains("\\texttt{\\$\\textbackslash{}frac\\{a\\$}"),
        "{tex}"
    );
    Ok(())
}

#[test]
fn what_a_formula_means_survives_the_office_formats() -> Res {
    let md =
        "$$ x \\in \\mathbb{R}, a \\not= b, \\boldsymbol{\\beta} $$\n\n$$ a = b \\\\ c = d $$\n";
    let (html, problems) = markup(md, Format::Html)?;
    for c in ['ℝ', '≠', '𝜷'] {
        assert!(html.contains(c), "{c}: {html}");
    }
    // Two lines, in two rows.
    assert!(html.matches("<mtr>").count() >= 2, "{html}");
    assert_eq!(problems, []);
    Ok(())
}
