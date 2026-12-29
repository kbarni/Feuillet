//! Makes drawings readable for `usvg`, which knows only the older CSS. An SVG exported by draw.io, for one,
//! gives each colour as `light-dark(…)` or `var(…)`: unread, a line disappears and a shape is black. They
//! are replaced by the colour for a light page, which is also what the drawing's plain attributes say.

use std::borrow::Cow;
use std::ops::Range;

use resvg::usvg::roxmltree::{Document, Node, ParsingOptions};

/// How deep functions inside each other are read.
const MAX_DEPTH: usize = 16;

/// The feature of drawings with HTML inside, which `usvg` doesn't have.
const EXTENSIBILITY: &str = "http://www.w3.org/TR/SVG11/feature#Extensibility";

/// The drawing with what `usvg` can't read put in older terms; as it is when there is nothing to change.
pub(super) fn readable(bytes: &[u8]) -> Cow<'_, [u8]> {
    let text = std::str::from_utf8(bytes).ok();
    match text.and_then(rewrite) {
        Some(text) => Cow::Owned(text.into_bytes()),
        None => Cow::Borrowed(bytes),
    }
}

fn rewrite(text: &str) -> Option<String> {
    if !["light-dark(", "var(", EXTENSIBILITY]
        .iter()
        .any(|s| text.contains(s))
    {
        return None;
    }
    let options = ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let doc = Document::parse_with_options(text, options).ok()?;
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut resolve = |range: Range<usize>| {
        if let Some(css) = text.get(range.clone()).and_then(|css| light(css, 0)) {
            edits.push((range, css));
        }
    };
    for node in doc.descendants() {
        for attribute in node.attributes() {
            resolve(attribute.range_value());
        }
        if node.is_text() && node.parent().is_some_and(|p| p.has_tag_name("style")) {
            resolve(node.range());
        }
    }
    for node in doc.descendants().filter(is_empty_choice) {
        if let Some(attribute) = node.attribute_node("requiredFeatures") {
            edits.push((attribute.range(), String::new()));
        }
    }
    // What comes from an entity is found once for each use.
    edits.sort_by_key(|(range, _)| range.start);
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for (range, new) in edits {
        if range.start < done {
            continue;
        }
        out.push_str(&text[done..range.start]);
        out.push_str(&new);
        done = range.end;
    }
    out.push_str(&text[done..]);
    Some(out)
}

/// The empty group that draw.io puts before its notice "Text is not SVG - cannot display", for readers
/// that show HTML. The texts have a plain version too, which is shown, so the notice would be wrong.
fn is_empty_choice(node: &Node<'_, '_>) -> bool {
    node.has_tag_name("g")
        && !node.has_children()
        && node.attribute("requiredFeatures") == Some(EXTENSIBILITY)
        && node.parent().is_some_and(|p| p.has_tag_name("switch"))
}

/// `css` with each `light-dark(a, b)` as `a` and each `var(--name, b)` as `b`; `None` if it has none. A
/// `var` with no second part stays: the names' values aren't looked up.
fn light(css: &str, depth: usize) -> Option<String> {
    if depth == MAX_DEPTH {
        return None;
    }
    let mut out = String::new();
    // Up to where `css` is in `out`, and up to where it is searched.
    let (mut done, mut at) = (0, 0);
    while let Some(open) = css[at..].find('(').map(|i| at + i) {
        at = open + 1;
        let before = &css[done..open];
        let name = before
            .rfind(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_'))
            .map_or(before, |i| &before[i..])
            .trim_start_matches(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_'));
        let second = match name {
            "light-dark" => false,
            "var" => true,
            _ => continue,
        };
        let Some((comma, close)) = arguments(&css[at..]) else {
            break;
        };
        let Some(comma) = comma else {
            continue;
        };
        let chosen = if second {
            &css[at + comma + 1..at + close]
        } else {
            &css[at..at + comma]
        };
        let chosen = chosen.trim();
        out.push_str(&css[done..open - name.len()]);
        out.push_str(light(chosen, depth + 1).as_deref().unwrap_or(chosen));
        at += close + 1;
        done = at;
    }
    if done == 0 {
        return None;
    }
    out.push_str(&css[done..]);
    Some(out)
}

/// Where the first comma between arguments and the closing parenthesis are, after an opening one.
fn arguments(css: &str) -> Option<(Option<usize>, usize)> {
    let (mut depth, mut comma) = (0usize, None);
    for (i, c) in css.bytes().enumerate() {
        match c {
            b'(' => depth += 1,
            b')' if depth == 0 => return Some((comma, i)),
            b')' => depth -= 1,
            b',' if depth == 0 && comma.is_none() => comma = Some(i),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_for_light_and_dark_become_the_light_one() {
        for (css, expected) in [
            (
                "fill: light-dark(rgb(1, 2, 3), rgb(4, 5, 6)); stroke: light-dark(#abc, #def);",
                Some("fill: rgb(1, 2, 3); stroke: #abc;"),
            ),
            ("stroke:var(--fg, #000)", Some("stroke:#000")),
            ("var(--a, light-dark(var(--b, red), blue))", Some("red")),
            ("fill: rgb(1, 2, 3)", None),
            ("fill: var(--fg)", None),
            ("fill: my-var(--fg, red)", None),
            ("fill: light-dark(red, blue", None),
        ] {
            assert_eq!(light(css, 0).as_deref(), expected, "{css}");
        }
        // Not read to the end, but no stack overflow either.
        light(&"var(--a,".repeat(100_000), 0);
        let deep = "var(--a,".repeat(100_000) + &")".repeat(100_000);
        light(&deep, 0);
    }

    #[test]
    fn only_styles_change_not_the_words_of_the_drawing() {
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\"><style>a { fill: var(--x, red) }</style>\
                   <text style=\"fill: var(--x, red)\">var(--x, red)</text></svg>";
        let expected = "<svg xmlns=\"http://www.w3.org/2000/svg\"><style>a { fill: red }</style>\
                        <text style=\"fill: red\">var(--x, red)</text></svg>";
        assert_eq!(readable(svg.as_bytes()), expected.as_bytes());
    }
}
