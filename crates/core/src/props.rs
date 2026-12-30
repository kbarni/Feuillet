//! Document properties: the simple top-level entries of the YAML front matter (`title: …`, `tags: [a, b]`,
//! `date: 2026-05-01`), read and changed without a YAML library. A change rewrites only the lines of the
//! entry it touches, so comments, key order and everything the panel can't show (nested maps, multi-line
//! strings, anchors) stay exactly as they were. Such entries are reported as [`Value::Complex`].
//!
//! The front matter string is the whole block as read from the file, delimiters included
//! (`---\ntitle: Essai\n---\n\n`).

/// The value of a property.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// One line of text (unquoted).
    Text(String),
    /// A list of one-line items.
    List(Vec<String>),
    /// Anything else: shown, not edited by field.
    Complex,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Property {
    pub key: String,
    pub value: Value,
}

/// Why a change was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PropError {
    /// The front matter doesn't have the expected `---` lines; it can only be edited as text.
    Unrecognised,
    /// A key must be one line, without `:` or `#`, and not start with `-`, a quote or a bracket.
    BadKey,
    /// The key is already used.
    Duplicate,
    /// No property has this key.
    NoSuchKey,
    /// A line of the YAML is `---` or `...`, which would end the front matter early.
    Delimiter,
    /// A word goal is a number.
    NotANumber,
}

impl std::fmt::Display for PropError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            PropError::Unrecognised => "the front matter can only be edited as text",
            PropError::BadKey => "a property name must be one line, without a colon",
            PropError::Duplicate => "a property with this name already exists",
            PropError::NoSuchKey => "no property has this name",
            PropError::Delimiter => "a line of three dashes or dots would end the properties early",
            PropError::NotANumber => "a word goal is a number",
        })
    }
}

impl std::error::Error for PropError {}

/// The front matter split into its parts. `body` lines keep their line ending.
struct Parts<'a> {
    head: &'a str,
    body: Vec<&'a str>,
    tail: &'a str,
    eol: &'static str,
}

fn split(fm: &str) -> Option<Parts<'_>> {
    let eol = if fm.contains("\r\n") { "\r\n" } else { "\n" };
    let lines: Vec<&str> = fm.split_inclusive('\n').collect();
    let first = lines.first()?;
    if first.trim_end() != "---" {
        return None;
    }
    let close = (1..lines.len())
        .rev()
        .find(|&i| matches!(lines[i].trim_end(), "---" | "..."))?;
    let head = &fm[..first.len()];
    let tail_start: usize = lines[..close].iter().map(|l| l.len()).sum();
    Some(Parts {
        head,
        body: lines[1..close].to_vec(),
        tail: &fm[tail_start..],
        eol,
    })
}

fn join(head: &str, body: &[String], tail: &str) -> String {
    let mut out = String::from(head);
    for l in body {
        out.push_str(l);
    }
    out.push_str(tail);
    out
}

/// A top-level entry: its key (if it is a `key:` line) and the lines it spans in the body.
struct Entry {
    key: Option<String>,
    lines: std::ops::Range<usize>,
}

/// The key of a `key: …` line at column 0.
fn key_of(line: &str) -> Option<&str> {
    let line = line.trim_end();
    let first = line.chars().next()?;
    if first.is_whitespace() || matches!(first, '#' | '-' | '?' | '"' | '\'' | '[' | '{') {
        return None;
    }
    let colon = line
        .find(": ")
        .or_else(|| line.ends_with(':').then(|| line.len() - 1))?;
    Some(&line[..colon])
}

fn entries(body: &[&str]) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for (i, l) in body.iter().enumerate() {
        let t = l.trim_end();
        // A continuation: indented, blank, or a block-list item at column 0 under a `key:` line.
        let continues =
            t.is_empty() || t.starts_with(' ') || t.starts_with('\t') || t.starts_with("- ");
        match (continues, out.last_mut()) {
            (true, Some(last)) if last.key.is_some() => last.lines.end = i + 1,
            _ => out.push(Entry {
                key: if continues {
                    None
                } else {
                    key_of(t).map(str::to_owned)
                },
                lines: i..i + 1,
            }),
        }
    }
    // Trailing blank lines belong to no entry, so a new property goes before them... after the last one.
    for e in &mut out {
        while e.lines.len() > 1 && body[e.lines.end - 1].trim().is_empty() {
            e.lines.end -= 1;
        }
    }
    out
}

/// A one-line scalar: plain, or in single or double quotes.
fn scalar(s: &str) -> Option<String> {
    let s = s.trim();
    if let Some(inner) = s.strip_prefix('"').and_then(|r| r.strip_suffix('"')) {
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => match chars.next()? {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    't' => out.push('\t'),
                    _ => return None,
                },
                '"' => return None,
                c => out.push(c),
            }
        }
        return Some(out);
    }
    if let Some(inner) = s.strip_prefix('\'').and_then(|r| r.strip_suffix('\'')) {
        let unescaped = inner.replace("''", "'");
        // A lone quote inside ends the string: not a simple scalar.
        return (!inner.replace("''", "").contains('\'')).then_some(unescaped);
    }
    let first = s.chars().next()?;
    let special = matches!(
        first,
        '[' | ']' | '{' | '}' | '&' | '*' | '!' | '|' | '>' | '%' | '@' | '`' | '"' | '\''
    );
    if special || s.contains(" #") || s.contains(": ") || s.ends_with(':') || s == "-" {
        return None;
    }
    Some(s.to_owned())
}

/// Items of a flow list `[a, "b, c"]`, when they are all simple scalars.
fn flow_list(s: &str) -> Option<Vec<String>> {
    let inner = s.trim().strip_prefix('[')?.strip_suffix(']')?;
    if inner.trim().is_empty() {
        return Some(Vec::new());
    }
    let mut items = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for c in inner.chars() {
        if escaped {
            escaped = false;
            cur.push(c);
            continue;
        }
        match (quote, c) {
            (Some('"'), '\\') => {
                escaped = true;
                cur.push(c);
            }
            (None, '"' | '\'') if cur.trim().is_empty() => {
                quote = Some(c);
                cur.push(c);
            }
            (Some(q), c) if c == q => {
                quote = None;
                cur.push(c);
            }
            (None, ',') => items.push(std::mem::take(&mut cur)),
            (None, '[' | ']' | '{' | '}') => return None,
            _ => cur.push(c),
        }
    }
    items.push(cur);
    items.iter().map(|i| scalar(i)).collect()
}

fn value_of(body: &[&str], e: &Entry, key: &str) -> Value {
    let first = body[e.lines.start].trim_end();
    let rest = first[key.len() + 1..].trim();
    let more: Vec<&str> = body[e.lines.start + 1..e.lines.end]
        .iter()
        .map(|l| l.trim_end())
        .collect();
    if more.is_empty() {
        if rest.is_empty() {
            return Value::Text(String::new());
        }
        if rest.starts_with('[') {
            return flow_list(rest).map_or(Value::Complex, Value::List);
        }
        return scalar(rest).map_or(Value::Complex, Value::Text);
    }
    if !rest.is_empty() {
        return Value::Complex;
    }
    let items: Option<Vec<String>> = more
        .iter()
        .map(|l| l.trim_start().strip_prefix("- ").and_then(scalar))
        .collect();
    items.map_or(Value::Complex, Value::List)
}

/// The properties, in file order. Front matter that isn't recognised has none.
pub fn properties(fm: Option<&str>) -> Vec<Property> {
    let Some(p) = fm.and_then(split) else {
        return Vec::new();
    };
    entries(&p.body)
        .iter()
        .filter_map(|e| {
            let key = e.key.as_deref()?;
            Some(Property {
                key: key.to_owned(),
                value: value_of(&p.body, e, key),
            })
        })
        .collect()
}

/// The text between the `---` lines (what "Edit as YAML" shows).
pub fn body(fm: Option<&str>) -> Option<String> {
    let p = fm.and_then(split)?;
    Some(p.body.concat())
}

/// A property name the panel can write.
pub fn valid_key(key: &str) -> bool {
    !key.trim().is_empty()
        && key.trim() == key
        && !key.contains(['\n', '\r', '\t', ':', '#'])
        && key_of(&format!("{key}:")) == Some(key)
}

/// A scalar written so it reads back as `s`: plain when that is safe, double-quoted otherwise.
fn write_scalar(s: &str, in_flow: bool) -> String {
    let plain_ok = !s.is_empty()
        && s.trim() == s
        && !s.contains(['\n', '\r', '\t'])
        && !(in_flow && s.contains([',', '[', ']', '{', '}']))
        // To YAML, a comment, a list item and a key.
        && !s.starts_with('#')
        && !["- ", "? "].iter().any(|p| s.starts_with(p))
        && s != "?"
        && scalar(s).as_deref() == Some(s);
    if plain_ok {
        return s.to_owned();
    }
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            // A line break has no place in a one-line value.
            '\n' | '\r' => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A value as it is written after `key: `, in quotes if other programs would misread it.
pub fn scalar_text(s: &str) -> String {
    write_scalar(s, false)
}

/// The lines for `key: value`. A list keeps the style of `old` lines (flow or block, indent).
fn write_entry(key: &str, value: &Value, old: &[&str], eol: &str) -> Option<Vec<String>> {
    match value {
        Value::Complex => None,
        Value::Text(t) if t.is_empty() => Some(vec![format!("{key}:{eol}")]),
        Value::Text(t) => Some(vec![format!("{key}: {}{eol}", write_scalar(t, false))]),
        Value::List(items) => {
            // An empty `[]` (as a new list is written) sets no style: items then go one per line.
            let flow = old.first().is_some_and(|l| {
                let v = l.trim_end()[key.len() + 1..].trim();
                v.starts_with('[') && v.trim_start_matches('[').trim_start() != "]"
            });
            if flow || items.is_empty() {
                let inner: Vec<String> = items.iter().map(|i| write_scalar(i, true)).collect();
                return Some(vec![format!("{key}: [{}]{eol}", inner.join(", "))]);
            }
            let indent = old
                .get(1)
                .map_or("  ", |l| &l[..l.len() - l.trim_start().len()]);
            let mut out = vec![format!("{key}:{eol}")];
            out.extend(
                items
                    .iter()
                    .map(|i| format!("{indent}- {}{eol}", write_scalar(i, false))),
            );
            Some(out)
        }
    }
}

/// Sets a property, adding it at the end when it is new, and creating the front matter when there is
/// none. Setting [`Value::Complex`] changes nothing.
pub fn set(fm: Option<&str>, key: &str, value: &Value) -> Result<Option<String>, PropError> {
    if !valid_key(key) {
        return Err(PropError::BadKey);
    }
    let Some(fm) = fm else {
        let Some(lines) = write_entry(key, value, &[], "\n") else {
            return Ok(None);
        };
        return Ok(Some(join("---\n", &lines, "---\n\n")));
    };
    let p = split(fm).ok_or(PropError::Unrecognised)?;
    let es = entries(&p.body);
    let mut body: Vec<String> = p.body.iter().map(|l| (*l).to_owned()).collect();
    match es.iter().find(|e| e.key.as_deref() == Some(key)) {
        Some(e) => {
            let Some(lines) = write_entry(key, value, &p.body[e.lines.clone()], p.eol) else {
                return Ok(Some(fm.to_owned()));
            };
            body.splice(e.lines.clone(), lines);
        }
        None => {
            let Some(lines) = write_entry(key, value, &[], p.eol) else {
                return Ok(Some(fm.to_owned()));
            };
            // After the last entry, before trailing blank lines.
            let at = es.last().map_or(0, |e| e.lines.end);
            body.splice(at..at, lines);
        }
    }
    Ok(Some(join(p.head, &body, p.tail)))
}

/// Removes a property. Removing the last thing in the front matter removes the front matter.
pub fn remove(fm: Option<&str>, key: &str) -> Result<Option<String>, PropError> {
    let fm = fm.ok_or(PropError::NoSuchKey)?;
    let p = split(fm).ok_or(PropError::Unrecognised)?;
    let e = entries(&p.body)
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .ok_or(PropError::NoSuchKey)?;
    let mut body: Vec<String> = p.body.iter().map(|l| (*l).to_owned()).collect();
    body.drain(e.lines);
    if body.iter().all(|l| l.trim().is_empty()) {
        return Ok(None);
    }
    Ok(Some(join(p.head, &body, p.tail)))
}

/// Replaces the text between the `---` lines ("Edit as YAML"). Empty text removes the front matter.
pub fn with_body(fm: Option<&str>, body: &str) -> Result<Option<String>, PropError> {
    if body.lines().any(|l| matches!(l.trim_end(), "---" | "...")) {
        return Err(PropError::Delimiter);
    }
    if body.trim().is_empty() {
        return Ok(None);
    }
    let (head, tail, eol) = match fm.and_then(split) {
        Some(p) => (p.head.to_owned(), p.tail.to_owned(), p.eol),
        None => ("---\n".to_owned(), "---\n\n".to_owned(), "\n"),
    };
    let mut text = body.replace("\r\n", "\n");
    if !text.ends_with('\n') {
        text.push('\n');
    }
    if eol == "\r\n" {
        text = text.replace('\n', "\r\n");
    }
    Ok(Some(format!("{head}{text}{tail}")))
}

/// The document's language (`lang:`), lower case, when it is a plain language tag.
pub fn language(fm: Option<&str>) -> Option<String> {
    match properties(fm).into_iter().find(|p| p.key == "lang")?.value {
        Value::Text(t)
            if !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') =>
        {
            Some(t.to_ascii_lowercase())
        }
        _ => None,
    }
}

/// The property that says how exports are laid out.
pub const LAYOUT: &str = "layout";
/// The layout of a novel.
pub const BOOK: &str = "book";
/// The layout publishers ask for: double spacing, the author, the title and the number on each page.
pub const MANUSCRIPT: &str = "manuscript";

/// The property that puts a table of contents in a book.
pub const CONTENTS: &str = "toc";
/// The property that leaves out the title page of a book, when it says no.
pub const TITLE_PAGE: &str = "title-page";

/// Whether a property says yes or no; `None` when it says neither, or isn't there.
pub fn says(fm: Option<&str>, key: &str) -> Option<bool> {
    let p = properties(fm).into_iter().find(|p| p.key == key)?;
    let Value::Text(t) = p.value else { return None };
    match t.trim().to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" => Some(true),
        "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

/// The layout the document asks for, lower case; `None` for the usual one, a report's.
pub fn layout(fm: Option<&str>) -> Option<String> {
    match properties(fm).into_iter().find(|p| p.key == LAYOUT)?.value {
        Value::Text(t) => Some(t.trim().to_lowercase()).filter(|t| !t.is_empty() && t != "report"),
        _ => None,
    }
}

/// The property with the number of words the document should have.
pub const WORD_GOAL: &str = "word-goal";

/// The number of words the document should have, when it says one.
pub fn word_goal(fm: Option<&str>) -> Option<usize> {
    let goal = properties(fm).into_iter().find(|p| p.key == WORD_GOAL)?;
    match goal.value {
        Value::Text(t) => parse_goal(&t),
        _ => None,
    }
}

/// How much of a goal is written, in percent; 100 only when it is reached.
pub fn goal_percent(words: usize, goal: usize) -> usize {
    words.saturating_mul(100) / goal.max(1)
}

/// A number of words as typed, with or without spaces between the thousands; zero is no goal.
pub fn parse_goal(text: &str) -> Option<usize> {
    let digits: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    digits.parse().ok().filter(|n| *n > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FM: &str = "---\n# notes\ntitle: \"Essai : un\"\ntags:\n  - a\n  - b\nauthor:\n  name: X\nlang: fr\n---\n\n";

    #[test]
    fn reads_simple_values_and_marks_the_rest_complex() {
        let props = properties(Some(FM));
        let get = |k: &str| props.iter().find(|p| p.key == k).map(|p| p.value.clone());
        assert_eq!(get("title"), Some(Value::Text("Essai : un".into())));
        assert_eq!(get("tags"), Some(Value::List(vec!["a".into(), "b".into()])));
        assert_eq!(get("author"), Some(Value::Complex));
        assert_eq!(get("lang"), Some(Value::Text("fr".into())));
        assert_eq!(props.len(), 4, "the comment is not a property");
    }

    #[test]
    fn values_other_programs_would_misread_are_quoted() -> Result<(), PropError> {
        let odd = ["#todo", "- x", "? a", "a # b"];
        for v in odd {
            let text = Value::Text(v.into());
            let fm = set(None, "title", &text)?;
            let line = format!("title: \"{v}\"\n");
            assert!(fm.as_deref().is_some_and(|f| f.contains(&line)), "{fm:?}");
            assert_eq!(properties(fm.as_deref())[0].value, text);
        }
        let list = Value::List(odd.map(str::to_owned).to_vec());
        let fm = set(Some(FM), "tags", &list)?;
        let written = fm.as_deref().unwrap_or_default();
        assert!(written.contains("  - \"#todo\"\n"), "{written}");
        Ok(())
    }

    #[test]
    fn a_word_goal_is_read_as_people_write_numbers() {
        let goal = |v: &str| word_goal(Some(&format!("---\nword-goal: {v}\n---\n")));
        assert_eq!(goal("1500"), Some(1500));
        assert_eq!(goal("1\u{202f}500"), Some(1500));
        for none in ["0", "-3", "beaucoup", ""] {
            assert_eq!(goal(none), None, "{none}");
        }
        assert_eq!(goal_percent(1499, 1500), 99, "not reached yet");
    }

    #[test]
    fn a_change_touches_only_its_lines() -> Result<(), PropError> {
        let tags = Value::List(vec!["a".into(), "b, c".into()]);
        let out = set(Some(FM), "tags", &tags)?.ok_or(PropError::NoSuchKey)?;
        assert_eq!(out, FM.replace("  - b\n", "  - b, c\n"));
        let out = set(Some(FM), "date", &Value::Text("2026-05-01".into()))?
            .ok_or(PropError::NoSuchKey)?;
        assert_eq!(
            out,
            FM.replace("lang: fr\n", "lang: fr\ndate: 2026-05-01\n")
        );
        Ok(())
    }
}
