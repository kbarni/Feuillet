//! Callouts (`> [!note] Title`) and footnote definitions (`[^1]: …`): blocks that hold other blocks. Their
//! source is taken out of its container (the `> ` or the indentation) and read as a document of its own;
//! the writer does the reverse.

/// The lines of a quote without their `>`. `None` when a line has none (a lazy continuation), which can't
/// always be read alone.
pub fn unquote(source: &str) -> Option<Vec<&str>> {
    source
        .split('\n')
        .map(|l| {
            let t = l.trim_start_matches(' ');
            if l.len() - t.len() > 3 {
                return None;
            }
            let t = t.strip_prefix('>')?;
            Some(t.strip_prefix(' ').unwrap_or(t))
        })
        .collect()
}

/// The first line of a callout, without its `>`: kind, folded state and title source.
pub fn callout_head(line: &str) -> Option<(&str, Option<bool>, &str)> {
    let rest = line.strip_prefix("[!")?;
    let (kind, rest) = rest.split_once(']')?;
    if !is_kind(kind) {
        return None;
    }
    let (folded, rest) = match rest.as_bytes().first() {
        Some(b'-') => (Some(true), &rest[1..]),
        Some(b'+') => (Some(false), &rest[1..]),
        _ => (None, rest),
    };
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
        return None;
    }
    Some((kind, folded, rest.trim()))
}

/// Whether `s` can be a callout's kind.
pub fn is_kind(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || "-_".contains(c))
}

/// The label of a line that starts a footnote definition, and what follows the colon.
pub fn footnote_head(line: &str) -> Option<(&str, &str)> {
    let t = line.trim_start_matches(' ');
    if line.len() - t.len() > 3 {
        return None;
    }
    let (label, rest) = t.strip_prefix("[^")?.split_once("]:")?;
    is_label(label).then_some((label, rest.trim_start_matches([' ', '\t'])))
}

/// Whether `s` can be a footnote's label.
pub fn is_label(s: &str) -> bool {
    !s.is_empty()
        && !s.contains(|c: char| c.is_whitespace() || matches!(c, '[' | ']' | '^' | '\\' | '`'))
}

/// The lines after the first of a footnote definition, without their indentation: the rest of its first
/// paragraph (which may be unindented), then its other blocks. `None` when a line is indented too little.
pub fn unindent(lines: &[&str]) -> Option<Vec<String>> {
    let mut out = Vec::with_capacity(lines.len());
    let mut first_paragraph = true;
    for l in lines {
        if l.trim().is_empty() {
            first_paragraph = false;
            // Blanks past the indentation can be a line of code.
            out.push(l.strip_prefix("    ").unwrap_or("").to_owned());
        } else if let Some(t) = l.strip_prefix("    ").or_else(|| l.strip_prefix('\t')) {
            out.push(t.to_owned());
        } else if first_paragraph && l.trim_start().starts_with(char::is_alphanumeric) {
            out.push(l.trim_start().to_owned());
        } else {
            return None;
        }
    }
    Some(out)
}

/// Every label used as `[^label]` in `text`, once each.
pub fn labels(text: &str) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    for (i, _) in text.match_indices("[^") {
        if let Some((label, _)) = text[i + 2..].split_once(']')
            && is_label(label)
            && !out.contains(&label)
        {
            out.push(label);
        }
    }
    out
}

/// `text` with every line but the first prefixed: with `prefix`, or `blank` for empty lines.
pub fn prefix_lines(text: &str, prefix: &str, blank: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (i, l) in text.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
            out.push_str(if l.is_empty() { blank } else { prefix });
        }
        out.push_str(l);
    }
    out
}
