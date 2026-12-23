//! Images in exports: a document shows `![alt](attachments/fig.png){width=70%}`, and the exported file
//! should hold the picture itself. The model keeps the image as a `Raw` span and its Pandoc attributes as
//! the plain text right after it; this module recognises the pair and loads the picture.
//!
//! Nothing is fetched from the network here, and [`load_from`] reads only files inside the document's
//! folder (relative paths that don't climb out of it). The app's own loader decides what else a picture
//! can be: a document received from someone else must not pull other files of the user's into an export.

use std::path::{Component, Path, PathBuf};

/// The text width of an exported page, in points (A4 with 2.5 cm margins, as the PDF export lays out):
/// what `width=70%` is a percentage of.
pub const TEXT_WIDTH: f32 = 453.5;

/// The largest picture file an export reads.
const MAX_FILE: u64 = 64 * 1024 * 1024;

/// An image as written in Markdown: `![alt](dest "title")`.
#[derive(Debug, PartialEq)]
pub struct Source {
    pub alt: String,
    pub dest: String,
}

/// Reads `![alt](dest)` or `![alt](<dest> "title")`, when `s` is exactly one inline image.
pub fn parse(s: &str) -> Option<Source> {
    let rest = s.strip_prefix("![")?;
    // The alt text ends at the `]` that balances the opening `[`.
    let mut depth = 0usize;
    let mut close = None;
    let mut escaped = false;
    for (i, c) in rest.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '[' => depth += 1,
            ']' if depth == 0 => {
                close = Some(i);
                break;
            }
            ']' => depth -= 1,
            _ => {}
        }
    }
    let close = close?;
    let alt = &rest[..close];
    let inner = rest[close + 1..]
        .strip_prefix('(')?
        .strip_suffix(')')?
        .trim();
    let dest = if let Some(r) = inner.strip_prefix('<') {
        r.split_once('>')?.0.to_owned()
    } else {
        inner.split_whitespace().next().unwrap_or("").to_owned()
    };
    let dest = if is_remote(&dest) {
        // A web address stays as it is, escapes included.
        dest
    } else {
        String::from_utf8(craft_flow::percent_decode(&dest)).ok()?
    };
    Some(Source {
        alt: plain_alt(alt),
        dest,
    })
}

/// The alt text without its Markdown formatting.
fn plain_alt(alt: &str) -> String {
    let refs = craft_markdown::Refs::default();
    craft_markdown::parse_inlines(alt, &craft_flow::Fmt::default(), 0, &refs)
        .iter()
        .filter_map(|i| match i {
            craft_flow::Inline::Text(t, _) => Some(t.as_str()),
            _ => None,
        })
        .collect()
}

/// The Pandoc attribute block (`{#fig:x width=70%}`) at the start of `s`: its length in chars and its
/// width and height in points, when given.
pub fn attributes(s: &str) -> Option<(usize, Option<f32>, Option<f32>)> {
    let inner = s.strip_prefix('{')?;
    let end = inner.find(['}', '\n'])?;
    if !inner[end..].starts_with('}') {
        return None;
    }
    let body = &inner[..end];
    let (mut w, mut h) = (None, None);
    for token in body.split_whitespace() {
        if let Some((key, value)) = token.split_once('=') {
            let value = value.trim_matches('"');
            match key {
                "width" => w = length(value),
                "height" => h = length(value),
                _ => {}
            }
        } else if !(token.starts_with('#') || token.starts_with('.')) {
            // Not an attribute list: braces in the text.
            return None;
        }
    }
    Some((body.chars().count() + 2, w, h))
}

/// A Pandoc length in points: `70%` (of the text width), `5cm`, `40mm`, `2in`, `300px`, `200pt`, `200`.
fn length(v: &str) -> Option<f32> {
    let split = v
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(v.len());
    let n: f32 = v[..split].parse().ok()?;
    let pt = match &v[split..] {
        "%" => n / 100.0 * TEXT_WIDTH,
        "cm" => n * 72.0 / 2.54,
        "mm" => n * 72.0 / 25.4,
        "in" => n * 72.0,
        "pt" => n,
        "px" | "" => n * 0.75,
        _ => return None,
    };
    (pt.is_finite() && pt > 0.0).then_some(pt)
}

/// The width attribute of a picture shown `w` points wide in a file, when that isn't about the size it
/// would have without one.
pub fn width_of(data: &[u8], w: f32) -> Option<String> {
    let (px, _) = craft_flow::image_px(data)?;
    let own = (px as f32 * 0.75).clamp(1.0, TEXT_WIDTH);
    let shown = w.min(TEXT_WIDTH);
    if !shown.is_finite() || shown <= 0.0 || (shown / own - 1.0).abs() < 0.1 {
        return None;
    }
    Some(format!(
        "{}%",
        (shown / TEXT_WIDTH * 100.0).round().max(1.0)
    ))
}

/// Whether `dest` names a resource on the network (or anywhere but a local file).
pub fn is_remote(dest: &str) -> bool {
    // A scheme: letters, then `:`, but not a Windows drive letter.
    match dest.split_once(':') {
        Some((scheme, _)) => {
            scheme.len() > 1
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        }
        None => false,
    }
}

/// The file `dest` names inside `dir`, when it is a relative path that stays inside it.
pub fn resolve(dir: &Path, dest: &str) -> Option<PathBuf> {
    if dest.is_empty() || is_remote(dest) {
        return None;
    }
    let mut rel = PathBuf::new();
    for c in Path::new(dest).components() {
        match c {
            Component::Normal(p) => rel.push(p),
            Component::CurDir => {}
            Component::ParentDir => {
                if !rel.pop() {
                    return None;
                }
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    (!rel.as_os_str().is_empty()).then(|| dir.join(rel))
}

/// Loads the pictures of a document saved in `dir`, as [`crate::export`] wants them.
pub fn load_from(dir: &Path) -> impl Fn(&str) -> Option<Vec<u8>> + '_ {
    move |dest| {
        let path = resolve(dir, dest)?;
        if std::fs::metadata(&path).ok()?.len() > MAX_FILE {
            return None;
        }
        std::fs::read(path).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_image_with_title_brackets_and_escapes() -> Result<(), &'static str> {
        let s = parse(r#"![a [b] *c*](<my fig.png> "Title")"#).ok_or("not an image")?;
        assert_eq!(s.dest, "my fig.png");
        assert_eq!(s.alt, "a [b] c");
        assert_eq!(
            parse("![x](a%20b.png)").ok_or("not an image")?.dest,
            "a b.png"
        );
        assert_eq!(parse("![x](a.png) and more"), None);
        assert_eq!(parse("[x](a.png)"), None);
        Ok(())
    }

    #[test]
    fn attribute_blocks_give_their_size_and_braces_in_text_are_not_one() -> Result<(), &'static str>
    {
        let (n, w, h) = attributes("{#fig:gs width=50%} rest").ok_or("no attributes")?;
        assert_eq!(n, "{#fig:gs width=50%}".chars().count());
        assert_eq!(w, Some(TEXT_WIDTH / 2.0));
        assert_eq!(h, None);
        let (_, w, _) = attributes("{width=2in}").ok_or("no attributes")?;
        assert_eq!(w, Some(144.0));
        assert_eq!(attributes("{a set of things}"), None);
        assert_eq!(attributes("{width=5cm"), None);
        Ok(())
    }

    #[test]
    fn only_relative_paths_inside_the_folder_resolve() {
        let dir = Path::new("/notes");
        assert_eq!(
            resolve(dir, "attachments/../fig.png"),
            Some(PathBuf::from("/notes/fig.png"))
        );
        assert_eq!(resolve(dir, "../secret.png"), None);
        assert_eq!(resolve(dir, "a/../../secret.png"), None);
        assert_eq!(resolve(dir, "/etc/secret.png"), None);
        assert_eq!(resolve(dir, "https://example.org/a.png"), None);
        assert_eq!(resolve(dir, "file:///a.png"), None);
    }
}
