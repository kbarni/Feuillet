//! Syntax highlighting of code blocks with syntect's grammars (the set the PDF export uses too). Each block
//! keeps its lines with the parser's state after them, so an edit parses again only the lines it changes.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use feuillet_core::BlockId;
use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxReference, SyntaxSet};

/// Longer code is shown plain. In an optimised build, 2,000 lines of Rust take about 0.2 s the first time and
/// 7 ms per key typed; 5,000 lines take 0.5 s and 17 ms.
pub const MAX_LINES: usize = 2000;
/// A line longer than this (minified code) is shown plain.
const MAX_LINE_LEN: usize = 1000;

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_no_newlines);

/// What a piece of code is; each has a colour in the theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Class {
    Plain,
    Comment,
    Keyword,
    String,
    /// Numbers and other constants.
    Constant,
    /// Types, and tags of markup.
    Type,
    /// Functions, and attributes of markup.
    Function,
}

/// Scope prefixes and what they mean, the first match wins.
static CLASSES: LazyLock<Vec<(Scope, Class)>> = LazyLock::new(|| {
    [
        ("comment", Class::Comment),
        ("constant.character.escape", Class::Constant),
        ("string", Class::String),
        ("markup.raw", Class::String),
        ("markup.inserted", Class::String),
        ("constant", Class::Constant),
        ("markup.deleted", Class::Constant),
        ("keyword.operator.word", Class::Keyword),
        ("keyword.operator", Class::Plain),
        ("keyword", Class::Keyword),
        ("storage", Class::Keyword),
        ("markup.heading", Class::Keyword),
        ("variable.language", Class::Keyword),
        ("entity.name.function", Class::Function),
        ("support.function", Class::Function),
        ("variable.function", Class::Function),
        ("entity.other.attribute-name", Class::Function),
        ("support.type.property-name", Class::Function),
        ("entity.name", Class::Type),
        ("support.type", Class::Type),
        ("support.class", Class::Type),
    ]
    .into_iter()
    .filter_map(|(s, c)| Some((Scope::new(s).ok()?, c)))
    .collect()
});

/// The languages offered in the picker: the name, and how it is written in the file.
pub fn languages() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = SYNTAXES
        .syntaxes()
        .iter()
        .filter(|s| !s.hidden && s.name != "Plain Text")
        .map(|s| (s.name.clone(), token(s)))
        .filter(|(_, token)| !token.is_empty())
        .collect();
    out.sort_by_key(|(name, _)| name.to_lowercase());
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

/// What people write for some languages, rather than the name or first extension of the syntax.
const USUAL: [&str; 5] = ["bash", "cpp", "cs", "tex", "asm"];

/// A syntax as an info string names it: its name when that is one word that finds it, else an extension.
fn token(s: &SyntaxReference) -> String {
    let finds = |t: &str| {
        !t.is_empty()
            && !t.contains(|c: char| c.is_whitespace() || "`{}".contains(c))
            && find(t).is_some_and(|f| f.name == s.name)
    };
    let name = s.name.to_lowercase();
    let usual = USUAL.iter().map(|t| (*t).to_owned());
    usual
        .chain([name])
        .chain(s.file_extensions.iter().cloned())
        .find(|t| finds(t))
        .unwrap_or_default()
}

fn find(language: &str) -> Option<&'static SyntaxReference> {
    // Names people use that are neither a syntax's name nor an extension.
    let language = match language.to_lowercase().as_str() {
        "shell" | "console" => "bash".to_owned(),
        "plaintext" | "text" | "txt" | "" => return None,
        l => l.to_owned(),
    };
    SYNTAXES.find_syntax_by_token(&language)
}

/// The name of a language for people ("Rust" for `rs`); as written when it isn't known.
pub fn display_name(language: &str) -> String {
    find(language).map_or_else(|| language.to_owned(), |s| s.name.clone())
}

type State = Arc<(ParseState, ScopeStack)>;

#[derive(Debug)]
struct Line {
    text: String,
    /// Runs of one class: where each ends (in bytes) and its class.
    runs: Vec<(usize, Class)>,
    /// The parser after the line.
    end: State,
}

#[derive(Debug)]
struct Cached {
    syntax: &'static str,
    start: State,
    lines: Vec<Line>,
}

/// Highlighted code by block.
#[derive(Debug, Default)]
pub struct Cache {
    blocks: HashMap<BlockId, Cached>,
}

impl Cache {
    /// Forgets the blocks that are gone.
    pub fn retain(&mut self, keep: impl Fn(BlockId) -> bool) {
        self.blocks.retain(|id, _| keep(*id));
    }

    /// The runs of `code` with their classes, in order: the whole text, newlines included.
    pub fn runs(&mut self, block: BlockId, code: &str, language: &str) -> Vec<(String, Class)> {
        let plain = || vec![(code.to_owned(), Class::Plain)];
        let Some(syntax) = find(language) else {
            self.blocks.remove(&block);
            return plain();
        };
        if code.split('\n').nth(MAX_LINES).is_some() {
            self.blocks.remove(&block);
            return plain();
        }
        let cached = self
            .blocks
            .entry(block)
            .or_insert_with(|| Cached::new(syntax));
        if cached.syntax != syntax.name {
            *cached = Cached::new(syntax);
        }
        cached.update(code);
        let mut out: Vec<(String, Class)> = Vec::new();
        let mut push = |s: &str, c: Class| match out.last_mut() {
            Some((t, last)) if *last == c || s == "\n" => t.push_str(s),
            _ => out.push((s.to_owned(), c)),
        };
        for (i, l) in cached.lines.iter().enumerate() {
            if i > 0 {
                push("\n", Class::Plain);
            }
            let mut from = 0;
            for (to, class) in &l.runs {
                push(&l.text[from..*to], *class);
                from = *to;
            }
        }
        out
    }
}

impl Cached {
    fn new(syntax: &'static SyntaxReference) -> Self {
        Self {
            syntax: &syntax.name,
            start: Arc::new((ParseState::new(syntax), ScopeStack::new())),
            lines: Vec::new(),
        }
    }

    fn update(&mut self, code: &str) {
        let new: Vec<&str> = code.split('\n').collect();
        let old = std::mem::take(&mut self.lines);
        let head = old
            .iter()
            .zip(&new)
            .take_while(|(o, n)| o.text == **n)
            .count();
        let tail = old[head..]
            .iter()
            .rev()
            .zip(new[head..].iter().rev())
            .take_while(|(o, n)| o.text == **n)
            .count();
        // The parser before each of the old lines at the end: they are kept from the first one it agrees on.
        let (old_tail, new_tail) = (old.len() - tail, new.len() - tail);
        let before_tail: Vec<State> = (old_tail..old.len())
            .map(|j| match j.checked_sub(1) {
                Some(p) => Arc::clone(&old[p].end),
                None => Arc::clone(&self.start),
            })
            .collect();
        let mut old = old.into_iter();
        self.lines = old.by_ref().take(head).collect();
        let mut state = Arc::clone(self.lines.last().map_or(&self.start, |l| &l.end));
        let mut rest = old.skip(old_tail - head);
        for (i, text) in new.iter().enumerate().skip(head) {
            if i >= new_tail {
                let before = &before_tail[i - new_tail];
                if Arc::ptr_eq(before, &state) || **before == *state {
                    self.lines.extend(rest);
                    return;
                }
                rest.next();
            }
            let line = parse(text, &state);
            state = Arc::clone(&line.end);
            self.lines.push(line);
        }
    }
}

fn parse(text: &str, before: &State) -> Line {
    let plain = || Line {
        text: text.to_owned(),
        runs: vec![(text.len(), Class::Plain)],
        end: Arc::clone(before),
    };
    if text.len() > MAX_LINE_LEN {
        return plain();
    }
    let (mut parser, mut stack) = (**before).clone();
    let Ok(ops) = parser.parse_line(text, &SYNTAXES) else {
        return plain();
    };
    let mut runs = Vec::new();
    let mut from = 0;
    for (at, op) in ops {
        if at > from {
            runs.push((at, class(&stack)));
            from = at;
        }
        if stack.apply(&op).is_err() {
            return plain();
        }
    }
    if text.len() > from {
        runs.push((text.len(), class(&stack)));
    }
    let end = (parser, stack);
    Line {
        text: text.to_owned(),
        runs,
        end: if end == **before {
            Arc::clone(before)
        } else {
            Arc::new(end)
        },
    }
}

/// The class of the innermost scope that has one.
fn class(stack: &ScopeStack) -> Class {
    let of = |s: &Scope| {
        CLASSES
            .iter()
            .find(|(p, _)| p.is_prefix_of(*s))
            .map(|(_, c)| *c)
    };
    stack
        .scopes
        .iter()
        .rev()
        .find_map(of)
        .unwrap_or(Class::Plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh(code: &str) -> Vec<(String, Class)> {
        Cache::default().runs(BlockId(1), code, "rust")
    }

    #[test]
    fn an_edit_gives_the_same_highlighting_as_a_fresh_pass() {
        let steps = [
            "fn a() {\n    1\n}\n// fin\nlet s = \"x\";",
            // Opening a comment changes every line after it; closing it, back.
            "fn a() { /*\n    1\n}\n// fin\nlet s = \"x\";",
            "fn a() { /*\n    1\n*/ }\n// fin\nlet s = \"x\";",
            "fn a() {\n    1\n}\n// fin\nlet s = \"x\";",
            "let s = \"x\";",
            "",
            "// fin\nlet s = \"x\";",
        ];
        let mut cache = Cache::default();
        for code in steps {
            let got = cache.runs(BlockId(1), code, "rust");
            assert_eq!(got, fresh(code), "after {code:?}");
            let text: String = got.iter().map(|(s, _)| s.as_str()).collect();
            assert_eq!(text, code);
        }
    }

    #[test]
    fn languages_can_all_be_found_again_by_what_is_written() {
        let all = languages();
        for (name, token) in &all {
            assert_eq!(&display_name(token), name);
        }
        for common in ["rust", "python", "bash", "typescript", "toml", "r", "julia"] {
            assert!(all.iter().any(|(_, t)| t == common), "{common}");
        }
    }
}
