//! LaTeX math to typst math markup.
//!
//! What a document contains never reaches typst as code. The output is made of three things only: calls
//! to functions named in this file, characters written as escapes (`\u{3b1}`), and string literals (the
//! content of `\text{…}`). [`is_safe`] checks exactly that; the property tests run it on arbitrary input.

use std::fmt;
use std::ops::Range;

use crate::symbols::{self, Class};

/// Longer formulas are refused: nobody writes them by hand, and layout time grows with length.
pub const MAX_CHARS: usize = 8_000;
/// How deep groups, fractions, scripts and environments can nest.
const MAX_DEPTH: usize = 32;
/// Cells in all the matrices and alignments of a formula.
const MAX_CELLS: usize = 1_500;

/// What a formula uses that can't be translated.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    UnknownCommand(String),
    UnknownEnvironment(String),
    /// `\newcommand`, `\def`…
    Macro,
    /// The command (or `^`, `_`) lacks what it applies to.
    MissingArgument(String),
    /// A `{` never closed.
    UnclosedGroup,
    /// A `}` with nothing to close.
    UnexpectedClose,
    UnclosedEnvironment(String),
    /// An `\end` that doesn't match the open `\begin`.
    UnexpectedEnd(String),
    /// `\left` or `\right` without a delimiter after it.
    MissingDelimiter(String),
    UnmatchedLeft,
    UnmatchedRight,
    DoubleSuperscript,
    DoubleSubscript,
    /// A `$` or `#` in the formula.
    UnexpectedChar(char),
    /// Too long, or nested too deep.
    TooComplex,
}

/// Why a formula can't be translated, and which chars of it are at fault.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MathError {
    pub kind: ErrorKind,
    pub range: Range<usize>,
}

impl fmt::Display for MathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::UnknownCommand(c) => write!(f, "unknown command {c}"),
            ErrorKind::UnknownEnvironment(e) => write!(f, "unknown environment {e}"),
            ErrorKind::Macro => write!(f, "macros aren't supported"),
            ErrorKind::MissingArgument(c) => write!(f, "nothing after {c}"),
            ErrorKind::UnclosedGroup => write!(f, "this {{ is never closed"),
            ErrorKind::UnexpectedClose => write!(f, "this }} closes nothing"),
            ErrorKind::UnclosedEnvironment(e) => write!(f, "\\begin{{{e}}} is never ended"),
            ErrorKind::UnexpectedEnd(e) => write!(f, "\\end{{{e}}} ends nothing"),
            ErrorKind::MissingDelimiter(c) => write!(f, "no delimiter after {c}"),
            ErrorKind::UnmatchedLeft => write!(f, "\\left without \\right"),
            ErrorKind::UnmatchedRight => write!(f, "\\right without \\left"),
            ErrorKind::DoubleSuperscript => write!(f, "two superscripts on the same symbol"),
            ErrorKind::DoubleSubscript => write!(f, "two subscripts on the same symbol"),
            ErrorKind::UnexpectedChar(c) => write!(f, "{c} can't be used here"),
            ErrorKind::TooComplex => write!(f, "the formula is too long or too deeply nested"),
        }
    }
}

impl std::error::Error for MathError {}

/// A translated formula.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Translated {
    /// typst math markup, to go between `$` signs.
    pub markup: String,
    /// The argument of `\label`, which isn't drawn.
    pub label: Option<String>,
    /// The argument of `\tag`: what is shown instead of the equation's number.
    pub tag: Option<String>,
    /// Several lines or columns without an environment around them (LaTeX needs an `aligned`).
    pub multiline: bool,
}

/// Translates LaTeX math (without its `$` signs).
pub fn translate(tex: &str) -> Result<Translated, MathError> {
    let chars: Vec<char> = tex.chars().collect();
    if chars.len() > MAX_CHARS {
        return Err(MathError {
            kind: ErrorKind::TooComplex,
            range: MAX_CHARS..chars.len(),
        });
    }
    let mut p = Parser {
        chars: &chars,
        i: 0,
        depth: 0,
        cells: 0,
        out: Translated::default(),
    };
    let rows = p.rows(&Until::End)?;
    let mut out = p.out;
    out.multiline = rows.len() > 1 || rows.iter().any(|r| r.len() > 1);
    out.markup = match rows.as_slice() {
        // Lines without an environment around them, as MathJax takes them.
        _ if out.multiline => aligned(&rows, true),
        [row] => row.first().cloned().unwrap_or_default(),
        _ => String::new(),
    };
    Ok(out)
}

/// Where a run of math ends.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Until {
    End,
    /// The `}` of the group opened at this char.
    Brace(usize),
    /// The `]` of an optional argument opened at this char.
    Bracket(usize),
    /// `\right` for the `\left` at these chars.
    Right(Range<usize>),
    /// `\end{name}` for the `\begin` at these chars.
    Environment(String, Range<usize>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tok {
    Char(char),
    /// Without the backslash; one char for `\,` and the like.
    Command(String),
    End,
}

struct Parser<'a> {
    chars: &'a [char],
    i: usize,
    depth: usize,
    cells: usize,
    out: Translated,
}

type Res<T> = Result<T, MathError>;

fn err<T>(kind: ErrorKind, range: Range<usize>) -> Res<T> {
    Err(MathError { kind, range })
}

/// A character of the formula, as a typst escape: it is a symbol, whatever it means in typst.
fn esc(c: char) -> String {
    format!("\\u{{{:x}}}", u32::from(c))
}

fn classed(c: char, class: Class) -> String {
    match class.name() {
        Some(name) => format!("class(\"{name}\",{})", esc(c)),
        None => esc(c),
    }
}

/// Text as a typst string literal.
pub fn literal(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Horizontal space, in em.
fn space(em: f64) -> String {
    format!("#h({em}em)")
}

/// An argument can't be left out: an empty string stands for nothing.
fn arg(s: String) -> String {
    if s.is_empty() { "\"\"".to_owned() } else { s }
}

/// Rows of an alignment: columns alternate between right and left, with a gap between pairs.
fn aligned(rows: &[Vec<String>], gaps: bool) -> String {
    let rows: Vec<String> = rows
        .iter()
        .map(|row| {
            let mut out = String::new();
            for (i, cell) in row.iter().enumerate() {
                if i > 0 {
                    out.push('&');
                    if gaps && i % 2 == 0 {
                        out.push_str(&space(2.0));
                    }
                }
                if !cell.is_empty() {
                    out.push_str(&format!("display({cell})"));
                }
            }
            arg(out)
        })
        .collect();
    format!("mat(delim:#none,row-gap:#0.6em,{})", rows.join(";"))
}

/// A grid of cells between delimiters.
fn matrix(rows: &[Vec<String>], options: &str) -> String {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    let rows: Vec<String> = rows
        .iter()
        .map(|row| {
            let mut cells: Vec<String> = row.iter().cloned().map(arg).collect();
            cells.resize(cols.max(1), arg(String::new()));
            cells.join(",")
        })
        .collect();
    format!("mat({options},{})", rows.join(";"))
}

/// Commands that take one argument and wrap it: LaTeX name, typst before and after.
fn wrapper(name: &str) -> Option<(&'static str, &'static str)> {
    Some(match name {
        "mathrm" | "rm" | "mathup" => ("upright(", ")"),
        "mathbf" | "bf" => ("bold(upright(", "))"),
        "boldsymbol" | "bm" | "pmb" | "mathbfit" => ("bold(", ")"),
        "mathit" | "it" => ("italic(", ")"),
        "mathbb" => ("bb(", ")"),
        "mathcal" | "cal" => ("cal(", ")"),
        "mathscr" => ("scr(", ")"),
        "mathfrak" => ("frak(", ")"),
        "mathsf" | "sf" => ("sans(", ")"),
        "mathtt" | "tt" => ("mono(", ")"),
        "overline" => ("overline(", ")"),
        "underline" => ("underline(", ")"),
        "cancel" => ("cancel(", ")"),
        "mathord" => ("class(\"normal\",", ")"),
        "mathbin" => ("class(\"binary\",", ")"),
        "mathrel" => ("class(\"relation\",", ")"),
        "mathop" => ("class(\"large\",", ")"),
        "mathopen" => ("class(\"opening\",", ")"),
        "mathclose" => ("class(\"closing\",", ")"),
        "mathpunct" => ("class(\"punctuation\",", ")"),
        "mathinner" => ("class(\"normal\",", ")"),
        _ => return None,
    })
}

/// Commands that change everything after them in their group.
fn switch(name: &str) -> Option<(&'static str, &'static str)> {
    Some(match name {
        "displaystyle" => ("display(", ")"),
        "textstyle" => ("inline(", ")"),
        "scriptstyle" => ("script(", ")"),
        "scriptscriptstyle" => ("sscript(", ")"),
        "rm" | "bf" | "it" | "cal" | "sf" | "tt" => return wrapper(name),
        _ => return None,
    })
}

/// The width of a spacing command, in em.
fn spacing(name: &str) -> Option<f64> {
    Some(match name {
        "," | "thinspace" => 0.167,
        ":" | ">" | "medspace" => 0.222,
        ";" | "thickspace" => 0.278,
        "!" | "negthinspace" => -0.167,
        " " | "\n" | "\t" | "space" | "nobreakspace" => 0.25,
        "enspace" => 0.5,
        "quad" => 1.0,
        "qquad" => 2.0,
        _ => return None,
    })
}

/// Text commands: typst before and after the string.
fn text_style(name: &str) -> Option<(&'static str, &'static str)> {
    Some(match name {
        "text" | "textrm" | "textnormal" | "textup" | "mbox" | "hbox" => ("", ""),
        "textbf" => ("bold(", ")"),
        "textit" | "emph" => ("italic(", ")"),
        "texttt" => ("mono(", ")"),
        "textsf" => ("sans(", ")"),
        _ => return None,
    })
}

/// `\big` and friends: the height in em and the class of what they size.
fn big(name: &str) -> Option<(f64, Class)> {
    let (base, class) = match name.strip_suffix(['l', 'r', 'm']) {
        Some(b) if matches!(b, "big" | "Big" | "bigg" | "Bigg") => (
            b,
            match name.chars().last() {
                Some('l') => Class::Opening,
                Some('r') => Class::Closing,
                _ => Class::Relation,
            },
        ),
        _ => (name, Class::Normal),
    };
    let size = match base {
        "big" => 1.2,
        "Big" => 1.8,
        "bigg" => 2.4,
        "Bigg" => 3.0,
        _ => return None,
    };
    Some((size, class))
}

/// The char for one typed in a formula, with its class.
fn plain(c: char) -> (char, Class) {
    match c {
        '-' => ('−', Class::Own),
        '*' => ('∗', Class::Own),
        '/' => ('/', Class::Normal),
        '|' => ('|', Class::Normal),
        c => (c, Class::Own),
    }
}

impl Parser<'_> {
    /// The token at the caret and the chars it takes, leaving the caret before it. Skips blanks and
    /// comments first.
    fn peek(&mut self) -> (Tok, Range<usize>) {
        loop {
            match self.chars.get(self.i) {
                Some('%') => {
                    while self.chars.get(self.i).is_some_and(|c| *c != '\n') {
                        self.i += 1;
                    }
                }
                Some(c) if c.is_whitespace() || c.is_control() => self.i += 1,
                _ => break,
            }
        }
        let start = self.i;
        let Some(c) = self.chars.get(start) else {
            return (Tok::End, start..start);
        };
        if *c != '\\' {
            return (Tok::Char(*c), start..start + 1);
        }
        let len = self.chars[start + 1..]
            .iter()
            .take_while(|c| c.is_ascii_alphabetic())
            .count();
        let end = (start + 1 + len.max(1)).min(self.chars.len());
        let name: String = self.chars[start + 1..end].iter().collect();
        (Tok::Command(name), start..end)
    }

    fn next(&mut self) -> (Tok, Range<usize>) {
        let (t, r) = self.peek();
        self.i = r.end;
        (t, r)
    }

    fn source(&self, r: &Range<usize>) -> String {
        self.chars[r.clone()].iter().collect()
    }

    /// Runs `f` one level deeper.
    fn nested<T>(&mut self, at: &Range<usize>, f: impl FnOnce(&mut Self) -> Res<T>) -> Res<T> {
        if self.depth >= MAX_DEPTH {
            return err(ErrorKind::TooComplex, at.clone());
        }
        self.depth += 1;
        let out = f(self);
        self.depth -= 1;
        out
    }

    /// Rows and cells up to `until`, which is consumed.
    fn rows(&mut self, until: &Until) -> Res<Vec<Vec<String>>> {
        let mut rows = vec![Vec::new()];
        loop {
            let cell = self.list(until)?;
            self.cells += 1;
            if self.cells > MAX_CELLS {
                return err(ErrorKind::TooComplex, self.i..self.i);
            }
            if let Some(row) = rows.last_mut() {
                row.push(cell);
            }
            match self.peek() {
                (Tok::Char('&'), r) => self.i = r.end,
                (Tok::Command(c), r) if is_newline(&c) => {
                    self.i = r.end;
                    self.row_gap();
                    rows.push(Vec::new());
                }
                _ => break,
            }
        }
        self.close(until)?;
        // `\\` after the last row doesn't start another.
        if rows.len() > 1
            && rows
                .last()
                .is_some_and(|r| r.iter().all(String::is_empty) && r.len() <= 1)
        {
            rows.pop();
        }
        Ok(rows)
    }

    /// Skips the `*` and `[2pt]` that can follow `\\`.
    fn row_gap(&mut self) {
        if self.chars.get(self.i) == Some(&'*') {
            self.i += 1;
        }
        if self.chars.get(self.i) == Some(&'[')
            && let Some(len) = self.chars[self.i..].iter().take(16).position(|c| *c == ']')
            && self.chars[self.i + 1..self.i + len]
                .iter()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ' '))
        {
            self.i += len + 1;
        }
    }

    /// Consumes what ends `until`; an error when something else is there.
    fn close(&mut self, until: &Until) -> Res<()> {
        let (tok, r) = self.next();
        match until {
            Until::End => Ok(()),
            Until::Brace(open) if tok != Tok::Char('}') => {
                err(ErrorKind::UnclosedGroup, *open..open + 1)
            }
            Until::Bracket(open) if tok != Tok::Char(']') => {
                err(ErrorKind::UnclosedGroup, *open..open + 1)
            }
            Until::Right(open) if tok != Tok::Command("right".into()) => {
                err(ErrorKind::UnmatchedLeft, open.clone())
            }
            Until::Environment(name, open) => {
                if tok != Tok::Command("end".into()) {
                    return err(ErrorKind::UnclosedEnvironment(name.clone()), open.clone());
                }
                let end = self.name(&r)?;
                if end != *name {
                    return err(ErrorKind::UnexpectedEnd(end), r.start..self.i);
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Math up to the end of the cell or group (not consumed).
    fn list(&mut self, until: &Until) -> Res<String> {
        let mut out = String::new();
        loop {
            let (tok, r) = self.peek();
            match &tok {
                Tok::End | Tok::Char('&') => return Ok(out),
                Tok::Char('}') => {
                    if matches!(until, Until::End) {
                        return err(ErrorKind::UnexpectedClose, r);
                    }
                    return Ok(out);
                }
                Tok::Char(']') if matches!(until, Until::Bracket(_)) => return Ok(out),
                Tok::Command(c) if is_newline(c) => return Ok(out),
                Tok::Command(c) if c == "right" => {
                    if matches!(until, Until::Right(_)) {
                        return Ok(out);
                    }
                    return err(ErrorKind::UnmatchedRight, r);
                }
                Tok::Command(c) if c == "end" => {
                    if matches!(until, Until::End) {
                        self.i = r.end;
                        let name = self.name(&r)?;
                        return err(ErrorKind::UnexpectedEnd(name), r.start..self.i);
                    }
                    return Ok(out);
                }
                Tok::Command(c) => {
                    if let Some((open, close)) = switch(c) {
                        self.i = r.end;
                        let rest = self.nested(&r, |p| p.list(until))?;
                        if !rest.is_empty() {
                            out.push_str(&format!("{open}{rest}{close}"));
                        }
                        return Ok(out);
                    }
                    out.push_str(&self.scripted()?);
                }
                Tok::Char(_) => out.push_str(&self.scripted()?),
            }
        }
    }

    /// An atom with its primes, superscript and subscript.
    fn scripted(&mut self) -> Res<String> {
        let (tok, at) = self.peek();
        let mut base = match &tok {
            Tok::Char('^' | '_' | '\'') => String::new(),
            _ => self.atom()?,
        };
        // Braces take their label as an argument.
        let brace = match &tok {
            Tok::Command(c) if c == "underbrace" || c == "underbracket" => Some('_'),
            Tok::Command(c) if c == "overbrace" || c == "overbracket" => Some('^'),
            _ => None,
        };
        let (mut sup, mut sub): (Option<String>, Option<String>) = (None, None);
        let mut primes = String::new();
        loop {
            let (tok, r) = self.peek();
            match &tok {
                Tok::Char('\'') => {
                    if sup.is_some() {
                        return err(ErrorKind::DoubleSuperscript, r);
                    }
                    self.i = r.end;
                    primes.push_str(&esc('′'));
                }
                Tok::Char(c @ ('^' | '_')) => {
                    self.i = r.end;
                    let slot = if *c == '^' { &mut sup } else { &mut sub };
                    if slot.is_some() {
                        let kind = if *c == '^' {
                            ErrorKind::DoubleSuperscript
                        } else {
                            ErrorKind::DoubleSubscript
                        };
                        return err(kind, r);
                    }
                    *slot = Some(self.argument(&r)?);
                }
                Tok::Command(c) if c == "limits" => {
                    self.i = r.end;
                    base = format!("limits({})", arg(base));
                }
                Tok::Command(c) if c == "nolimits" => {
                    self.i = r.end;
                    base = format!("scripts({})", arg(base));
                }
                _ => break,
            }
        }
        if !primes.is_empty() {
            sup = Some(primes + &sup.unwrap_or_default());
        }
        if let Some(side) = brace {
            let slot = if side == '_' { &mut sub } else { &mut sup };
            if let Some(label) = slot.take()
                && let Some(open) = base.strip_suffix(')')
            {
                base = format!("{open},{label})");
            }
        }
        if sup.is_none() && sub.is_none() {
            return Ok(base);
        }
        let mut args = arg(base);
        if let Some(s) = sup {
            args.push_str(&format!(",t:{}", arg(s)));
        }
        if let Some(s) = sub {
            args.push_str(&format!(",b:{}", arg(s)));
        }
        let _ = at;
        Ok(format!("attach({args})"))
    }

    /// The argument of a command: a group, or one atom. `of` is the command.
    fn argument(&mut self, of: &Range<usize>) -> Res<String> {
        let (tok, r) = self.peek();
        let missing = || err(ErrorKind::MissingArgument(self.source(of)), of.clone());
        match &tok {
            Tok::End | Tok::Char('}' | '&' | '^' | '_') => missing(),
            Tok::Command(c) if is_newline(c) || c == "right" || c == "end" => missing(),
            Tok::Char('{') => {
                self.i = r.end;
                self.group(&r)
            }
            _ => self.nested(&r, Self::atom).map(arg),
        }
    }

    /// The rest of a group whose `{` (at `open`) was read.
    fn group(&mut self, open: &Range<usize>) -> Res<String> {
        let until = Until::Brace(open.start);
        self.nested(open, |p| {
            let mut s = p.list(&until)?;
            // `&` and `\\` mean nothing in a plain group.
            let (tok, r) = p.peek();
            match tok {
                Tok::Char('&') => return err(ErrorKind::UnexpectedChar('&'), r),
                Tok::Command(c) if is_newline(&c) => {
                    // Lines in a group, as in `\substack`.
                    p.i = r.end;
                    p.row_gap();
                    let mut rows = vec![vec![s]];
                    rows.extend(p.rows(&until)?);
                    return Ok(aligned(&rows, true));
                }
                _ => {}
            }
            p.close(&until)?;
            s = arg(s);
            Ok(s)
        })
    }

    /// An optional argument in brackets.
    fn optional(&mut self) -> Res<Option<String>> {
        let (tok, r) = self.peek();
        if tok != Tok::Char('[') {
            return Ok(None);
        }
        self.i = r.end;
        let until = Until::Bracket(r.start);
        self.nested(&r, |p| {
            let s = p.list(&until)?;
            p.close(&until)?;
            Ok(Some(arg(s)))
        })
    }

    /// The raw source of a `{…}` argument, and where it is.
    fn raw(&mut self, of: &Range<usize>) -> Res<Range<usize>> {
        let (tok, r) = self.peek();
        if tok != Tok::Char('{') {
            return err(ErrorKind::MissingArgument(self.source(of)), of.clone());
        }
        let mut depth = 0;
        let mut i = r.start;
        while let Some(c) = self.chars.get(i) {
            match c {
                '\\' => i += 1,
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            i += 1;
            if depth == 0 {
                self.i = i.min(self.chars.len());
                return Ok(r.end..self.i - 1);
            }
        }
        err(ErrorKind::UnclosedGroup, r)
    }

    /// The name in `{…}` after `\begin` or `\end`.
    fn name(&mut self, of: &Range<usize>) -> Res<String> {
        let r = self.raw(of)?;
        Ok(self.source(&r).trim().to_owned())
    }

    /// `\text{…}`: a string, with the math between `$` signs in it.
    fn text(&mut self, of: &Range<usize>) -> Res<String> {
        let r = self.raw(of)?;
        let mut out = String::new();
        let mut text = String::new();
        let mut i = r.start;
        let flush = |text: &mut String, out: &mut String| {
            if text.is_empty() {
                return;
            }
            // Blanks at the ends count, and typst would drop them.
            let inner = text.trim_matches(' ');
            if inner.is_empty() || text.starts_with(' ') {
                out.push_str(&space(0.25));
            }
            if !inner.is_empty() {
                out.push_str(&literal(inner));
                if text.ends_with(' ') {
                    out.push_str(&space(0.25));
                }
            }
            text.clear();
        };
        while i < r.end {
            let c = self.chars[i];
            i += 1;
            match c {
                '$' => {
                    let close = (i..r.end).find(|&j| self.chars[j] == '$');
                    let Some(close) = close else {
                        return err(ErrorKind::UnexpectedChar('$'), i - 1..i);
                    };
                    flush(&mut text, &mut out);
                    let mut inner = Parser {
                        chars: &self.chars[..close],
                        i,
                        depth: self.depth + 1,
                        cells: self.cells,
                        out: Translated::default(),
                    };
                    if inner.depth >= MAX_DEPTH {
                        return err(ErrorKind::TooComplex, i..close);
                    }
                    let math = inner.list(&Until::End)?;
                    let (tok, at) = inner.peek();
                    if tok != Tok::End {
                        let c = self.chars[at.start];
                        return err(ErrorKind::UnexpectedChar(c), at);
                    }
                    self.cells = inner.cells;
                    out.push_str(&math);
                    i = close + 1;
                }
                '\\' => {
                    let start = i - 1;
                    let Some(&c) = self.chars[..r.end].get(i) else {
                        break;
                    };
                    i += 1;
                    match c {
                        '%' | '$' | '#' | '_' | '&' | '{' | '}' => text.push(c),
                        ' ' | ',' | ';' | ':' => text.push(' '),
                        '\\' => text.push(' '),
                        _ => {
                            let len = self.chars[i..r.end]
                                .iter()
                                .take_while(|c| c.is_ascii_alphabetic())
                                .count();
                            let at = start..i + len;
                            return err(ErrorKind::UnknownCommand(self.source(&at)), at);
                        }
                    }
                }
                '{' | '}' => {}
                '~' => text.push('\u{a0}'),
                c if c.is_whitespace() || c.is_control() => {
                    if !text.ends_with(' ') {
                        text.push(' ');
                    }
                }
                c => text.push(c),
            }
        }
        flush(&mut text, &mut out);
        Ok(out)
    }

    /// The delimiter after `\left`, `\big`…: its char, or `None` for `.`.
    fn delimiter(&mut self, of: &Range<usize>) -> Res<Option<char>> {
        let (tok, r) = self.peek();
        let c = match &tok {
            Tok::Char('.') => None,
            Tok::Char('<') => Some('⟨'),
            Tok::Char('>') => Some('⟩'),
            Tok::Char(c @ ('(' | ')' | '[' | ']' | '|' | '/')) => Some(*c),
            Tok::Command(c) => match c.as_str() {
                "{" => Some('{'),
                "}" => Some('}'),
                "|" => Some('‖'),
                "backslash" => Some('\\'),
                name => match symbols::symbol(name) {
                    Some((c, Class::Opening | Class::Closing)) => Some(c),
                    Some((c @ ('|' | '‖' | '↑' | '↓' | '↕' | '⇑' | '⇓' | '⇕'), _)) => {
                        Some(c)
                    }
                    _ => {
                        return err(ErrorKind::MissingDelimiter(self.source(of)), of.clone());
                    }
                },
            },
            _ => return err(ErrorKind::MissingDelimiter(self.source(of)), of.clone()),
        };
        self.i = r.end;
        Ok(c)
    }

    /// One symbol, group or command with its arguments, without scripts.
    fn atom(&mut self) -> Res<String> {
        let (tok, r) = self.next();
        let name = match tok {
            Tok::End => return Ok(String::new()),
            Tok::Char('{') => {
                let (tok, _) = self.peek();
                // `{,}` is a comma without the space after it.
                if let Tok::Char(c @ (',' | '.' | ':')) = tok
                    && self.chars.get(self.i + 1) == Some(&'}')
                {
                    self.i += 2;
                    return Ok(classed(c, Class::Normal));
                }
                return self.group(&r);
            }
            Tok::Char(c @ ('$' | '#' | '&')) => return err(ErrorKind::UnexpectedChar(c), r),
            Tok::Char('~') => return Ok(space(0.25)),
            Tok::Char(c) => {
                let (c, class) = plain(c);
                return Ok(classed(c, class));
            }
            Tok::Command(name) => name,
        };
        if let Some(em) = spacing(&name) {
            return Ok(space(em));
        }
        if let Some((c, class)) = symbols::symbol(&name) {
            return Ok(classed(c, class));
        }
        if let Some((text, limits)) = symbols::function(&name) {
            return Ok(function(text, limits));
        }
        if let Some(c) = symbols::accent(&name) {
            let body = self.argument(&r)?;
            return Ok(format!("accent({body},{})", esc(c)));
        }
        if let Some((open, close)) = wrapper(&name) {
            let body = self.argument(&r)?;
            return Ok(format!("{open}{body}{close}"));
        }
        if let Some((open, close)) = text_style(&name) {
            let body = self.text(&r)?;
            return Ok(if open.is_empty() || body.is_empty() {
                body
            } else {
                format!("{open}{body}{close}")
            });
        }
        if let Some((em, class)) = big(&name) {
            let Some(c) = self.delimiter(&r)? else {
                return Ok(String::new());
            };
            let class = class.name().unwrap_or("normal");
            return Ok(format!("class(\"{class}\",lr(size:#{em}em,{}))", esc(c)));
        }
        Ok(match name.as_str() {
            "" => return err(ErrorKind::UnknownCommand("\\".into()), r),
            "%" | "$" | "#" | "_" | "&" => {
                name.chars().map(|c| classed(c, Class::Normal)).collect()
            }
            "{" => esc('{'),
            "}" => esc('}'),
            "|" => classed('‖', Class::Normal),
            "frac" | "dfrac" | "tfrac" | "cfrac" => {
                let a = self.argument(&r)?;
                let b = self.argument(&r)?;
                match name.as_str() {
                    "frac" => format!("frac({a},{b})"),
                    "tfrac" => format!("inline(frac({a},{b}))"),
                    _ => format!("display(frac({a},{b}))"),
                }
            }
            "binom" | "dbinom" | "tbinom" => {
                let a = self.argument(&r)?;
                let b = self.argument(&r)?;
                match name.as_str() {
                    "binom" => format!("binom({a},{b})"),
                    "tbinom" => format!("inline(binom({a},{b}))"),
                    _ => format!("display(binom({a},{b}))"),
                }
            }
            "sqrt" => {
                let index = self.optional()?;
                let body = self.argument(&r)?;
                match index {
                    Some(n) => format!("root({n},{body})"),
                    None => format!("sqrt({body})"),
                }
            }
            "overbrace" | "underbrace" | "overbracket" | "underbracket" => {
                let body = self.argument(&r)?;
                format!("{name}({body})")
            }
            "stackrel" | "overset" => {
                let over = self.argument(&r)?;
                let base = self.argument(&r)?;
                format!("attach(limits({base}),t:{over})")
            }
            "underset" => {
                let under = self.argument(&r)?;
                let base = self.argument(&r)?;
                format!("attach(limits({base}),b:{under})")
            }
            "xrightarrow" | "xleftarrow" => {
                let under = self.optional()?;
                let over = self.argument(&r)?;
                let arrow = esc(if name == "xrightarrow" { '→' } else { '←' });
                let pad = space(0.4);
                let under = under.map_or(String::new(), |u| format!(",b:{pad}{u}{pad}"));
                format!("attach(limits(stretch({arrow})),t:{pad}{over}{pad}{under})")
            }
            "substack" => {
                let (tok, open) = self.next();
                if tok != Tok::Char('{') {
                    return err(ErrorKind::MissingArgument("\\substack".into()), r);
                }
                let rows = self.nested(&r, |p| p.rows(&Until::Brace(open.start)))?;
                matrix(&rows, "delim:#none,row-gap:#0.3em")
            }
            "left" => self.left_right(&r)?,
            "middle" => {
                let c = self.delimiter(&r)?;
                c.map_or(String::new(), |c| format!("mid({})", esc(c)))
            }
            "begin" => self.environment(&r)?,
            "operatorname" => {
                let limits = self.chars.get(self.i) == Some(&'*');
                if limits {
                    self.i += 1;
                }
                let arg = self.raw(&r)?;
                let text: String = self
                    .source(&arg)
                    .replace("\\,", " ")
                    .chars()
                    .filter(|c| !matches!(c, '\\' | '{' | '}'))
                    .collect();
                if text.trim().is_empty() {
                    return err(ErrorKind::MissingArgument("\\operatorname".into()), r);
                }
                function(text.trim(), limits)
            }
            "bmod" => format!("class(\"binary\",{})", literal("mod")),
            "pmod" | "pod" => {
                let body = self.argument(&r)?;
                let word = if name == "pmod" {
                    format!("{}{}", literal("mod"), space(0.33))
                } else {
                    String::new()
                };
                format!("{}{}{word}{body}{}", space(1.0), esc('('), esc(')'))
            }
            "not" => {
                let (tok, at) = self.next();
                let c = match &tok {
                    Tok::Char(c) => Some(*c),
                    Tok::Command(c) => symbols::symbol(c).map(|(c, _)| c),
                    Tok::End => None,
                };
                match c.and_then(symbols::negated) {
                    Some(c) => esc(c),
                    None if tok == Tok::End => {
                        return err(ErrorKind::MissingArgument("\\not".into()), r);
                    }
                    None => {
                        let at = r.start..at.end;
                        return err(ErrorKind::UnknownCommand(self.source(&at)), at);
                    }
                }
            }
            "hspace" | "mspace" | "kern" | "mkern" => {
                let at = self.raw(&r)?;
                match length(&self.source(&at)) {
                    Some(em) => space(em),
                    None => return err(ErrorKind::MissingArgument(self.source(&r)), r),
                }
            }
            "label" => {
                self.out.label = Some(self.name(&r)?);
                String::new()
            }
            "tag" => {
                let star = self.chars.get(self.i) == Some(&'*');
                self.i += usize::from(star);
                let tag = self.name(&r)?;
                self.out.tag = Some(if star { tag } else { format!("({tag})") });
                String::new()
            }
            // Numbering is the document's, and layout hints are typst's.
            "nonumber" | "notag" | "nolimits" | "limits" | "hline" | "allowbreak" | "relax" => {
                String::new()
            }
            "newcommand" | "renewcommand" | "def" | "DeclareMathOperator" | "let" => {
                return err(ErrorKind::Macro, r);
            }
            _ => return err(ErrorKind::UnknownCommand(self.source(&r)), r),
        })
    }

    /// `\left( … \right)`, after `\left`.
    fn left_right(&mut self, at: &Range<usize>) -> Res<String> {
        let open = self.delimiter(at)?;
        let until = Until::Right(at.clone());
        let body = self.nested(at, |p| p.list(&until))?;
        let (tok, r) = self.peek();
        match tok {
            Tok::Char('&') => return err(ErrorKind::UnmatchedLeft, at.clone()),
            Tok::Command(c) if is_newline(&c) => {
                return err(ErrorKind::UnmatchedLeft, at.clone());
            }
            _ => {}
        }
        self.close(&until)?;
        let close = self.delimiter(&r)?;
        // Without a delimiter, an empty space keeps the last symbol inside from being stretched.
        let side =
            |c: Option<char>, class: Class| c.map_or_else(|| space(0.0), |c| classed(c, class));
        Ok(format!(
            "lr({}{body}{})",
            side(open, Class::Opening),
            side(close, Class::Closing)
        ))
    }

    /// `\begin{name} … \end{name}`, after `\begin`.
    fn environment(&mut self, at: &Range<usize>) -> Res<String> {
        let name = self.name(at)?;
        let whole = at.start..self.i;
        let mut bare = name.strip_suffix('*').unwrap_or(&name);
        let delims = match bare {
            "matrix" | "smallmatrix" => Some("none"),
            "pmatrix" => Some("(\"(\",\")\")"),
            "bmatrix" => Some("(\"[\",\"]\")"),
            "Bmatrix" => Some("(\"{\",\"}\")"),
            "vmatrix" => Some("(\"|\",\"|\")"),
            "Vmatrix" => Some("(\"‖\",\"‖\")"),
            _ => None,
        };
        let mut columns = None;
        match bare {
            _ if delims.is_some() => {}
            "array" => {
                let r = self.raw(at)?;
                columns = Some(self.source(&r));
            }
            "alignat" | "alignedat" => {
                self.raw(at)?;
                bare = "alignat";
            }
            "aligned" => {
                // The vertical position: `[t]`.
                self.optional()?;
            }
            "cases" | "dcases" | "rcases" | "align" | "split" | "eqnarray" | "gather"
            | "gathered" | "multline" | "equation" | "flalign" => {}
            _ => return err(ErrorKind::UnknownEnvironment(name), whole),
        }
        let hline = |p: &mut Self| {
            let (tok, r) = p.peek();
            if tok == Tok::Command("hline".into()) {
                p.i = r.end;
            }
        };
        hline(self);
        let until = Until::Environment(name.clone(), whole.clone());
        let rows = self.nested(&whole, |p| p.rows(&until))?;
        if let Some(d) = delims {
            return Ok(matrix(&rows, &format!("delim:#{d}")));
        }
        Ok(match bare {
            "cases" | "dcases" | "rcases" => {
                let delim = if bare == "rcases" {
                    "(none,\"}\")"
                } else {
                    "(\"{\",none)"
                };
                let rows: Vec<Vec<String>> = if bare == "dcases" {
                    let display = |c: &String| match c.is_empty() {
                        true => String::new(),
                        false => format!("display({c})"),
                    };
                    rows.iter()
                        .map(|r| r.iter().map(display).collect())
                        .collect()
                } else {
                    rows
                };
                matrix(
                    &rows,
                    &format!("delim:#{delim},align:#left,column-gap:#1em"),
                )
            }
            "array" => array(&rows, &columns.unwrap_or_default()),
            "alignat" => aligned(&rows, false),
            "eqnarray" => {
                // Three columns: right, centre, left.
                let rows: Vec<Vec<String>> = rows
                    .iter()
                    .map(|r| {
                        let mut it = r.iter();
                        let first = it.next().cloned().unwrap_or_default();
                        vec![first, it.map(String::as_str).collect()]
                    })
                    .collect();
                aligned(&rows, true)
            }
            _ => aligned(&rows, true),
        })
    }
}

/// An `array` with the alignment of each column (`l`, `c`, `r`) and its vertical lines (`|`).
fn array(rows: &[Vec<String>], spec: &str) -> String {
    let mut aligns = Vec::new();
    let mut lines = Vec::new();
    for c in spec.chars() {
        match c {
            'l' | 'c' | 'r' => aligns.push(c),
            '|' if !aligns.is_empty() => lines.push(aligns.len()),
            _ => {}
        }
    }
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
    let rows: Vec<Vec<String>> = rows
        .iter()
        .map(|row| {
            row.iter()
                .enumerate()
                .map(|(i, c)| match aligns.get(i) {
                    // An alignment point after or before the cell pulls it right or left.
                    Some('r') => format!("{}&", arg(c.clone())),
                    Some('l') => format!("&{}", arg(c.clone())),
                    _ => c.clone(),
                })
                .collect()
        })
        .collect();
    lines.retain(|l| *l < cols);
    lines.dedup();
    let lines: Vec<String> = lines.iter().map(|l| format!("{l},")).collect();
    let augment = if lines.is_empty() {
        String::new()
    } else {
        format!(",augment:#(vline:({}))", lines.concat())
    };
    matrix(&rows, &format!("delim:#none,column-gap:#1em{augment}"))
}

fn function(text: &str, limits: bool) -> String {
    let limits = if limits { ",limits:#true" } else { "" };
    format!("op({}{limits})", literal(text))
}

fn is_newline(command: &str) -> bool {
    matches!(command, "\\" | "cr" | "newline")
}

/// A TeX length in em, within reason.
fn length(s: &str) -> Option<f64> {
    let s = s.trim();
    let split = s.find(|c: char| c.is_ascii_alphabetic())?;
    let n: f64 = s[..split].trim().parse().ok()?;
    let em = match s[split..].trim() {
        "em" => n,
        "ex" => n * 0.43,
        "mu" => n / 18.0,
        "pt" | "bp" => n / 10.0,
        "mm" => n * 0.2845,
        "cm" => n * 2.845,
        "in" => n * 7.227,
        _ => return None,
    };
    let em = (em * 1000.0).round() / 1000.0;
    (em.abs() <= 50.0).then_some(em)
}

/// Every name the markup can hold outside string literals.
const NAMES: &[&str] = &[
    "accent",
    "align",
    "attach",
    "augment",
    "b",
    "bb",
    "binom",
    "bold",
    "cal",
    "cancel",
    "class",
    "column",
    "delim",
    "display",
    "em",
    "frac",
    "frak",
    "gap",
    "h",
    "inline",
    "italic",
    "left",
    "limits",
    "lr",
    "mat",
    "mid",
    "mono",
    "none",
    "op",
    "overbrace",
    "overbracket",
    "overline",
    "root",
    "row",
    "sans",
    "scr",
    "script",
    "scripts",
    "size",
    "sqrt",
    "sscript",
    "stretch",
    "t",
    "true",
    "underbrace",
    "underbracket",
    "underline",
    "upright",
    "vline",
];

/// Whether markup holds only what [`translate`] writes: the functions above and their options, numbers,
/// escaped characters and string literals. Nothing else can come out, whatever the formula says.
pub fn is_safe(markup: &str) -> bool {
    let c: Vec<char> = markup.chars().collect();
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '"' => {
                i += 1;
                loop {
                    match c.get(i) {
                        Some('"') => break,
                        Some('\\') if matches!(c.get(i + 1), Some('"' | '\\')) => i += 1,
                        Some('\\') | None => return false,
                        Some(ch) if ch.is_control() => return false,
                        Some(_) => {}
                    }
                    i += 1;
                }
                i += 1;
            }
            '\\' => {
                if c.get(i + 1..i + 3) != Some(&['u', '{']) {
                    return false;
                }
                let digits = c[i + 3..]
                    .iter()
                    .take_while(|d| d.is_ascii_hexdigit())
                    .count();
                if !(1..=6).contains(&digits) || c.get(i + 3 + digits) != Some(&'}') {
                    return false;
                }
                i += digits + 4;
            }
            ch if ch.is_ascii_alphabetic() => {
                let len = c[i..]
                    .iter()
                    .take_while(|d| d.is_ascii_alphabetic())
                    .count();
                let word: String = c[i..i + len].iter().collect();
                if !NAMES.contains(&word.as_str()) {
                    return false;
                }
                i += len;
            }
            ch if ch.is_ascii_digit() || "(),;:&#.-".contains(ch) => i += 1,
            _ => return false,
        }
    }
    true
}
