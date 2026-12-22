//! These need an OpenType math font on the system; without one they check that it is said.

use feuillet_math::{Bitmap, RenderError, math_families, render};
use proptest::prelude::*;

fn draw(tex: &str, display: bool) -> Option<Bitmap> {
    match render(tex, display, 16.0, 2.0) {
        Ok(b) => Some(b),
        Err(e) => {
            assert!(
                math_families().is_empty() && e == RenderError::NoMathFont,
                "{tex}: {e}"
            );
            None
        }
    }
}

fn has_ink(b: &Bitmap, rows: std::ops::Range<usize>) -> bool {
    b.alpha[rows.start * b.width..rows.end * b.width]
        .iter()
        .any(|a| *a > 100)
}

#[test]
fn the_baseline_is_where_letters_stand() {
    let (Some(x), Some(y)) = (draw("x", false), draw("y", false)) else {
        return;
    };
    // `x` stands on the baseline (its curves go a hair below), `y` hangs under it.
    assert!(has_ink(&x, 0..x.baseline));
    assert!(x.height <= x.baseline + 1);
    assert!(has_ink(&y, y.baseline + 3..y.height));
}

#[test]
fn a_display_sum_is_taller_than_an_inline_one() {
    let tex = "\\sum_{i=1}^{n} x_i";
    if let (Some(d), Some(i)) = (draw(tex, true), draw(tex, false)) {
        assert!(d.height > i.height && d.width < i.width);
    }
}

#[test]
fn what_papers_use_is_laid_out() {
    for tex in include_str!("formulas.txt").lines() {
        if let Some(b) = draw(tex, true) {
            assert!(has_ink(&b, 0..b.height), "{tex}");
        }
    }
}

#[test]
fn a_lone_left_delimiter_does_not_stretch_the_last_one_inside() {
    let tall = "\\frac{\\frac{a}{b}}{\\frac{c}{d}}";
    let (Some(one), Some(both)) = (
        draw(&format!("\\left\\{{ {tall} (x) \\right."), true),
        draw(&format!("\\left\\{{ {tall} (x \\right)"), true),
    ) else {
        return;
    };
    // The right edge: only the stretched parenthesis is tall.
    let ink_height = |b: &Bitmap| {
        let edge = b.width - b.width / 8;
        (0..b.height)
            .filter(|y| (edge..b.width).any(|x| b.alpha[y * b.width + x] > 100))
            .count()
    };
    assert!(ink_height(&one) * 3 < ink_height(&both) * 2);
}

#[test]
fn a_result_too_large_for_a_texture_is_refused() {
    if !math_families().is_empty() {
        let r = render(&"x+".repeat(2000), true, 100.0, 4.0);
        assert_eq!(r, Err(RenderError::TooLarge));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(150))]

    /// Whatever translates, typst takes: a formula that is refused is refused with our message.
    #[test]
    fn typst_accepts_what_the_translator_writes(
        parts in prop::collection::vec(prop::sample::select(vec![
            "\\frac{a}{b}", "x", "^2", "_i", "'", "\\sum", "\\limits", "\\left(", "\\right)", "\\left.", "\\hat x",
            "\\text{ a \"b }", "\\begin{pmatrix}", "&", "\\\\", "\\end{pmatrix}", "\\begin{cases}", "\\end{cases}",
            "\\underbrace{x}", "\\sqrt[3]{}", "{}", "\\not=", "\\bf", "\\big|", "\\middle|", "\\quad", "\\xrightarrow{}",
            "\\mathbb{R}", "\\substack{a\\\\b}", "\\lim", "\\begin{array}{r|l}", "\\end{array}", "\\cancel{x}", ",", ";", "é",
        ]), 0..10)
    ) {
        match render(&parts.concat(), true, 16.0, 1.0) {
            Ok(_) | Err(RenderError::Math(_) | RenderError::NoMathFont) => {}
            Err(e) => prop_assert!(false, "{e} for {}", parts.concat()),
        }
    }
}
