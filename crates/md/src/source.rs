//! For showing Markdown as text: which characters are syntax, to grey them out, and where a block starts.
//! Only the look depends on this: a character taken for syntax by mistake is shown all the same.

use std::ops::Range;

use feuillet_core::{Document, NewBlock};

/// What the lines being read are in.
enum In {
    Text,
    Front,
    /// A code block, until a line with this fence.
    Code(String),
}

/// The bytes of `markdown` that are syntax, in order and without overlaps.
pub fn markers(markdown: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut state = In::Text;
    let mut start = 0;
    for (n, full) in markdown.split_inclusive('\n').enumerate() {
        let line = full.trim_end_matches(['\n', '\r']);
        let all = start..start + line.len();
        let first = out.len();
        match &state {
            In::Front => {
                if matches!(line.trim_end(), "---" | "...") {
                    out.push(all);
                    state = In::Text;
                }
            }
            In::Code(fence) => {
                let inner = line.trim_start_matches([' ', '>']);
                if inner.starts_with(fence.as_str())
                    && inner.trim_end().chars().all(|c| fence.starts_with(c))
                {
                    out.push(all);
                    state = In::Text;
                }
            }
            In::Text if n == 0 && line.trim_end() == "---" => {
                out.push(all);
                state = In::Front;
            }
            In::Text => {
                let at = prefix(line);
                let rest = &line[at..];
                if let Some(fence) = fence(rest) {
                    out.push(all);
                    state = In::Code(fence);
                } else if is_rule(rest) {
                    out.push(all);
                } else {
                    if at > 0 {
                        out.push(start..start + at);
                    }
                    inline(rest, start + at, &mut out);
                }
            }
        }
        // Closing marks are found with their opening ones, before what is between them.
        out[first..].sort_by_key(|r| r.start);
        start += full.len();
    }
    out
}

/// How many bytes at the start of a line say what the block is: quote bars, `#`s, list markers, `[x]`,
/// a callout's kind, a footnote's label.
fn prefix(line: &str) -> usize {
    let mut at = 0;
    loop {
        let rest = &line[at..];
        let blank = rest.len() - rest.trim_start_matches(' ').len();
        let after = &rest[blank..];
        let more = if after.starts_with('>') {
            1
        } else if let Some(item) = list_marker(after) {
            let boxed = ["[ ] ", "[x] ", "[X] "];
            item + boxed
                .iter()
                .find(|b| after[item..].starts_with(**b))
                .map_or(0, |b| b.len())
        } else {
            let head = after.len() - after.trim_start_matches('#').len();
            let heading = (1..=6).contains(&head) && after[head..].starts_with(' ');
            let block = if heading {
                head + 1
            } else if after.starts_with("[!") {
                let end = after.find(']').map_or(0, |i| i + 1);
                end + usize::from(end > 0 && after[end..].starts_with(['-', '+']))
            } else if after.starts_with("[^") {
                after.find("]:").map_or(0, |i| i + 2)
            } else {
                0
            };
            return if block > 0 { at + blank + block } else { at };
        };
        at += blank + more;
    }
}

/// `- `, `* `, `+ `, `12. ` or `3) `: its length.
fn list_marker(s: &str) -> Option<usize> {
    let digits = s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let signs: &[char] = if digits > 0 {
        &['.', ')']
    } else {
        &['-', '*', '+']
    };
    let rest = s[digits..].strip_prefix(signs)?;
    rest.starts_with(' ').then_some(digits + 2)
}

/// The fence a line opens a code block with.
fn fence(s: &str) -> Option<String> {
    let s = s.trim_start();
    ['`', '~'].into_iter().find_map(|c| {
        let n = s.len() - s.trim_start_matches(c).len();
        (n >= 3 && !s[n..].contains(c)).then(|| c.to_string().repeat(n))
    })
}

/// A divider, or the line under a table's header.
fn is_rule(s: &str) -> bool {
    let s = s.trim();
    let divider = |c: char| s.len() >= 3 && s.chars().all(|d| d == c);
    divider('-')
        || divider('*')
        || divider('_')
        || crate::grid::is_border(s)
        || (s.starts_with('|') && s.contains('-') && s.chars().all(|c| "|-: ".contains(c)))
}

/// The syntax inside a line. `at` is where `line` starts in the whole text.
fn inline(line: &str, at: usize, out: &mut Vec<Range<usize>>) {
    let table = line.trim_start().starts_with('|');
    let mut i = 0;
    // The end of a link's text, which is marked when its start is found.
    let mut skip_to: Vec<Range<usize>> = Vec::new();
    while let Some(c) = line[i..].chars().next() {
        if let Some(r) = skip_to.iter().find(|r| r.start == i && !r.is_empty()) {
            i = r.end;
            continue;
        }
        let rest = &line[i..];
        let mut mark = |from: usize, to: usize| out.push(at + from..at + to);
        let run = rest.len() - rest.trim_start_matches(c).len();
        let spaced = |s: Option<char>| s.is_none_or(char::is_whitespace);
        let (before, after) = (
            line[..i].chars().next_back(),
            line[i + run..].chars().next(),
        );
        let next = match c {
            '\\' if rest[1..].starts_with(|c: char| c.is_ascii_punctuation()) => {
                mark(i, i + 1);
                i + 2
            }
            '`' | '$' => {
                let open = &rest[..run];
                // Its content is no Markdown.
                match rest[run..].find(open).filter(|n| *n > 0) {
                    Some(n) => {
                        mark(i, i + run);
                        mark(i + run + n, i + 2 * run + n);
                        i + 2 * run + n
                    }
                    None => {
                        // Alone on its line, `$$` opens or closes a formula.
                        if open == "$$" {
                            mark(i, i + run);
                        }
                        i + run
                    }
                }
            }
            '*' | '~' | '=' | '_' => {
                let long = c == '*' || (c == '_' || run == 2);
                let word = |s: Option<char>| s.is_some_and(char::is_alphanumeric);
                let inside = c == '_' && word(before) && word(after);
                if long && !inside && !(spaced(before) && spaced(after)) {
                    mark(i, i + run);
                }
                i + run
            }
            '|' if table => {
                mark(i, i + 1);
                i + 1
            }
            '<' if rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/') => {
                match rest.find('>') {
                    Some(n) => {
                        mark(i, i + n + 1);
                        i + n + 1
                    }
                    None => i + 1,
                }
            }
            '{' if rest[1..].starts_with(['#', '.']) || rest.contains('=') => {
                match rest.find('}') {
                    Some(n) => {
                        mark(i, i + n + 1);
                        i + n + 1
                    }
                    None => i + 1,
                }
            }
            '^' if spaced(before)
                && rest[1..]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-') =>
            {
                mark(i, line.len());
                line.len()
            }
            '[' if rest.starts_with("[^") => match rest.find(']') {
                Some(n) => {
                    mark(i, i + n + 1);
                    i + n + 1
                }
                None => i + 1,
            },
            '[' if rest.starts_with("[[") => match rest.find("]]") {
                Some(n) => {
                    let label = rest[..n].find('|').map_or(2, |p| p + 1);
                    mark(i, i + label);
                    mark(i + n, i + n + 2);
                    i + n + 2
                }
                None => i + 2,
            },
            '[' => {
                if let Some(target) = link_target(rest) {
                    let image = usize::from(before == Some('!'));
                    mark(i - image, i + 1);
                    let target = i + target.start..i + target.end;
                    mark(target.start, target.end);
                    skip_to.push(target);
                }
                i + 1
            }
            _ => i + c.len_utf8(),
        };
        i = next;
    }
}

/// `](address)` of the link that starts `s`.
fn link_target(s: &str) -> Option<Range<usize>> {
    let mut depth = 0;
    let mut escaped = false;
    let mut close = None;
    for (i, c) in s.char_indices() {
        match c {
            _ if escaped => {
                escaped = false;
                continue;
            }
            '\\' => escaped = true,
            '[' => depth += 1,
            ']' if depth == 1 => {
                close = Some(i);
                break;
            }
            ']' => depth -= 1,
            _ => {}
        }
    }
    let close = close?;
    let after = s[close + 1..].strip_prefix('(')?;
    let mut depth = 1;
    for (i, c) in after.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth == 1 => return Some(close..close + 2 + i + 1),
            ')' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// About where block `index` of `doc` starts in `markdown`, its text as written by Feuillet or as another
/// program left it: a byte offset at the start of a line.
pub fn block_start(doc: &Document, index: usize, markdown: &str) -> usize {
    let blocks: Vec<NewBlock> = doc
        .blocks()
        .iter()
        .take(index)
        .map(NewBlock::from)
        .collect();
    let before = crate::write_blocks(doc.front_matter.as_deref(), &blocks);
    let same = before
        .trim_end()
        .bytes()
        .zip(markdown.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let mut from = same;
    while !markdown.is_char_boundary(from) {
        from -= 1;
    }
    let words: String = doc.blocks().get(index).map_or_else(String::new, |b| {
        b.text.split_whitespace().next().unwrap_or("").to_owned()
    });
    let found = markdown[from..].find(&words).map_or(from, |i| from + i);
    markdown[..found].rfind('\n').map_or(0, |i| i + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text without its syntax.
    fn bare(md: &str) -> String {
        let mut out = String::new();
        let mut from = 0;
        for r in markers(md) {
            assert!(r.start >= from, "in order: {r:?} in {md:?}");
            out.push_str(&md[from..r.start]);
            from = r.end;
        }
        out + &md[from..]
    }

    #[test]
    fn syntax_is_told_from_text() {
        for (md, text) in [
            ("## Été **très** *chaud*", "Été très chaud"),
            ("> - [x] fait ~~hier~~", "fait hier"),
            (
                "12. un [lien *vif*](https://e.fr/a_(b)) là",
                "un lien vif là",
            ),
            (
                "`a*b*` et 2 * 3 * 4, snake_case_name",
                "a*b* et 2 * 3 * 4, snake_case_name",
            ),
            ("[[Note|la note]] et [[Autre]]", "la note et Autre"),
            ("Prix : 5 $ (environ) [sic]", "Prix : 5 $ (environ) [sic]"),
            ("```rust\nlet a = *b;\n```\n*x*", "\nlet a = *b;\n\nx"),
            (
                "---\ntitle: *a*\n---\n\nTexte ^abc",
                "\ntitle: *a*\n\n\nTexte ",
            ),
            ("| a | **b** |\n| --- | :-: |", " a  b \n"),
            (r"1\. \*non\*", "1. *non*"),
            ("$x_1$ ![Vue](v.png){width=50%}", "x_1 Vue"),
        ] {
            assert_eq!(bare(md), text, "{md}");
        }
    }

    #[test]
    fn a_block_is_found_in_the_file() {
        let md = "---\ntitle: T\n---\n\n# Un\n\nUn deux\n\n- a\n- b\n\n> cité\n";
        let doc = crate::read(md);
        let lines: Vec<&str> = (0..doc.blocks().len())
            .filter_map(|i| md[block_start(&doc, i, md)..].lines().next())
            .collect();
        assert_eq!(lines, ["# Un", "Un deux", "- a", "- b", "> cité"]);
        // Written another way by another program.
        let md = "# Un #\n\n* a\n* b\n";
        assert!(md[block_start(&crate::read(md), 2, md)..].starts_with("* b"));
    }
}
