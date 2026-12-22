//! Command suggestions while typing `\` in a formula.

use crate::symbols::{ACCENTS, FUNCTIONS, SYMBOLS};

/// Structures: name, what is inserted (`|` marks where the caret goes), a hint of what it is.
const STRUCTURES: &[(&str, &str, &str)] = &[
    ("frac", "\\frac{|}{}", "a/b"),
    ("dfrac", "\\dfrac{|}{}", "a/b"),
    ("sqrt", "\\sqrt{|}", "√"),
    ("binom", "\\binom{|}{}", ""),
    ("left", "\\left(|\\right)", "( )"),
    ("text", "\\text{|}", ""),
    ("mathrm", "\\mathrm{|}", "x"),
    ("mathbf", "\\mathbf{|}", "𝐱"),
    ("mathit", "\\mathit{|}", "𝑥"),
    ("mathbb", "\\mathbb{|}", "ℝ"),
    ("mathcal", "\\mathcal{|}", "ℒ"),
    ("mathfrak", "\\mathfrak{|}", "𝔤"),
    ("boldsymbol", "\\boldsymbol{|}", "𝜷"),
    ("operatorname", "\\operatorname{|}", ""),
    ("overline", "\\overline{|}", "x̅"),
    ("underline", "\\underline{|}", "x̲"),
    ("overbrace", "\\overbrace{|}^{}", "⏞"),
    ("underbrace", "\\underbrace{|}_{}", "⏟"),
    ("overset", "\\overset{|}{}", ""),
    ("underset", "\\underset{|}{}", ""),
    ("xrightarrow", "\\xrightarrow{|}", "⟶"),
    ("tag", "\\tag{|}", ""),
    ("quad", "\\quad ", ""),
    ("displaystyle", "\\displaystyle ", ""),
    ("begin{cases}", "\\begin{cases}\n|\n\\end{cases}", "{"),
    ("begin{aligned}", "\\begin{aligned}\n|\n\\end{aligned}", ""),
    (
        "begin{pmatrix}",
        "\\begin{pmatrix}\n|\n\\end{pmatrix}",
        "( )",
    ),
    (
        "begin{bmatrix}",
        "\\begin{bmatrix}\n|\n\\end{bmatrix}",
        "[ ]",
    ),
    (
        "begin{vmatrix}",
        "\\begin{vmatrix}\n|\n\\end{vmatrix}",
        "| |",
    ),
    ("begin{matrix}", "\\begin{matrix}\n|\n\\end{matrix}", ""),
];

/// Commands offered first among those a query fits as well.
const COMMON: &[&str] = &[
    "frac", "sqrt", "sum", "int", "alpha", "beta", "gamma", "delta", "epsilon", "theta", "lambda",
    "mu", "pi", "rho", "sigma", "phi", "omega", "partial", "infty", "left", "text", "times",
    "cdot", "leq", "geq", "neq", "approx", "in", "to", "lim", "log", "ln", "exp", "sin", "cos",
    "hat", "bar", "vec",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    /// The command, without its backslash.
    pub name: &'static str,
    /// What replaces the typed `\` and letters.
    pub insert: String,
    /// Where the caret goes, in chars from the start of `insert`.
    pub caret: usize,
    /// The symbol, or a sketch of the structure; may be empty.
    pub shows: String,
}

fn suggestion(name: &'static str, template: &str, shows: String) -> Suggestion {
    let caret = template.chars().position(|c| c == '|');
    let len = template.chars().count();
    Suggestion {
        name,
        insert: template.replacen('|', "", 1),
        caret: caret.unwrap_or(len),
        shows,
    }
}

/// The commands starting with `query` (letters typed after `\`), at most `max`, the usual ones first.
/// Without any, those that hold the letters elsewhere.
pub fn suggest(query: &str, max: usize) -> Vec<Suggestion> {
    let structures = STRUCTURES
        .iter()
        .map(|(n, t, s)| suggestion(n, t, (*s).to_owned()));
    let symbols = SYMBOLS
        .iter()
        .map(|(n, c, _)| suggestion(n, &format!("\\{n}"), c.to_string()));
    let functions = FUNCTIONS
        .iter()
        .map(|(n, t, _)| suggestion(n, &format!("\\{n}"), (*t).to_owned()));
    let accents = ACCENTS
        .iter()
        .map(|(n, c)| suggestion(n, &format!("\\{n}{{|}}"), format!("x{c}")));
    let all: Vec<Suggestion> = structures
        .chain(symbols)
        .chain(functions)
        .chain(accents)
        .collect();
    let lower = query.to_lowercase();
    let rank = |s: &Suggestion| {
        let place = if s.name == query {
            0
        } else if s.name.starts_with(query) {
            1
        } else if s.name.to_lowercase().starts_with(&lower) {
            2
        } else {
            return None;
        };
        let common = COMMON.iter().position(|c| *c == s.name);
        Some((place, common.unwrap_or(COMMON.len()), s.name.len(), s.name))
    };
    let mut found: Vec<_> = all.iter().filter_map(|s| Some((rank(s)?, s))).collect();
    if found.is_empty() && query.len() > 1 {
        let inside = |s: &&Suggestion| s.name.to_lowercase().contains(&lower);
        found = all
            .iter()
            .filter(inside)
            .map(|s| ((3, 0, s.name.len(), s.name), s))
            .collect();
    }
    found.sort_by_key(|f| f.0);
    found
        .into_iter()
        .take(max)
        .map(|(_, s)| s.clone())
        .collect()
}

/// The `\command` being typed right before char `at`: where its backslash is, and the letters so far.
pub fn typed(chars: &[char], from: usize, at: usize) -> Option<(usize, String)> {
    let mut i = at.min(chars.len());
    while i > from && chars[i - 1].is_ascii_alphabetic() {
        i -= 1;
    }
    let slash = i.checked_sub(1).filter(|s| *s >= from)?;
    if chars[slash] != '\\' {
        return None;
    }
    // An even run of backslashes is line breaks, not the start of a command.
    let run = chars[from..=slash]
        .iter()
        .rev()
        .take_while(|c| **c == '\\')
        .count();
    (run % 2 == 1).then(|| (slash, chars[i..at].iter().collect()))
}
