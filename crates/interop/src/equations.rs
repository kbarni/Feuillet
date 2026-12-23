//! Equations coming in: Word's, OpenDocument's and a web page's, as LaTeX.
//!
//! craft's flow holds an equation as one line of text, which doesn't always say where an operand ends:
//! `∏(1-x)` and `∏1-x` are written the same. So equations are read from their structure before the file
//! becomes a flow, and the flow carries a mark (a word and a number) that stands for each one's LaTeX.

use std::collections::HashMap;
use std::sync::OnceLock;

use craft_math::math::{self, Arg, MAX_DEPTH, MNode, MRun, MScr, MSty, math_alnum};
use craft_math::{math_latex, math_symbols, math_tree, mathml};
use craft_wordmodel::para::InlineObject;
use feuillet_math::ErrorKind;

const MARK: &str = "QXFEUILLETTEX";
/// Stands where an operand was, so its empty braces can be told from others.
const TAKEN: char = '\u{e9a2}';

/// The LaTeX of the equations of a file, in the order of their marks.
#[derive(Debug, Default)]
pub struct Equations(Vec<String>);

impl Equations {
    /// Keeps an equation, and gives what stands for it.
    fn mark(&mut self, tex: String) -> String {
        self.0.push(tex);
        format!("{MARK}{}", self.0.len() - 1)
    }

    /// The same as a MathML element.
    pub fn mathml(&mut self, tex: String, display: bool) -> String {
        let display = if display { "block" } else { "inline" };
        let mark = self.mark(tex);
        format!(
            "<math xmlns=\"http://www.w3.org/1998/Math/MathML\" display=\"{display}\"><mi>{mark}</mi></math>"
        )
    }

    /// The LaTeX of an equation of the flow.
    pub fn tex(&self, linear: &str) -> String {
        let marked = linear.split_once(MARK).and_then(|(_, rest)| {
            let end = rest.find(|c: char| !c.is_ascii_digit());
            let n: usize = rest[..end.unwrap_or(rest.len())].parse().ok()?;
            self.0.get(n)
        });
        match marked {
            Some(tex) => tex.clone(),
            None => latex(math::parse_linear(linear)),
        }
    }

    /// Marks the equations of a Word document, notes and text boxes included.
    pub fn of_word(doc: &mut craft_wordmodel::Document) -> Self {
        let mut all = Self::default();
        let wants = |o: &InlineObject| matches!(o, InlineObject::Equation { .. });
        doc.objects_mut(&wants, &mut |o| {
            if let InlineObject::Equation { linear, math, .. } = o {
                let nodes = if math.nodes.is_empty() {
                    math::parse_linear(linear)
                } else {
                    math.nodes.clone()
                };
                *linear = all.mark(latex(nodes));
            }
        });
        all
    }

    /// Marks the formulas of an OpenDocument file: each is a document of its own in the package. `None`
    /// when there are none.
    pub fn of_odt(bytes: &[u8]) -> Option<(Vec<u8>, Self)> {
        use craft_odf::{Limits, Package, PackageWriter};
        let mut pkg = Package::open(bytes, &Limits::default()).ok()?;
        let names: Vec<String> = pkg.names().map(str::to_owned).collect();
        let mut all = Self::default();
        let mut w = PackageWriter::new(&pkg.mimetype()?);
        for name in names.iter().filter(|n| *n != "mimetype") {
            let Some(mut data) = pkg.read(name).ok()? else {
                continue;
            };
            if name == craft_odf::MANIFEST_PATH {
                w.manifest_xml(String::from_utf8_lossy(&data).into_owned());
                continue;
            }
            if name.ends_with("/content.xml")
                && let Ok(xml) = std::str::from_utf8(&data)
                && let Some((tex, display)) = of_mathml(xml)
            {
                data = all.mathml(tex, display).into_bytes();
            }
            w.file(name, "", &data);
        }
        (!all.0.is_empty()).then_some(())?;
        Some((w.finish().ok()?, all))
    }
}

/// The LaTeX of the first MathML element in some XML, and whether it stands on its own.
pub fn of_mathml(xml: &str) -> Option<(String, bool)> {
    let el = mathml::parse(xml)?;
    let tex = latex(mathml::to_tree(&el));
    let display = el
        .attrs
        .iter()
        .any(|(k, v)| k == "display" && v.eq_ignore_ascii_case("block"));
    (!tex.is_empty()).then_some((tex, display))
}

/// An equation as LaTeX that Feuillet reads, when it can be written so.
fn latex(nodes: Arg) -> String {
    let mut nodes = open(nodes, 0);
    let number = number(&mut nodes);
    let mut tex = math_latex::to_latex(&nodes)
        .replace(&format!(" {{{TAKEN}}}"), " ")
        .replace(&format!("{{{TAKEN}}}"), "");
    tex = environments(&stretched(&tex));
    // craft names a few symbols in its own way: those are written as they are.
    for _ in 0..64 {
        let Err(e) = feuillet_math::translate(&tex) else {
            break;
        };
        let ErrorKind::UnknownCommand(name) = &e.kind else {
            break;
        };
        let Some(c) = math_symbols::symbol(name.trim_start_matches('\\')) else {
            break;
        };
        let shown = match c {
            '\u{2009}' | '\u{200a}' => "\\,".to_owned(),
            '\u{205f}' => "\\:".to_owned(),
            '\u{2005}' => "\\;".to_owned(),
            '\u{2002}' | '\u{a0}' => "\\ ".to_owned(),
            '\u{2003}' => "\\quad ".to_owned(),
            '\u{200b}' => String::new(),
            c => format!("{c} "),
        };
        let Some(source) = tex.get(e.range.clone()).map(str::to_owned) else {
            break;
        };
        // With the blank that ends the name.
        let spaced = format!("{source} ");
        let from = if tex.contains(&spaced) {
            &spaced
        } else {
            &source
        };
        tex = tex.replace(from, &shown);
    }
    let mut tex = tidy(&tex);
    if let Some(n) = number {
        tex.push(' ');
        tex.push_str(&n);
    }
    tex.trim().to_owned()
}

/// The tree without the groups LaTeX has no need of: what `∑` or `sin` applies to stands after it.
fn open(nodes: Arg, depth: usize) -> Arg {
    let mut out = Vec::with_capacity(nodes.len());
    for mut n in nodes {
        if depth < MAX_DEPTH {
            for i in 0..math_tree::child_count(&n) {
                if let Some(c) = math_tree::child_mut(&mut n, i) {
                    *c = open(std::mem::take(c), depth + 1);
                }
            }
        }
        match &mut n {
            MNode::Nary { e, .. } | MNode::Func { e, .. } => {
                let e = std::mem::replace(e, vec![MNode::Run(MRun::new(TAKEN))]);
                out.push(n);
                out.extend(e);
            }
            MNode::Boxed { e } => out.append(e),
            // How MathML writes a vector.
            MNode::GroupChr {
                chr: '→' | '⃗',
                top: true,
                e,
            } => out.push(MNode::Acc {
                chr: '\u{20d7}',
                e: std::mem::take(e),
            }),
            MNode::Lim { e, .. } => {
                if let [MNode::Run(r)] = &mut e[..]
                    && FUNCTIONS.contains(&r.text.trim_end_matches(APPLY))
                {
                    r.text = r.text.trim_end_matches(APPLY).to_owned();
                    r.sty = Some(MSty::Plain);
                }
                out.push(n);
            }
            MNode::Run(r) if !r.nor && r.text.contains(APPLY) => out.extend(functions(r)),
            MNode::EqArr { rows } if rows.len() == 1 => out.extend(rows.pop().unwrap_or_default()),
            _ => out.push(n),
        }
    }
    out
}

/// Names of functions MathML gives as letters.
const FUNCTIONS: [&str; 24] = [
    "arccos", "arcsin", "arctan", "cos", "cosh", "cot", "det", "dim", "exp", "gcd", "inf", "ker",
    "lim", "ln", "log", "max", "min", "sec", "sin", "sinh", "sup", "tan", "tanh", "arg",
];
/// The invisible sign between a function and what it applies to.
const APPLY: char = '\u{2061}';

/// `sin⁡x` as the function and its operand.
fn functions(run: &MRun) -> Arg {
    let mut out = Vec::new();
    let mut pieces = run.text.split(APPLY).peekable();
    while let Some(piece) = pieces.next() {
        let piece = if out.is_empty() {
            piece
        } else {
            piece.trim_start()
        };
        let letters = piece
            .trim_end_matches(|c: char| c.is_ascii_alphabetic())
            .len();
        let (before, name) = match pieces.peek() {
            Some(_) if FUNCTIONS.contains(&&piece[letters..]) => piece.split_at(letters),
            _ => (piece, ""),
        };
        for (text, sty) in [(before, run.sty), (name, Some(MSty::Plain))] {
            if !text.is_empty() {
                out.push(MNode::Run(MRun {
                    text: text.to_owned(),
                    sty,
                    ..run.clone()
                }));
            }
        }
    }
    out
}

/// Takes the number of an equation (`#(1)`, as Word keeps it) out, as a `\tag`.
fn number(nodes: &mut Arg) -> Option<String> {
    let at = nodes
        .iter()
        .position(|n| matches!(n, MNode::Run(r) if !r.lit && !r.nor && r.text.contains('#')))?;
    let rest = nodes.split_off(at);
    let mut said = math::to_linear(&rest);
    let from = said.find('#')?;
    let after = said.split_off(from + 1);
    said.pop();
    if !said.trim().is_empty() {
        nodes.push(MNode::Run(MRun::new(said)));
    }
    let after = after.trim();
    if after.is_empty() || after.contains(['\\', '{', '}', '$', '#', '%', '&']) {
        return None;
    }
    let inner = after.strip_prefix('(').and_then(|a| a.strip_suffix(')'));
    Some(match inner {
        Some(n) => format!("\\tag{{{n}}}"),
        None => format!("\\tag*{{{after}}}"),
    })
}

/// Brackets around something tall grow with it: MathML's do so without saying.
fn stretched(tex: &str) -> String {
    let mut toks = tokens(tex);
    let mut i = 0;
    while i < toks.len() {
        let set = matches!(i.checked_sub(1).map(|p| &toks[p]), Some(Tok::Command(c)) if ["left", "right", "middle"].contains(&c.as_str()));
        let close = match &toks[i] {
            Tok::Char('(') => Tok::Char(')'),
            Tok::Char('[') => Tok::Char(']'),
            Tok::Char('|') => Tok::Char('|'),
            Tok::Command(c) if c == "{" => Tok::Command("}".to_owned()),
            _ => {
                i += 1;
                continue;
            }
        };
        if set {
            i += 1;
            continue;
        }
        // To the bracket that closes it, in the same group.
        let (mut groups, mut same, mut tall) = (0usize, 0usize, false);
        let mut end = None;
        for (j, t) in toks.iter().enumerate().skip(i + 1) {
            match t {
                _ if groups == 0 && same == 0 && *t == close => {
                    end = Some(j);
                    break;
                }
                Tok::Char('{') => groups += 1,
                Tok::Char('}') if groups == 0 => break,
                Tok::Char('}') => groups -= 1,
                Tok::Command(c) if c == "begin" || c == "left" => {
                    tall |= c == "begin";
                    groups += 1;
                }
                Tok::Command(c) if (c == "end" || c == "right") && groups == 0 => break,
                Tok::Command(c) if c == "end" || c == "right" => groups -= 1,
                Tok::Command(c) if c == "\\" && groups == 0 => break,
                Tok::Char('&') if groups == 0 => break,
                Tok::Command(c) => {
                    tall |= ["frac", "genfrac", "sum", "prod", "int"].contains(&c.as_str())
                }
                _ if groups == 0 && *t == toks[i] => same += 1,
                _ if groups == 0 && *t == close => same -= 1,
                _ => {}
            }
        }
        match end {
            Some(j) if tall => {
                toks.insert(j, Tok::Command("right".to_owned()));
                toks.insert(i, Tok::Command("left".to_owned()));
                i += 1;
            }
            // A brace before rows, which nothing closes.
            None if toks[i] == Tok::Command("{".to_owned())
                && toks.get(i + 1) == Some(&Tok::Command("begin".to_owned())) =>
            {
                let mut depth = 0usize;
                let last = toks.iter().enumerate().skip(i + 1).find_map(|(j, t)| {
                    match t {
                        Tok::Command(c) if c == "begin" => depth += 1,
                        Tok::Command(c) if c == "end" => depth -= 1,
                        _ => {}
                    }
                    (depth == 0 && *t == Tok::Char('}')).then_some(j)
                });
                if let Some(j) = last {
                    toks.insert(j + 1, Tok::Command("right".to_owned()));
                    toks.insert(j + 2, Tok::Char('.'));
                    toks.insert(i, Tok::Command("left".to_owned()));
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    written(&toks)
}

/// Binomials, matrices with their brackets and cases by their names.
fn environments(tex: &str) -> String {
    const STACK: &str = "\\genfrac{}{}{0pt}{}";
    let mut s = tex.to_owned();
    while let Some(at) = s.find(STACK) {
        let from = at + STACK.len();
        let Some(mid) = group_end(&s, from) else {
            break;
        };
        let Some(end) = group_end(&s, mid) else { break };
        let (n, k) = (&s[from..mid], &s[mid..end]);
        let whole = s[..at].strip_suffix("\\left(");
        s = match (whole, s[end..].strip_prefix("\\right)")) {
            (Some(before), Some(after)) => format!("{before}\\binom{n}{k}{after}"),
            _ => format!(
                "{}\\begin{{matrix}}{}\\\\{}\\end{{matrix}}{}",
                &s[..at],
                &n[1..n.len() - 1],
                &k[1..k.len() - 1],
                &s[end..]
            ),
        };
    }
    for (open, inner, close, name) in [
        ("\\left(", "matrix", "\\right)", "pmatrix"),
        ("\\left[", "matrix", "\\right]", "bmatrix"),
        ("\\left|", "matrix", "\\right|", "vmatrix"),
        ("\\left\\{", "aligned", "\\right.", "cases"),
        ("\\left\\{", "matrix", "\\right.", "cases"),
    ] {
        let begin = format!("{open}\\begin{{{inner}}}");
        let end = format!("\\end{{{inner}}}{close}");
        let mut from = 0;
        while let Some(a) = s[from..].find(&begin).map(|i| from + i) {
            let body = a + begin.len();
            let Some(b) = s[body..]
                .find(&format!("\\end{{{inner}}}"))
                .map(|i| body + i)
            else {
                break;
            };
            // Only when what ends first is what began.
            if s[body..b].contains(&format!("\\begin{{{inner}}}")) || !s[b..].starts_with(&end) {
                from = body;
                continue;
            }
            s = format!(
                "{}\\begin{{{name}}}{}\\end{{{name}}}{}",
                &s[..a],
                &s[body..b],
                &s[b + end.len()..]
            );
        }
    }
    s
}

/// Where the group that opens at `from` ends.
fn group_end(s: &str, from: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut escaped = false;
    for (i, c) in s.get(from..)?.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '{' => depth += 1,
            '}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(from + i + 1);
                }
            }
            _ if depth == 0 => return None,
            _ => {}
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Command(String),
    /// `\text{…}`, kept as it is.
    Text(String),
    Char(char),
}

fn tokens(tex: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut rest = tex;
    while let Some(c) = rest.chars().next() {
        if c != '\\' {
            let font = letter(c);
            // Letters in one font share one command.
            let run = rest.chars().take_while(|d| match (font, letter(*d)) {
                (Some((f, _)), Some((g, _))) => f == g,
                _ => false,
            });
            let n = run.map(char::len_utf8).sum::<usize>();
            match font {
                Some((name, _)) => {
                    out.push(Tok::Command(name.to_owned()));
                    out.push(Tok::Char('{'));
                    let plain = rest[..n].chars().filter_map(letter).map(|(_, c)| c);
                    out.extend(plain.map(Tok::Char));
                    out.push(Tok::Char('}'));
                    rest = &rest[n..];
                }
                None => {
                    out.push(Tok::Char(c));
                    rest = &rest[c.len_utf8()..];
                }
            }
            continue;
        }
        let name = rest[1..]
            .chars()
            .take_while(char::is_ascii_alphabetic)
            .count();
        let other = rest[1..].chars().next().map_or(0, char::len_utf8);
        let end = 1 + if name > 0 { name } else { other };
        if &rest[..end] == "\\text"
            && let Some(close) = group_end(rest, end)
        {
            out.push(Tok::Text(rest[..close].to_owned()));
            rest = &rest[close..];
            continue;
        }
        out.push(Tok::Command(rest[1..end].to_owned()));
        rest = &rest[end..];
        if name > 0 {
            rest = rest.trim_start_matches(' ');
        }
    }
    out
}

/// The font command and the plain letter of a mathematical letter (`𝐀` is `\mathbf{A}`).
fn letter(c: char) -> Option<(&'static str, char)> {
    static LETTERS: OnceLock<HashMap<char, (&'static str, char)>> = OnceLock::new();
    if c.is_ascii() {
        return None;
    }
    let all = LETTERS.get_or_init(|| {
        let mut all = HashMap::new();
        for (name, bold, italic, script) in [
            ("mathbf", true, false, MScr::Roman),
            ("boldsymbol", true, true, MScr::Roman),
            ("mathbb", false, false, MScr::DoubleStruck),
            ("mathcal", false, false, MScr::Script),
            ("mathfrak", false, false, MScr::Fraktur),
            ("mathsf", false, false, MScr::SansSerif),
            ("mathtt", false, false, MScr::Monospace),
        ] {
            for plain in ('A'..='Z').chain('a'..='z').chain('0'..='9') {
                let c = math_alnum(plain, bold, italic, script);
                if c != plain {
                    all.entry(c).or_insert((name, plain));
                }
            }
        }
        all
    });
    all.get(&c).copied()
}

/// LaTeX as a person would write it: `{x}_{i}` is `x_i`, and brackets around a line of text don't stretch.
fn tidy(tex: &str) -> String {
    let toks = tokens(tex);
    let mut kept: Vec<Tok> = Vec::with_capacity(toks.len());
    let mut i = 0;
    while i < toks.len() {
        // After a command or a group it may be an argument.
        let free = match kept.last() {
            Some(Tok::Command(c)) => feuillet_math::symbol(c).is_some(),
            Some(Tok::Char('}' | ']')) => false,
            _ => true,
        };
        if let [Tok::Char('{'), Tok::Command(c), rest @ ..] = &toks[i..]
            && free
            && let Some(n) = match rest {
                [Tok::Char('}'), Tok::Char('_' | '^'), ..]
                    if feuillet_math::symbol(c).is_some() =>
                {
                    Some(1)
                }
                [
                    Tok::Char('{'),
                    Tok::Char(_),
                    Tok::Char('}'),
                    Tok::Char('}'),
                    Tok::Char('_' | '^'),
                    ..,
                ] if c.starts_with("math") => Some(4),
                _ => None,
            }
        {
            kept.extend_from_slice(&toks[i + 1..i + 1 + n]);
            i += n + 2;
            continue;
        }
        if let [Tok::Char('{'), Tok::Char(c), Tok::Char('}'), ..] = &toks[i..]
            && c.is_alphanumeric()
            && free
        {
            kept.push(Tok::Char(*c));
            i += 3;
            continue;
        }
        kept.push(toks[i].clone());
        i += 1;
    }
    let mut plain = Vec::with_capacity(kept.len());
    let mut i = 0;
    while i < kept.len() {
        if kept[i] == Tok::Command("left".to_owned())
            && let Some(inner) = kept.get(i + 2..)
            && let Some(n) = inner.iter().position(|t| !flat(t))
            && inner[n] == Tok::Command("right".to_owned())
            && matches!(kept[i + 1], Tok::Char('(' | '[' | '|'))
            && matches!(inner.get(n + 1), Some(Tok::Char(')' | ']' | '|')))
        {
            plain.push(kept[i + 1].clone());
            plain.extend_from_slice(&inner[..n]);
            plain.push(inner[n + 1].clone());
            i += n + 4;
            continue;
        }
        plain.push(kept[i].clone());
        i += 1;
    }
    written(&plain)
}

fn written(toks: &[Tok]) -> String {
    let mut out = String::new();
    for (i, t) in toks.iter().enumerate() {
        match t {
            Tok::Command(name) => {
                out.push('\\');
                out.push_str(name);
                let letters = name.ends_with(|c: char| c.is_ascii_alphabetic());
                if letters && matches!(toks.get(i + 1), Some(Tok::Char(c)) if c.is_alphabetic()) {
                    out.push(' ');
                }
            }
            Tok::Text(t) => out.push_str(t),
            Tok::Char(c) => out.push(*c),
        }
    }
    out
}

/// Whether something is no taller than a line of text.
fn flat(t: &Tok) -> bool {
    match t {
        Tok::Char(c) => c.is_alphanumeric() || " ,;:+-=.'*/<>_^{}".contains(*c),
        Tok::Command(name) => {
            feuillet_math::symbol(name).is_some_and(|c| !"∑∏∐∫∬∭∮⋃⋂⨁⨂".contains(c))
        }
        Tok::Text(_) => false,
    }
}
