//! Formulas in exports. Before the document becomes a flow, each formula is replaced by a marker (its
//! number between two private-use characters), so tables, callouts and footnotes carry it through their
//! Markdown untouched. In the flow the markers become equations, which each writer then gets in its own
//! form: typst markup from our translator for PDF, the original source for LaTeX, and craft's linear
//! format for the others (native equations in Word and LibreOffice, MathML in HTML and EPUB).

use craft_flow::{FBlock, Flow, Fmt, Inline};
use feuillet_core::inline::{self, Token};
use feuillet_core::numbering::{Numbers, Target, label_of};
use feuillet_core::{Block, BlockKind, Document, Mark, NewBlock, Span, spans};
use feuillet_math::{ErrorKind, MathError, Translated};

use crate::Problem;

const OPEN: char = '\u{e9a0}';
const CLOSE: char = '\u{e9a1}';
/// The same for LaTeX, whose writer only leaves letters and digits alone (see [`crate::latex`]).
const LATEX: &str = "QXFEUILLETMATH";

/// A formula of the document.
pub struct Formula {
    tex: String,
    /// Its source with its delimiters, shown when it can't be translated.
    source: String,
    display: bool,
    label: Option<String>,
    /// What shows at the right of a numbered equation: `(1)`, or what its `\tag` says.
    number: Option<String>,
    translated: Result<Translated, MathError>,
}

/// The document with its formulas as markers, and the formulas in the order of their numbers.
pub fn extract(doc: &Document) -> (Document, Vec<Formula>) {
    let numbers = Numbers::of(doc);
    let mut formulas = Vec::new();
    let blocks: Vec<NewBlock> = doc
        .blocks()
        .iter()
        .map(|b| block(b, &numbers, &mut formulas))
        .collect();
    let mut out = Document::from_blocks(blocks);
    out.front_matter.clone_from(&doc.front_matter);
    (out, formulas)
}

fn block(b: &Block, numbers: &Numbers, formulas: &mut Vec<Formula>) -> NewBlock {
    let mut out = NewBlock::from(b);
    let mut add = |tex: &str, display: bool, label: Option<String>| {
        let translated = feuillet_math::translate(tex);
        let number = label.as_deref().and_then(|l| match numbers.target(l) {
            Some(Target::Equation(n)) => Some(format!("({n})")),
            _ => None,
        });
        let tag = translated.as_ref().ok().and_then(|t| t.tag.clone());
        let signs = if display { "$$" } else { "$" };
        formulas.push(Formula {
            tex: tex.to_owned(),
            source: format!("{signs}{tex}{signs}"),
            display,
            label,
            number: tag.or(number),
            translated,
        });
        format!("{OPEN}{}{CLOSE}", formulas.len() - 1)
    };
    if let BlockKind::Math { .. } = &b.kind {
        // Still a formula block, so equations keep their numbers.
        out.text = if b.text.trim().is_empty() {
            String::new()
        } else {
            add(&b.text, true, label_of(b))
        };
        return out;
    }
    if let BlockKind::Table(t) = &mut out.kind {
        // The caption is Markdown of its own.
        let read = feuillet_md::read(&t.caption);
        if let [p] = read.blocks()
            && p.kind == BlockKind::Paragraph
            && t.caption.contains('$')
        {
            let p = inlines(NewBlock::from(p), &mut add);
            t.caption = feuillet_md::write_blocks(None, &[p]).trim_end().to_owned();
        }
    }
    inlines(out, &mut add)
}

/// Replaces the formulas in a block's text by what `add` gives for them.
fn inlines(
    mut out: NewBlock,
    add: &mut dyn FnMut(&str, bool, Option<String>) -> String,
) -> NewBlock {
    // From the end, so positions before stay right.
    for f in inline::tokens_in(&out.kind, &out.text, &out.spans)
        .into_iter()
        .rev()
    {
        let Token::Math { tex, display } = &f.token else {
            continue;
        };
        let marker = add(tex, *display, None);
        let chars: Vec<char> = out.text.chars().collect();
        let around = spans::marks_at(&out.spans, f.start);
        out.spans = spans::after_delete(&out.spans, f.start, f.end);
        let inserted: Vec<Span> = around
            .into_iter()
            .filter(|m| *m != Mark::Raw)
            .map(|m| Span::new(0, marker.chars().count(), m))
            .collect();
        out.spans = spans::after_insert(&out.spans, f.start, marker.chars().count(), &inserted);
        out.text = chars[..f.start]
            .iter()
            .copied()
            .chain(marker.chars())
            .chain(chars[f.end..].iter().copied())
            .collect();
    }
    out
}

/// Calls `f` on every inline of the blocks, notes and tables included; what it returns replaces it.
fn replace(blocks: &mut [FBlock], f: &mut dyn FnMut(Inline) -> Vec<Inline>) {
    for b in blocks {
        match b {
            FBlock::Para(p) => {
                p.inlines = std::mem::take(&mut p.inlines)
                    .into_iter()
                    .flat_map(|mut i| {
                        if let Inline::Note { blocks, .. } = &mut i {
                            replace(blocks, f);
                        }
                        f(i)
                    })
                    .collect();
            }
            FBlock::Table(t) => {
                for cell in t.rows.iter_mut().flatten() {
                    replace(&mut cell.blocks, f);
                }
            }
        }
    }
}

/// Turns the markers in a flow into equations, each one's `linear` still its marker.
pub fn place(flow: &mut Flow, formulas: &[Formula]) {
    if formulas.is_empty() {
        return;
    }
    replace(&mut flow.blocks, &mut |i| {
        let (text, fmt) = match i {
            Inline::Text(text, fmt) => (text, fmt),
            Inline::Image(mut img) => {
                // A picture's description is plain text: the LaTeX itself.
                img.alt = as_text(&img.alt, formulas);
                return vec![Inline::Image(img)];
            }
            i => return vec![i],
        };
        let mut out = Vec::new();
        let mut rest = text.as_str();
        while let Some((before, after)) = rest.split_once(OPEN) {
            let Some((marker, after)) = after.split_once(CLOSE) else {
                break;
            };
            let Some(formula) = marker.parse().ok().and_then(|n: usize| formulas.get(n)) else {
                break;
            };
            if !before.is_empty() {
                out.push(Inline::Text(before.to_owned(), fmt.clone()));
            }
            out.push(Inline::Equation {
                linear: marker.to_owned(),
                display: formula.display,
            });
            rest = after;
        }
        if !rest.is_empty() {
            out.push(Inline::Text(rest.to_owned(), fmt));
        }
        out
    });
}

/// Text with the source of the formulas instead of their markers.
fn as_text(text: &str, formulas: &[Formula]) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(OPEN) {
        out.push_str(before);
        let Some((marker, after)) = after.split_once(CLOSE) else {
            break;
        };
        out.push_str(of(marker, formulas).map_or("", |f| &f.source));
        rest = after;
    }
    out + rest
}

fn of<'a>(marker: &str, formulas: &'a [Formula]) -> Option<&'a Formula> {
    formulas.get(marker.parse::<usize>().ok()?)
}

/// How many formulas our translator refuses: they come out as their source, except in LaTeX.
pub fn refused(formulas: &[Formula]) -> Option<Problem> {
    let n = formulas.iter().filter(|f| f.translated.is_err()).count();
    (n > 0).then_some(Problem::Formulas(n))
}

/// The flow with equations in craft's linear format, or as their source when they can't be read.
pub fn office(flow: &Flow, formulas: &[Formula]) -> Flow {
    let mut out = flow.clone();
    if formulas.is_empty() {
        return out;
    }
    replace(&mut out.blocks, &mut |i| {
        let Inline::Equation { linear, .. } = &i else {
            return vec![i];
        };
        let Some(f) = of(linear, formulas) else {
            return vec![i];
        };
        if f.translated.is_err() {
            return vec![Inline::Text(f.source.clone(), Fmt::default())];
        }
        let mut linear =
            craft_math::math::to_linear(&craft_math::math_latex::parse_latex(&bare(&f.tex)));
        if let Some(n) = &f.number {
            linear.push_str(&format!("#{n}"));
        }
        vec![Inline::Equation {
            linear,
            display: f.display,
        }]
    });
    out
}

/// The formula without the commands that only number or name it, and without comments.
fn bare(tex: &str) -> String {
    let mut out = String::new();
    let mut rest = tex;
    while let Some(i) = rest.find(['\\', '%']) {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        if rest.starts_with('%') {
            rest = rest.find('\n').map_or("", |e| &rest[e..]);
            continue;
        }
        let dropped = ["\\label", "\\tag*", "\\tag"].iter().find_map(|c| {
            let after = rest.strip_prefix(c)?.trim_start().strip_prefix('{')?;
            Some(&after[after.find('}')? + 1..])
        });
        if let Some(after) = dropped {
            rest = after;
            continue;
        }
        // The command char too, so `\%` and `\\` are taken whole.
        let len = rest.chars().take(2).map(char::len_utf8).sum();
        out.push_str(&rest[..len]);
        rest = &rest[len..];
    }
    out.push_str(rest);
    out
}

// ---- PDF -------------------------------------------------------------------------------------------

/// An equation as typst markup. The formula itself is only what our translator writes, everything else
/// is string literals.
pub fn typst(marker: &str, formulas: &[Formula]) -> String {
    use feuillet_math::literal;
    let Some(f) = of(marker, formulas) else {
        return format!("#{}", literal(marker));
    };
    let markup = match &f.translated {
        Ok(t) if feuillet_math::is_safe(&t.markup) => t.markup.as_str(),
        _ => return format!("#{}", literal(&f.source)),
    };
    let markup = if markup.is_empty() { "\"\"" } else { markup };
    let alt = literal(&f.tex);
    if !f.display {
        return format!("#math.equation(alt: {alt}, ${markup}$)");
    }
    let number = f
        .number
        .as_ref()
        .map_or_else(|| "none".to_owned(), |n| format!("(..n) => {}", literal(n)));
    format!("#math.equation(block: true, alt: {alt}, numbering: {number}, ${markup}$)")
}

/// The rule that sets formulas in the math font that comes with the app.
pub fn typst_fonts() -> String {
    let font = feuillet_math::literal(feuillet_math::MATH_FONT);
    format!("#show math.equation: set text(font: {font})\n")
}

// ---- LaTeX -----------------------------------------------------------------------------------------

/// The flow with equations as markers craft's LaTeX writer leaves alone.
pub fn mark(flow: &mut Flow) {
    replace(&mut flow.blocks, &mut |i| match i {
        Inline::Equation { linear, .. } => {
            vec![Inline::Text(format!("{LATEX}{linear}QX"), Fmt::default())]
        }
        i => vec![i],
    });
}

/// Puts the formulas' own source where their markers are, with the packages they need.
pub fn finish(tex: String, formulas: &[Formula]) -> String {
    let mut out = String::with_capacity(tex.len());
    let mut rest = tex.as_str();
    while let Some((before, after)) = rest.split_once(LATEX) {
        out.push_str(before);
        let Some((marker, after)) = after.split_once("QX") else {
            out.push_str(LATEX);
            rest = after;
            continue;
        };
        if let Some(f) = of(marker, formulas) {
            out.push_str(&latex(f));
        }
        rest = after;
    }
    out.push_str(rest);
    if formulas.is_empty() {
        return out;
    }
    let packages: String = ["amsmath", "amssymb"]
        .iter()
        .filter(|p| !out.contains(&format!("\\usepackage{{{p}}}")))
        .map(|p| format!("\\usepackage{{{p}}}\n"))
        .collect();
    // `\bm` and `\mathscr` are in packages of their own, common ones.
    let extra: String = [
        ("\\bm", "bm"),
        ("\\mathscr", "mathrsfs"),
        ("\\cancel", "cancel"),
    ]
    .iter()
    .filter(|(command, _)| formulas.iter().any(|f| f.tex.contains(command)))
    .map(|(_, p)| format!("\\usepackage{{{p}}}\n"))
    .collect();
    out.replacen(
        "\\begin{document}",
        &format!("{packages}{extra}\n\\begin{{document}}"),
        1,
    )
}

/// A formula in a LaTeX document: its source as written. One that is broken (a group never closed…) would
/// break the whole file, so it is printed instead; commands only we don't know are LaTeX's business.
fn latex(f: &Formula) -> String {
    let broken = f.translated.as_ref().err().is_some_and(|e| {
        !matches!(
            e.kind,
            ErrorKind::UnknownCommand(_) | ErrorKind::UnknownEnvironment(_) | ErrorKind::Macro
        )
    });
    if broken {
        let text: String = f
            .source
            .chars()
            .map(|c| match c {
                '\\' => "\\textbackslash{}".to_owned(),
                '{' | '}' | '$' | '&' | '#' | '_' | '%' => format!("\\{c}"),
                '^' | '~' => format!("\\{c}{{}}"),
                '\n' => " ".to_owned(),
                c => c.to_string(),
            })
            .collect();
        return format!("\\texttt{{{text}}}");
    }
    // A blank line ends a formula with an error.
    let lines: Vec<&str> = f.tex.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut tex = lines.join("\n").trim().to_owned();
    // A comment on the last line would hide what closes the formula.
    if tex.lines().last().is_some_and(|l| l.contains('%')) {
        tex.push('\n');
    }
    if !f.display {
        return format!("${tex}$");
    }
    // These can't stand inside `equation`; their counterparts can.
    for (env, inner) in [
        ("alignat", "alignedat"),
        ("align", "aligned"),
        ("flalign", "aligned"),
        ("eqnarray", "aligned"),
        ("equation", "aligned"),
        ("gather", "gathered"),
        ("multline", "gathered"),
    ] {
        for star in ["", "*"] {
            for side in ["begin", "end"] {
                tex = tex.replace(
                    &format!("\\{side}{{{env}{star}}}"),
                    &format!("\\{side}{{{inner}}}"),
                );
            }
        }
    }
    if f.translated.as_ref().is_ok_and(|t| t.multiline) {
        tex = format!("\\begin{{aligned}}\n{tex}\n\\end{{aligned}}");
    }
    // Lines rather than paragraphs around it: a blank line before a formula adds space.
    match &f.label {
        Some(label) if f.number.is_some() => {
            let tex = without_label(&tex);
            format!("\\begin{{equation}}\\label{{{label}}}\n{tex}\n\\end{{equation}}")
        }
        _ => format!("\\[\n{tex}\n\\]"),
    }
}

fn without_label(tex: &str) -> String {
    let Some((before, after)) = tex.split_once("\\label{") else {
        return tex.to_owned();
    };
    let after = after.split_once('}').map_or("", |(_, a)| a);
    format!("{before}{after}")
}
