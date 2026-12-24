//! User-facing text goes through [`tr`] with English as the key (CLAUDE.md, rule 20). Each other language has
//! a catalogue in `i18n/`, in the gettext format that translation tools read, built into the app. A text
//! without a translation is shown in English.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

/// A language the interface is in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    French,
    German,
    Spanish,
    Italian,
    Dutch,
    Portuguese,
}

/// The language in use, as its place in [`Language::ALL`]. One for the whole app: text is made on every
/// thread, from the page to the assistant's.
static CURRENT: AtomicU8 = AtomicU8::new(0);

type Catalogue = HashMap<String, String>;

impl Language {
    pub const ALL: [Language; 7] = [
        Language::English,
        Language::French,
        Language::German,
        Language::Spanish,
        Language::Italian,
        Language::Dutch,
        Language::Portuguese,
    ];

    /// Its name in itself, so that whoever reads it can find it.
    pub fn name(self) -> &'static str {
        match self {
            Language::English => "English",
            Language::French => "Français",
            Language::German => "Deutsch",
            Language::Spanish => "Español",
            Language::Italian => "Italiano",
            Language::Dutch => "Nederlands",
            Language::Portuguese => "Português (Brasil)",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Language::English => "en",
            Language::French => "fr",
            Language::German => "de",
            Language::Spanish => "es",
            Language::Italian => "it",
            Language::Dutch => "nl",
            Language::Portuguese => "pt",
        }
    }

    /// The language of a tag such as `fr`, `fr-CA` or `fr_FR`, if the interface is in it.
    pub fn from_tag(tag: &str) -> Option<Self> {
        let code = tag.trim().split(['-', '_']).next()?;
        Self::ALL
            .into_iter()
            .find(|l| l.code().eq_ignore_ascii_case(code))
    }

    /// What `english` is in this language, if it has been translated.
    pub fn translation(self, english: &str) -> Option<&'static str> {
        self.catalogue()?.get(english).map(String::as_str)
    }

    /// The English texts this language has a translation for.
    pub fn translated(self) -> impl Iterator<Item = &'static str> {
        self.catalogue()
            .into_iter()
            .flat_map(|c| c.keys().map(String::as_str))
    }

    fn catalogue(self) -> Option<&'static Catalogue> {
        static READ: [OnceLock<Catalogue>; Language::ALL.len()] =
            [const { OnceLock::new() }; Language::ALL.len()];
        let source = match self {
            Language::English => return None,
            Language::French => include_str!("i18n/fr.po"),
            Language::German => include_str!("i18n/de.po"),
            Language::Spanish => include_str!("i18n/es.po"),
            Language::Italian => include_str!("i18n/it.po"),
            Language::Dutch => include_str!("i18n/nl.po"),
            Language::Portuguese => include_str!("i18n/pt.po"),
        };
        Some(READ[self as usize].get_or_init(|| read(source)))
    }
}

/// Puts the interface in the language chosen, else in the system's (a tag), else in English.
pub fn use_language(chosen: Option<Language>, system: Option<&str>) {
    let language = chosen.or_else(|| system.and_then(Language::from_tag));
    CURRENT.store(language.unwrap_or_default() as u8, Ordering::Relaxed);
}

/// The language in use.
pub fn language() -> Language {
    let at = usize::from(CURRENT.load(Ordering::Relaxed));
    Language::ALL.get(at).copied().unwrap_or_default()
}

/// The text in the language in use.
pub fn tr(english: &'static str) -> &'static str {
    language().translation(english).unwrap_or(english)
}

/// Marks a text kept in a table or a constant, and given to [`tr`] when it is shown.
pub const fn mark(english: &'static str) -> &'static str {
    english
}

/// Reads a catalogue: `msgid` and `msgstr`, each followed by quoted text on one or more lines.
fn read(source: &str) -> Catalogue {
    let mut out = Catalogue::new();
    let (mut id, mut text) = (String::new(), String::new());
    let mut in_text = false;
    for line in source.lines() {
        let quoted = if let Some(rest) = line.strip_prefix("msgid ") {
            keep(&mut out, &mut id, &mut text);
            in_text = false;
            rest
        } else if let Some(rest) = line.strip_prefix("msgstr ") {
            in_text = true;
            rest
        } else {
            line
        };
        let quoted = quoted.trim();
        let inside = quoted.strip_prefix('"').and_then(|q| q.strip_suffix('"'));
        if let Some(inside) = inside {
            unescape(inside, if in_text { &mut text } else { &mut id });
        }
    }
    keep(&mut out, &mut id, &mut text);
    out
}

/// Adds an entry and empties `id` and `text`. The header has no `id`, and what isn't translated no `text`.
fn keep(out: &mut Catalogue, id: &mut String, text: &mut String) {
    let (id, text) = (std::mem::take(id), std::mem::take(text));
    if !id.is_empty() && !text.is_empty() {
        out.insert(id, text);
    }
}

fn unescape(quoted: &str, out: &mut String) {
    let mut chars = quoted.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(other) => out.push(other),
                None => {}
            },
            c => out.push(c),
        }
    }
}
