//! Inline elements kept in the text as their Markdown source: math (`$x$`), footnote references (`[^1]`),
//! wiki links (`[[Note#Heading|shown]]`), inline images, notes to self (`<!-- … -->`) and cross-references (`@fig:x`). All but the last
//! carry [`Mark::Raw`], so they are written back exactly. Front ends use [`tokens`] to draw them in their
//! final form, and show the source when the caret is on them.

use crate::attrs::Attrs;
use crate::citations;
use crate::model::{Block, BlockKind};
use crate::spans::{Mark, Span};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Token {
    /// `$tex$`, or `$$tex$$` in running text (`display`).
    Math { tex: String, display: bool },
    /// `[^label]`
    Footnote { label: String },
    /// `[[target#heading|alias]]`; `![[…]]` when `embed`.
    Wiki(Wiki),
    /// `![alt](url){attrs}`
    Image {
        alt: String,
        url: String,
        attrs: Attrs,
    },
    /// `@fig:x`, `@tbl:x`, `@eq:x` or `@sec:x`; `label` is without the `@`.
    Ref { label: String },
    /// `[@smith2020, p. 4]`, or `@smith2020` in prose: `source` is all of it. Front ends show it as
    /// written unless the bibliography has it.
    Cite { source: String },
    /// `<!-- text -->`, a note to self (see [`crate::comments`]). `text` is on one line.
    Comment { text: String },
    /// Attributes at the end of a heading: `{#sec:intro}`.
    Attrs(Attrs),
    /// ` ^id` at the end of a paragraph or list item: the name links to the block use.
    BlockId(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Wiki {
    /// The document's name, possibly with folders; empty for a link inside the document.
    pub target: String,
    /// After `#`: a heading, or `^id` for a block.
    pub anchor: Option<String>,
    pub alias: Option<String>,
    pub embed: bool,
}

impl Wiki {
    /// Reads what is between `[[` and `]]`.
    pub fn parse(inner: &str) -> Wiki {
        let (dest, alias) = match inner.split_once('|') {
            Some((d, a)) => (d, Some(a.trim().to_owned())),
            None => (inner, None),
        };
        let (target, anchor) = match dest.split_once('#') {
            Some((t, h)) => (t, Some(h.trim().to_owned())),
            None => (dest, None),
        };
        Wiki {
            target: target.trim().to_owned(),
            anchor: anchor.filter(|a| !a.is_empty()),
            alias: alias.filter(|a| !a.is_empty()),
            embed: false,
        }
    }

    /// The text a reader sees: the alias, or the target and heading.
    pub fn shown(&self) -> String {
        if let Some(a) = &self.alias {
            return a.clone();
        }
        match (&self.target, &self.anchor) {
            (t, None) => t.clone(),
            (t, Some(h)) if t.is_empty() => h.clone(),
            (t, Some(h)) => format!("{t} › {h}"),
        }
    }
}

/// An inline element over the chars `start..end` of a block's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub start: usize,
    pub end: usize,
    pub token: Token,
}

/// The kinds of cross-reference label: figure, table, equation, section.
pub const REF_KINDS: [&str; 4] = ["fig", "tbl", "eq", "sec"];

/// The inline elements of a block, in order, not overlapping.
pub fn tokens(block: &Block) -> Vec<Found> {
    tokens_in(&block.kind, &block.text, &block.spans)
}

/// [`tokens`] for a block's parts.
pub fn tokens_in(kind: &BlockKind, text: &str, spans: &[Span]) -> Vec<Found> {
    if !kind.is_text()
        || !(text.contains(['@', '{', '^']) || spans.iter().any(|s| s.mark == Mark::Raw))
    {
        return Vec::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    for s in spans.iter().filter(|s| s.mark == Mark::Raw) {
        let end = s.end.min(chars.len());
        let mut i = s.start;
        while i < end {
            match token_at(&chars, i, end) {
                Some(mut f) => {
                    if let Token::Image { attrs, .. } = &mut f.token
                        && let Some((len, a)) = attrs_at(&chars[f.end..])
                    {
                        f.end += len;
                        *attrs = a;
                    }
                    i = f.end;
                    out.push(f);
                }
                None => i += 1,
            }
        }
    }
    let covered = |i: usize| {
        spans.iter().any(|s| {
            matches!(s.mark, Mark::Raw | Mark::Code | Mark::Link(_)) && s.start <= i && i < s.end
        })
    };
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '@'
            && (i == 0 || !chars[i - 1].is_alphanumeric())
            && !covered(i)
            && let Some(len) = ref_len(&chars[i + 1..])
        {
            let end = i + 1 + len;
            out.push(Found {
                start: i,
                end,
                token: Token::Ref {
                    label: chars[i + 1..end].iter().collect(),
                },
            });
            i = end;
        } else {
            i += 1;
        }
    }
    out.extend(citations::find(text, spans).into_iter().map(|c| Found {
        start: c.start,
        end: c.end,
        token: Token::Cite {
            source: chars[c.start..c.end].iter().collect(),
        },
    }));
    if matches!(kind, BlockKind::Heading(_))
        && let Some((head, attrs)) = Attrs::split_trailing(text)
    {
        let start = head.chars().count();
        if !(start..chars.len()).any(covered) {
            out.push(Found {
                start,
                end: chars.len(),
                token: Token::Attrs(attrs),
            });
        }
    }
    if matches!(kind, BlockKind::Paragraph | BlockKind::ListItem { .. })
        && let Some((start, id)) = trailing_block_id(&chars)
        // `10 m ^2` is more likely a power than a name.
        && (id.len() >= 4 || (id.len() >= 2 && id.contains(|c: char| c.is_ascii_alphabetic())))
        && !(start..chars.len()).any(covered)
    {
        out.push(Found {
            start,
            end: chars.len(),
            token: Token::BlockId(id),
        });
    }
    out.sort_by_key(|f| f.start);
    let mut last = 0;
    out.retain(|f| {
        let ok = f.start >= last;
        if ok {
            last = f.end;
        }
        ok
    });
    out
}

/// The block id at the end of a text (`Some text ^abc12`): where it starts, blanks before it included, and
/// the id without its `^`.
pub fn trailing_block_id(chars: &[char]) -> Option<(usize, String)> {
    let caret = chars.iter().rposition(|c| *c == '^')?;
    let id: String = chars[caret + 1..].iter().collect();
    let valid = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let start = chars[..caret]
        .iter()
        .rposition(|c| !c.is_whitespace())
        .map(|i| i + 1)?;
    (valid && start < caret).then_some((start, id))
}

/// The length of a reference label at the start of `chars`: `fig:x-1`, without final punctuation.
fn ref_len(chars: &[char]) -> Option<usize> {
    let colon = chars.iter().take(5).position(|c| *c == ':')?;
    let kind: String = chars[..colon].iter().collect();
    if !REF_KINDS.contains(&kind.as_str()) {
        return None;
    }
    let mut end = chars
        .iter()
        .position(|c| !(c.is_alphanumeric() || "-_:.".contains(*c)))
        .unwrap_or(chars.len());
    while end > colon + 1 && matches!(chars[end - 1], '.' | ':' | '-' | '_') {
        end -= 1;
    }
    (end > colon + 1).then_some(end)
}

/// The attribute block at the very start of `chars`: its length and content.
fn attrs_at(chars: &[char]) -> Option<(usize, Attrs)> {
    if chars.first() != Some(&'{') {
        return None;
    }
    let len = chars.iter().position(|c| *c == '}')? + 1;
    let s: String = chars[..len].iter().collect();
    Some((len, Attrs::parse(&s)?))
}

/// The element whose source starts exactly at `at` and ends at or before `end`.
pub fn token_at(chars: &[char], at: usize, end: usize) -> Option<Found> {
    let s = &chars[at..end];
    let starts = |p: &str| s.len() >= p.len() && p.chars().zip(s).all(|(a, b)| a == *b);
    let find = |from: usize, p: &str| {
        let p: Vec<char> = p.chars().collect();
        (from..=s.len().checked_sub(p.len())?).find(|&i| s[i..i + p.len()] == p[..])
    };
    let text = |a: usize, b: usize| s[a..b].iter().collect::<String>();
    let (len, token) = if starts("$$") {
        let close = find(2, "$$").filter(|c| *c > 2)?;
        (
            close + 2,
            Token::Math {
                tex: text(2, close).trim().to_owned(),
                display: true,
            },
        )
    } else if starts("$") {
        let close = (1..s.len()).find(|&i| s[i] == '$' && s[i - 1] != '\\')?;
        if close == 1 || s[1].is_whitespace() || s[close - 1].is_whitespace() {
            return None;
        }
        (
            close + 1,
            Token::Math {
                tex: text(1, close),
                display: false,
            },
        )
    } else if starts("<!--") {
        let close = find(4, "-->")?;
        let words = text(4, close);
        let text = words.split_whitespace().collect::<Vec<_>>().join(" ");
        (close + 3, Token::Comment { text })
    } else if starts("[^") {
        let close = find(2, "]")?;
        let label = text(2, close);
        if label.is_empty() || label.contains(|c: char| c.is_whitespace() || c == '[' || c == '^') {
            return None;
        }
        (close + 1, Token::Footnote { label })
    } else if starts("[[") || starts("![[") {
        let open = if s[0] == '!' { 3 } else { 2 };
        let close = find(open, "]]")?;
        let inner = text(open, close);
        if inner.trim().is_empty() || inner.contains(['[', '\n']) {
            return None;
        }
        let mut wiki = Wiki::parse(&inner);
        wiki.embed = open == 3;
        (close + 2, Token::Wiki(wiki))
    } else if starts("![") {
        let mid = find(2, "](")?;
        let (close, url) = address(s, mid + 2)?;
        (
            close + 1,
            Token::Image {
                alt: text(2, mid),
                url,
                attrs: Attrs::default(),
            },
        )
    } else {
        return None;
    };
    Some(Found {
        start: at,
        end: at + len,
        token,
    })
}

/// The address of a link or picture, from just after its `(`, and where the closing `)` is: `x(1).png`,
/// `<a b.png>`, and a title after either is left out.
fn address(s: &[char], from: usize) -> Option<(usize, String)> {
    let blank = |i: usize| s[i].is_whitespace();
    let start = (from..s.len()).find(|&i| !blank(i))?;
    let (url, mut i) = if s[start] == '<' {
        let end = (start + 1..s.len()).find(|&i| s[i] == '>' && s[i - 1] != '\\')?;
        (start + 1..end, end + 1)
    } else {
        let mut open = 0usize;
        let end = (start..s.len()).find(|&i| {
            match s[i] {
                _ if i > start && s[i - 1] == '\\' => {}
                '(' => open += 1,
                ')' if open == 0 => return true,
                ')' => open -= 1,
                _ => {}
            }
            blank(i)
        })?;
        (start..end, end)
    };
    while i < s.len() && blank(i) {
        i += 1;
    }
    if let Some(close) = match s.get(i)? {
        '"' => Some('"'),
        '\'' => Some('\''),
        '(' => Some(')'),
        _ => None,
    } {
        i = (i + 1..s.len()).find(|&j| s[j] == close && s[j - 1] != '\\')? + 1;
        while i < s.len() && blank(i) {
            i += 1;
        }
    }
    (s.get(i) == Some(&')')).then(|| (i, s[url].iter().collect()))
}

/// The start of an element whose last char was just typed: `chars[start..offset]` is its whole source.
/// `from` bounds the search (a table cell's start).
pub fn completed(chars: &[char], from: usize, offset: usize) -> Option<usize> {
    let last = *chars.get(offset.checked_sub(1)?)?;
    let escaped = |i: usize| i > from && chars[i - 1] == '\\';
    let whole = |i: usize| token_at(chars, i, offset).is_some_and(|f| f.end == offset);
    let candidates = (from..offset.saturating_sub(1)).rev();
    match last {
        '$' => {
            // `$5 and $6`: an opening `$` follows a blank or punctuation, never a letter or digit.
            let mut dollars = candidates.filter(|&i| chars[i] == '$' && !escaped(i));
            let mut open = dollars.next()?;
            if chars[offset - 2] == '$' {
                // The second `$` of `$$…$$`: the opener is the pair before.
                open = dollars.find(|&i| i > from && chars[i - 1] == '$')? - 1;
            }
            let before_ok =
                open == from || !(chars[open - 1].is_alphanumeric() || chars[open - 1] == '$');
            (before_ok && whole(open)).then_some(open)
        }
        ']' | ')' => candidates
            .filter(|&i| matches!(chars[i], '[' | '!') && !escaped(i))
            .take(64)
            .find(|&i| {
                // `![[a]]` is found from its `!`, not from the `[[` inside.
                !(i > from && chars[i] == '[' && chars[i - 1] == '!') && whole(i)
            }),
        '>' if chars[from..offset].ends_with(&['-', '-', '>']) => candidates
            .filter(|&i| chars[i] == '<' && !escaped(i))
            .take(64)
            .find(|&i| whole(i)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str, raw: &[(usize, usize)]) -> Vec<(String, Token)> {
        let spans: Vec<Span> = raw
            .iter()
            .map(|(a, b)| Span::new(*a, *b, Mark::Raw))
            .collect();
        tokens_in(&BlockKind::Paragraph, text, &spans)
            .into_iter()
            .map(|f| {
                let s = text.chars().skip(f.start).take(f.end - f.start).collect();
                (s, f.token)
            })
            .collect()
    }

    #[test]
    fn the_address_of_a_picture_ends_where_markdown_ends_it() {
        for (source, address) in [
            ("![a](x(1).png)", "x(1).png"),
            ("![a](<my (1).png>)", "my (1).png"),
            ("![a](x.png \"A (title)\")", "x.png"),
            ("![a](x.png)", "x.png"),
        ] {
            let chars: Vec<char> = format!("{source} (b)").chars().collect();
            let found = token_at(&chars, 0, chars.len());
            assert!(
                matches!(&found, Some(Found { end, token: Token::Image { url, .. }, .. })
                    if url == address && *end == source.chars().count()),
                "{source}: {found:?}"
            );
        }
    }

    #[test]
    fn adjacent_elements_in_one_raw_span_are_separate() {
        let got = found("é[^1][^b]$x$", &[(1, 12)]);
        let sources: Vec<&str> = got.iter().map(|(s, _)| s.as_str()).collect();
        assert_eq!(sources, ["[^1]", "[^b]", "$x$"]);
    }

    #[test]
    fn references_end_before_punctuation_and_need_a_known_kind() {
        let got = found("Voir @fig:gs-1. Et a@fig:x, @smith2020 ou (@eq:m).", &[]);
        let sources: Vec<&str> = got.iter().map(|(s, _)| s.as_str()).collect();
        assert_eq!(sources, ["@fig:gs-1", "@smith2020", "@eq:m"]);
        assert!(matches!(got[1].1, Token::Cite { .. }), "{got:?}");
    }

    #[test]
    fn a_wiki_link_shows_its_alias_or_target() {
        let w = Wiki::parse("Notes/Calib#2026|les notes");
        assert_eq!(
            (w.target.as_str(), w.anchor.as_deref()),
            ("Notes/Calib", Some("2026"))
        );
        assert_eq!(w.shown(), "les notes");
        assert_eq!(Wiki::parse("#Intro").shown(), "Intro");
    }

    #[test]
    fn typing_the_last_char_completes_an_element() {
        let at = |s: &str| {
            let c: Vec<char> = s.chars().collect();
            completed(&c, 0, c.len())
        };
        assert_eq!(at("soit $x^2$"), Some(5));
        assert_eq!(at("a $$x$$"), Some(2));
        assert_eq!(at("a $$x$"), None);
        assert_eq!(at("$5 and $"), None);
        assert_eq!(at("note[^a]"), Some(4));
        assert_eq!(at("[[Note]]"), Some(0));
        assert_eq!(at("![[i.png]]"), Some(0));
        assert_eq!(at("plain [link]"), None);
        assert_eq!(at("a <!-- b -->"), Some(2));
        assert_eq!(at("a <!-- b --> c -->"), None);
    }
}
