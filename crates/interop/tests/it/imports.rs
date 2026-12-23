//! What an import brings over besides text: pictures, as files the caller keeps, and equations, as LaTeX.

use std::collections::BTreeMap;

use feuillet_core::{BlockKind, Document};
use feuillet_interop::{Format, Losses, Pictures, export, import, import_html};

use crate::images::PNG;

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

const OFFICE: [Format; 3] = [Format::Docx, Format::Odt, Format::Html];

/// Keeps pictures in memory, and has one file next to the page.
#[derive(Default)]
struct Kept(BTreeMap<String, Vec<u8>>);

impl Pictures for Kept {
    fn load(&self, path: &str) -> Option<Vec<u8>> {
        (path == "photos/été.png").then(|| PNG.to_vec())
    }

    fn save(&mut self, extension: &str, bytes: &[u8]) -> Option<String> {
        let name = format!("attachments/{}.{extension}", self.0.len());
        self.0.insert(name.clone(), bytes.to_vec());
        Some(name)
    }
}

fn load(dest: &str) -> Option<Vec<u8>> {
    dest.ends_with("fig.png").then(|| PNG.to_vec())
}

/// Exports and imports back.
fn back(md: &str, format: Format) -> Res<(Document, Losses, Kept)> {
    let out = export(&feuillet_md::read(md), format, &load)?;
    let mut kept = Kept::default();
    let i = import(&out.bytes, format, &mut kept)?;
    Ok((i.doc, i.losses, kept))
}

fn images(doc: &Document) -> Vec<(String, String, Option<String>)> {
    let image = |b: &feuillet_core::Block| match &b.kind {
        BlockKind::Image { url, attrs } => Some((
            url.clone(),
            b.text.to_string(),
            attrs.get("width").map(str::to_owned),
        )),
        _ => None,
    };
    doc.blocks().iter().filter_map(image).collect()
}

/// The one formula of a page.
fn formula(html: &str) -> String {
    let i = import_html(html, &mut Kept::default());
    assert!(i.losses.is_empty(), "{html}: {:?}", i.losses);
    let md = feuillet_md::write(&i.doc);
    let start = md.find('$').unwrap_or(0);
    md[start..].trim().trim_matches('$').trim().to_owned()
}

/// Two formulas mean the same: they are drawn the same.
fn same(a: &str, b: &str) -> bool {
    let drawn = |t: &str| feuillet_math::translate(t).map(|t| t.markup).ok();
    drawn(a).is_some() && drawn(a) == drawn(b)
}

#[test]
fn a_figure_comes_back_with_its_file_caption_and_width() -> Res {
    let md = "Avant.\n\n![Carte des parcelles](attachments/fig.png){width=50%}\n\nAprès.\n";
    for format in OFFICE {
        let (doc, losses, kept) = back(md, format)?;
        assert!(losses.is_empty(), "{format:?} {losses:?}");
        let [(url, caption, width)] = &images(&doc)[..] else {
            return Err(format!("{format:?}: {}", feuillet_md::write(&doc)).into());
        };
        assert_eq!(kept.0.get(url).map(Vec::as_slice), Some(PNG), "{format:?}");
        assert!(
            caption.contains("Carte des parcelles"),
            "{format:?} {caption}"
        );
        assert_eq!(width.as_deref(), Some("50%"), "{format:?}");
        let md = feuillet_md::write(&doc);
        assert_eq!(md.matches("Carte des parcelles").count(), 1, "{md}");
        assert!(md.starts_with("Avant.") && md.ends_with("Après.\n"), "{md}");
    }
    Ok(())
}

#[test]
fn formulas_in_tables_and_lists_stay_there() -> Res {
    let md = "| a | b |\n|---|---|\n| $x_1$ | vue |\n\n- point $y^2$ ici\n";
    for format in OFFICE {
        let (doc, losses, _) = back(md, format)?;
        assert!(losses.is_empty(), "{format:?}");
        let md = feuillet_md::write(&doc);
        let row = md.lines().find(|l| l.contains("$x_1$")).unwrap_or_default();
        assert!(row.starts_with('|') && row.contains("vue"), "{md}");
        assert!(md.contains("- point $y^2$ ici"), "{md}");
    }
    Ok(())
}

#[test]
fn a_picture_in_a_table_stays_in_its_cell() {
    let page = "<table><tr><th>a</th><th>b</th></tr>\
        <tr><td>x</td><td><img src=\"photos/été.png\" alt=\"vue\"></td></tr></table>";
    let mut kept = Kept::default();
    let i = import_html(page, &mut kept);
    let md = feuillet_md::write(&i.doc);
    assert!(i.losses.is_empty() && kept.0.len() == 1, "{md}");
    let row = md.lines().find(|l| l.contains("vue")).unwrap_or_default();
    assert!(
        row.starts_with("| x") && row.contains("![vue](attachments/0.png)"),
        "{md}"
    );
}

#[test]
fn equations_come_back_with_the_same_meaning() -> Res {
    for tex in [
        "E=mc^2",
        r"\frac{-b\pm\sqrt{b^2-4ac}}{2a}",
        r"\int_0^{\infty}e^{-x}dx",
        r"\begin{pmatrix}a&b\\c&d\end{pmatrix}",
        r"f(x)=\begin{cases}1&x>0\\0&x\le 0\end{cases}",
        r"\binom{n}{k}",
        r"\mathbf{A}\in\mathbb{R}^{n\times m}",
        r"\lim_{x\rightarrow 0}\frac{\sin x}{x}=1",
        r"\hat{y}+\vec{v}",
        // Parentheses are part of the formula wherever they are.
        r"\prod_{k=1}^{N}\left(1-\frac{1}{k}\right)",
        r"\sin^2(a+b)+\log_{10}(x)",
        r"y^{(2)}+\frac{(a+b)}{c}",
        r"P(A\mid B)=\frac{P(B\mid A)P(A)}{P(B)}",
    ] {
        for format in OFFICE {
            let (doc, losses, _) = back(&format!("$$\n{tex}\n$$\n"), format)?;
            assert!(losses.is_empty(), "{format:?} {tex}");
            let [b] = doc.blocks() else {
                return Err(format!("{format:?} {tex}: {}", feuillet_md::write(&doc)).into());
            };
            assert!(matches!(b.kind, BlockKind::Math { .. }), "{format:?} {tex}");
            let text = b.text.to_string();
            assert!(same(&text, tex), "{format:?} {tex} came back as {text}");
        }
    }
    Ok(())
}

#[test]
fn a_page_that_gives_the_source_of_a_formula_keeps_it() {
    let tex = r"\operatorname{Var}(X) < \sigma^2";
    let escaped = tex.replace('<', "&lt;");
    let math = |source: &str| {
        format!(
            "<math><semantics><mrow><mi>V</mi></mrow><annotation encoding=\"application/x-tex\">{source}</annotation></semantics></math>"
        )
    };
    // Pandoc, KaTeX (with a drawing in spans) and Wikipedia (with a picture).
    for page in [
        math(&escaped),
        format!(
            "<span class=\"katex\">{}<span class=\"katex-html\"><span>Var</span>(X)</span></span>",
            math(&escaped)
        ),
        format!(
            "{}<img class=\"mwe-math-fallback-image-inline\" src=\"https://example.org/f.svg\">",
            math(&format!("{{\\displaystyle {escaped}}}"))
        ),
    ] {
        assert_eq!(formula(&format!("<p>Soit {page}</p>")), tex);
    }
}

#[test]
fn an_equation_without_a_latex_form_is_kept_as_text_and_counted() {
    // A source nobody can read, and nothing else to show.
    let page = "<p>Avant <math><annotation encoding=\"application/x-tex\">\\inconnue{abc}</annotation></math> après</p>";
    let i = import_html(page, &mut Kept::default());
    let md = feuillet_md::write(&i.doc);
    assert_eq!(i.losses.equations, 1, "{md}");
    assert!(
        md.contains("abc") && md.contains("Avant") && md.contains("après"),
        "{md}"
    );
}

#[test]
fn a_page_keeps_web_pictures_as_links_and_drops_trackers() {
    let page = "<p>a</p><p><img src=\"https://example.org/carte.png\" alt=\"Carte\"></p>\
        <p>b<img src=\"https://example.org/pixel.gif\" width=\"1\" height=\"1\"></p>\
        <p><img src=\"photos/%C3%A9t%C3%A9.png\" alt=\"Local\"></p><p><img src=\"absente.png\"></p>";
    let mut kept = Kept::default();
    let i = import_html(page, &mut kept);
    let urls: Vec<String> = images(&i.doc).into_iter().map(|i| i.0).collect();
    assert_eq!(
        urls,
        ["https://example.org/carte.png", "attachments/0.png"],
        "the web picture is not copied, the local one is"
    );
    assert_eq!(kept.0.len(), 1);
    assert_eq!(i.losses.images, 1, "only the missing one is lost");
    assert!(!feuillet_md::write(&i.doc).contains("pixel.gif"));
}
