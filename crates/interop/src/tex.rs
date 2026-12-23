//! LaTeX formulas put in terms craft-math reads (for Word, OpenDocument and MathML): it knows fewer
//! commands than our own translator, and drops the font of `\mathbb{R}` or `\mathbf{x}`.

use craft_math::math::{MAX_DEPTH, MNode, MScr, math_alnum, to_linear};
use craft_math::math_latex::parse_latex;
use craft_math::math_tree;

/// A formula in craft's linear format; `None` when something in it has no equivalent there. The formula
/// is one our translator accepts, so its groups are balanced and not nested too deep.
pub fn linear(tex: &str, multiline: bool) -> Option<String> {
    let mut s = Simplifier {
        chars: tex.chars().collect(),
        i: 0,
    };
    let mut simple = s.until_end();
    if multiline {
        simple = format!("\\begin{{aligned}}{simple}\\end{{aligned}}");
    }
    let linear = to_linear(&bracketed(parse_latex(&simple), 0));
    (!linear.contains('\\')).then_some(linear)
}

/// The linear format drops the brackets around a whole operand (`∏(1-x)` reads back as `∏ 1-x`): those that
/// are part of the formula are doubled.
fn bracketed(mut nodes: Vec<MNode>, depth: usize) -> Vec<MNode> {
    if depth >= MAX_DEPTH {
        return nodes;
    }
    for n in &mut nodes {
        let operand = !matches!(
            n,
            MNode::Delim { .. } | MNode::Matrix { .. } | MNode::EqArr { .. }
        );
        let script = matches!(n, MNode::Script { .. });
        for i in 0..math_tree::child_count(n) {
            let Some(child) = math_tree::child_mut(n, i) else {
                continue;
            };
            let mut inner = bracketed(std::mem::take(child), depth + 1);
            // The base of a script keeps its own.
            if operand
                && !(i == 0 && script)
                && let [
                    MNode::Delim {
                        beg: Some('('),
                        end: Some(')'),
                        elems,
                        ..
                    },
                ] = &mut inner[..]
                && elems.len() == 1
            {
                let whole = MNode::Delim {
                    beg: Some('('),
                    end: Some(')'),
                    sep: None,
                    grow: true,
                    shp_match: false,
                    elems: std::mem::take(elems),
                };
                *elems = vec![vec![whole]];
            }
            *child = inner;
        }
    }
    nodes
}

/// Whether what comes next is the bracket of a `\left` or a `\big`.
fn after_size(tex: &str) -> bool {
    let tex = tex.trim_end();
    let name = tex.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let command = &tex[name.len()..];
    name.ends_with('\\')
        && (["left", "right", "middle"].contains(&command)
            || command.to_ascii_lowercase().starts_with("big"))
}

/// The font a command sets: bold, italic, script. `None` for a command that sets none.
fn font(command: &str) -> Option<(bool, bool, MScr)> {
    Some(match command {
        "mathbb" => (false, false, MScr::DoubleStruck),
        "mathcal" | "mathscr" | "cal" => (false, false, MScr::Script),
        "mathfrak" => (false, false, MScr::Fraktur),
        "mathsf" => (false, false, MScr::SansSerif),
        "mathtt" => (false, false, MScr::Monospace),
        "mathbf" => (true, false, MScr::Roman),
        "boldsymbol" | "bm" | "pmb" | "mathbfit" => (true, true, MScr::Roman),
        _ => return None,
    })
}

struct Simplifier {
    chars: Vec<char>,
    i: usize,
}

impl Simplifier {
    fn until_end(&mut self) -> String {
        let mut out = String::new();
        while let Some(&c) = self.chars.get(self.i) {
            self.i += 1;
            match c {
                '\\' => {
                    let name = self.name();
                    out.push_str(&self.command(&name));
                }
                '%' => self.comment(),
                // As a pair, so that craft takes `(x_i + 1)` whole as what `\sum` applies to.
                '(' if !after_size(&out) => match self.closing() {
                    Some(end) => {
                        let inner: String = self.chars[self.i..end].iter().collect();
                        self.i = end + 1;
                        out.push_str(&format!("\\left({}\\right)", simplified(&inner)));
                    }
                    None => out.push(c),
                },
                c => out.push(c),
            }
        }
        out
    }

    /// Where the parenthesis just read closes, in the same group and cell.
    fn closing(&self) -> Option<usize> {
        let (mut groups, mut open) = (0usize, 0usize);
        let mut i = self.i;
        while let Some(&c) = self.chars.get(i) {
            match c {
                '\\' => {
                    let rest = &self.chars[i + 1..];
                    let sized = ["left", "right", "middle", "begin", "end", "\\"];
                    if sized
                        .iter()
                        .any(|s| rest.iter().take(s.len()).copied().eq(s.chars()))
                    {
                        return None;
                    }
                    i += 1;
                }
                '%' | '&' => return None,
                '{' => groups += 1,
                '}' => groups = groups.checked_sub(1)?,
                '(' if groups == 0 => open += 1,
                ')' if groups == 0 && open == 0 => return Some(i),
                ')' if groups == 0 => open -= 1,
                _ => {}
            }
            i += 1;
        }
        None
    }

    fn comment(&mut self) {
        while self.chars.get(self.i).is_some_and(|c| *c != '\n') {
            self.i += 1;
        }
    }

    /// The name after a backslash: letters, or one other char.
    fn name(&mut self) -> String {
        let letters = self.chars[self.i..]
            .iter()
            .take_while(|c| c.is_ascii_alphabetic());
        let end = (self.i + letters.count().max(1)).min(self.chars.len());
        let name = self.chars[self.i..end].iter().collect();
        self.i = end;
        name
    }

    fn blanks(&mut self) {
        while self.chars.get(self.i).is_some_and(|c| c.is_whitespace()) {
            self.i += 1;
        }
    }

    /// The source of an argument: what is in the braces, or one char or command.
    fn argument(&mut self) -> String {
        self.blanks();
        match self.chars.get(self.i) {
            Some('{') => self.enclosed('{', '}'),
            Some('\\') => {
                self.i += 1;
                format!("\\{}", self.name())
            }
            Some(c) => {
                self.i += 1;
                c.to_string()
            }
            None => String::new(),
        }
    }

    fn optional(&mut self) -> Option<String> {
        self.blanks();
        (self.chars.get(self.i) == Some(&'[')).then(|| self.enclosed('[', ']'))
    }

    fn enclosed(&mut self, open: char, close: char) -> String {
        let start = self.i + 1;
        let mut depth = 0;
        while let Some(&c) = self.chars.get(self.i) {
            self.i += 1;
            if c == '\\' {
                self.i += 1;
            } else if c == open {
                depth += 1;
            } else if c == close {
                depth -= 1;
                if depth == 0 {
                    return self.chars[start..self.i - 1].iter().collect();
                }
            }
        }
        self.chars.get(start..).unwrap_or_default().iter().collect()
    }

    fn command(&mut self, name: &str) -> String {
        if let Some(f) = font(name) {
            let body = simplified(&self.argument());
            return styled(&body, f);
        }
        match name {
            "label" => {
                self.argument();
                String::new()
            }
            "tag" => {
                if self.chars.get(self.i) == Some(&'*') {
                    self.i += 1;
                }
                self.argument();
                String::new()
            }
            // As columns, which every format sets apart.
            "begin" | "end" => {
                let env = self.argument();
                match (name, env.as_str()) {
                    ("begin", "cases") => "\\left\\{\\begin{matrix}".to_owned(),
                    ("end", "cases") => "\\end{matrix}\\right.".to_owned(),
                    _ => format!("\\{name}{{{env}}}"),
                }
            }
            "nonumber" | "notag" => String::new(),
            "text" | "textrm" | "textnormal" | "textup" | "mbox" | "hbox" | "textbf" | "textit"
            | "emph" | "texttt" | "textsf" => mixed_text(&self.argument()),
            "not" => {
                self.blanks();
                let next = self.argument();
                let c = next
                    .strip_prefix('\\')
                    .map_or_else(|| next.chars().next(), feuillet_math::symbol);
                match c.and_then(feuillet_math::negated) {
                    Some(c) => format!("{c} "),
                    None => format!("\\not{next}"),
                }
            }
            "substack" => format!("\\begin{{matrix}}{}\\end{{matrix}}", self.simple()),
            "xrightarrow" | "xleftarrow" => {
                let under = self.optional().map(|u| simplified(&u));
                let over = self.simple();
                let arrow = &name[1..];
                let top = format!("\\overset{{{over}}}{{\\{arrow}}}");
                match under {
                    Some(u) => format!("\\underset{{{u}}}{{{top}}}"),
                    None => top,
                }
            }
            "pmod" => format!("\\quad(\\text{{mod }}{})", self.simple()),
            "pod" => format!("\\quad({})", self.simple()),
            "bmod" => "\\text{ mod }".to_owned(),
            _ => {
                let command = format!("\\{name}");
                // One craft doesn't know but we do: the character itself.
                if let Some(c) = feuillet_math::symbol(name)
                    && to_linear(&parse_latex(&command)).contains('\\')
                {
                    return format!("{c} ");
                }
                command
            }
        }
    }

    fn simple(&mut self) -> String {
        simplified(&self.argument())
    }
}

fn simplified(tex: &str) -> String {
    Simplifier {
        chars: tex.chars().collect(),
        i: 0,
    }
    .until_end()
}

/// Letters and digits in a font, as the Unicode characters for them; anything else keeps its own.
fn styled(body: &str, (bold, italic, script): (bool, bool, MScr)) -> String {
    let mut out = String::new();
    let mut rest = body;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        if c != '\\' {
            out.push(math_alnum(c, bold, italic, script));
            continue;
        }
        let letters = rest.chars().take_while(char::is_ascii_alphabetic).count();
        let (name, after) = rest.split_at(letters);
        rest = after;
        // A Greek letter by its name.
        let letter = feuillet_math::symbol(name).map(|c| (c, math_alnum(c, bold, italic, script)));
        match letter {
            Some((plain, styled)) if plain != styled => out.push_str(&format!("{styled} ")),
            _ => out.push_str(&format!("\\{name}")),
        }
    }
    format!("{{{out}}}")
}

/// `\text{if $x$}`: the text and the math in it, side by side.
fn mixed_text(text: &str) -> String {
    let mut out = String::new();
    for (i, piece) in text.split('$').enumerate() {
        if i % 2 == 1 {
            out.push_str(&simplified(piece));
        } else if !piece.is_empty() {
            out.push_str(&format!("\\text{{{piece}}}"));
        }
    }
    out
}
