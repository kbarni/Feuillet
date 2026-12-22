//! Pandoc attributes: `{#id .class key=value}`, after images, display math, table captions and headings.

use std::fmt;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Attrs {
    pub id: Option<String>,
    pub classes: Vec<String>,
    /// Keys and values in file order.
    pub kv: Vec<(String, String)>,
}

impl Attrs {
    pub fn is_empty(&self) -> bool {
        *self == Attrs::default()
    }

    /// The value of `key`, if set.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.kv
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Sets `key`, in place when it exists; `None` removes it.
    pub fn set(&mut self, key: &str, value: Option<&str>) {
        match (self.kv.iter().position(|(k, _)| k == key), value) {
            (Some(i), Some(v)) => self.kv[i].1 = v.to_owned(),
            (Some(i), None) => {
                self.kv.remove(i);
            }
            (None, Some(v)) => self.kv.push((key.to_owned(), v.to_owned())),
            (None, None) => {}
        }
    }

    /// Reads `{…}` (the whole string, braces included). `None` when it isn't an attribute block, or holds
    /// something writing it back would lose (two ids, an unterminated quote…).
    pub fn parse(s: &str) -> Option<Attrs> {
        let inner = s.strip_prefix('{')?.strip_suffix('}')?;
        let mut out = Attrs::default();
        let mut rest = inner.trim_start();
        while !rest.is_empty() {
            let word_end = |s: &str| s.find(char::is_whitespace).unwrap_or(s.len());
            if let Some(r) = rest.strip_prefix('#') {
                let (id, r) = r.split_at(word_end(r));
                if !is_name(id) || out.id.is_some() {
                    return None;
                }
                out.id = Some(id.to_owned());
                rest = r;
            } else if let Some(r) = rest.strip_prefix('.') {
                let (class, r) = r.split_at(word_end(r));
                if !is_name(class) {
                    return None;
                }
                out.classes.push(class.to_owned());
                rest = r;
            } else {
                let (key, r) = rest.split_once('=')?;
                if !is_name(key) || out.get(key).is_some() {
                    return None;
                }
                let (value, r) = match r.strip_prefix('"') {
                    Some(q) => {
                        let (v, r) = q.split_once('"')?;
                        if !r.is_empty() && !r.starts_with(char::is_whitespace) {
                            return None;
                        }
                        (v, r)
                    }
                    None => r.split_at(word_end(r)),
                };
                if value.contains(['\n', '\\']) {
                    return None;
                }
                out.kv.push((key.to_owned(), value.to_owned()));
                rest = r;
            }
            rest = rest.trim_start();
        }
        (!out.is_empty()).then_some(out)
    }

    /// Splits a trailing attribute block off `s`: the text before it (trailing blanks removed) and the
    /// attributes. `None` when `s` doesn't end with one.
    pub fn split_trailing(s: &str) -> Option<(&str, Attrs)> {
        let t = s.trim_end();
        if !t.ends_with('}') {
            return None;
        }
        let open = t.rfind('{')?;
        let attrs = Attrs::parse(&t[open..])?;
        Some((t[..open].trim_end(), attrs))
    }
}

/// Whether `s` can be an identifier, a class or a key: `fig:gs`, `my-class`, `width`.
pub fn is_name(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || "-_:.".contains(c))
}

impl fmt::Display for Attrs {
    /// `{#id .class key=value}`, values quoted when needed; nothing when empty.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_empty() {
            return Ok(());
        }
        let mut parts = Vec::new();
        parts.extend(self.id.iter().map(|id| format!("#{id}")));
        parts.extend(self.classes.iter().map(|c| format!(".{c}")));
        for (k, v) in &self.kv {
            let plain = !v.is_empty()
                && v.chars()
                    .all(|c| c.is_alphanumeric() || "-_:.%/".contains(c));
            // A value can't hold a quote or a line break in this syntax.
            let v = v.replace(['"', '\\'], "'").replace('\n', " ");
            parts.push(if plain {
                format!("{k}={v}")
            } else {
                format!("{k}=\"{v}\"")
            });
        }
        write!(f, "{{{}}}", parts.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attributes_survive_writing_and_reading() {
        let src = "{#fig:gs .wide width=60% colwidths=\"30,70\"}";
        let a = Attrs::parse(src).unwrap_or_default();
        assert_eq!(a.to_string(), src);
        assert_eq!(a.get("width"), Some("60%"));
        for bad in ["{}", "{=html}", "{#a #b}", "{text}", "{k=\"open}", "{#a b}"] {
            assert_eq!(Attrs::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn trailing_attributes_are_split_from_the_text() {
        let (text, a) = Attrs::split_trailing("Yield per plot {#tbl:yield}").unwrap_or_default();
        assert_eq!(
            (text, a.id.as_deref()),
            ("Yield per plot", Some("tbl:yield"))
        );
        assert!(Attrs::split_trailing("Set {a, b}").is_none());
    }
}
