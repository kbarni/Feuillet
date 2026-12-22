//! Citations in exports (design §2.5): `[@smith2020, p. 4]` becomes a citation in the document's style,
//! and the bibliography is written where `::: {#refs}` stands, or at the end.
//!
//! The syntax is Pandoc's, so files stay compatible with it: `bibliography:` in the front matter names
//! BibTeX/BibLaTeX (`.bib`) or hayagriva (`.yml`) files in the document's folder, `csl:` a style that
//! comes with Feuillet (`apa`, `chicago-author-date`, `ieee`, `nature`…) or a `.csl` file, `lang:` the
//! language of the style's terms, and `reference-section-title:` a heading over the bibliography.
//! In the text: `[see @a, p. 4; @b]` (prefix, locator, several items), `[-@a]` (year only) and `@a`
//! (in prose). Code, links and other raw source are never read as citations.
//!
//! The work is hayagriva's (the citation engine typst uses); this module finds the citations, hands
//! them over in document order and turns what comes back into formatted runs.

use std::collections::HashMap;

use craft_flow::Fmt;
use feuillet_core::props::{self, Value};
use feuillet_core::{Document, Mark};
use hayagriva::archive::ArchivedStyle;
use hayagriva::citationberg::{
    CitationFormat, FontStyle, FontWeight, IndependentStyle, LocaleCode, Style, StyleCategory,
    StyleClass, TextDecoration, VerticalAlign, taxonomy::Locator,
};
use hayagriva::{
    BibliographyDriver, BibliographyRequest, CitationItem, CitationRequest, CitePurpose, ElemChild,
    ElemChildren, Formatting, Library, LocatorPayload, SpecificLocator,
};

use crate::Problem;

/// The style used when the document names none.
const DEFAULT_STYLE: ArchivedStyle = ArchivedStyle::AmericanPsychologicalAssociation;

/// Formatted text: pieces and their formatting.
pub type Runs = Vec<(String, Fmt)>;

/// A citation as it goes in the exported file, replacing chars `start..end` of its block: text, then a
/// footnote when the style puts citations in notes.
pub struct Cite {
    pub start: usize,
    pub end: usize,
    /// In the text: the citation (in-text styles), the author's name (a citation in prose, in a note
    /// style), or nothing.
    pub runs: Runs,
    pub note: Option<Runs>,
}

/// The citations of a document, rendered.
#[derive(Default)]
pub struct Cited {
    /// By block index.
    pub cites: HashMap<usize, Vec<Cite>>,
    /// The bibliography's entries, in order.
    pub bibliography: Vec<Runs>,
    /// The block (`::: {#refs}`) the bibliography replaces; at the end otherwise.
    pub refs_at: Option<usize>,
    /// The heading over a bibliography placed at the end.
    pub title: Option<String>,
}

/// One cited work in a group.
#[derive(Debug, Default, PartialEq)]
struct Item {
    key: String,
    prefix: String,
    locator: Option<(Locator, String)>,
    suffix: String,
    year_only: bool,
}

/// A citation found in a block: chars `start..end`, its items, and whether it was in brackets.
#[derive(Debug, PartialEq)]
struct Found {
    start: usize,
    end: usize,
    items: Vec<Item>,
    bracketed: bool,
}

/// Renders the document's citations. A document without `bibliography:` has none; problems (a file
/// that can't be read, an unknown style or key) are added to `problems`.
pub fn cite(
    doc: &Document,
    load: &dyn Fn(&str) -> Option<Vec<u8>>,
    problems: &mut Vec<Problem>,
) -> Cited {
    let p = props::properties(doc.front_matter.as_deref());
    let get = |key: &str| p.iter().find(|p| p.key == key).map(|p| &p.value);
    let text = |key: &str| match get(key) {
        Some(Value::Text(t)) if !t.trim().is_empty() => Some(t.trim().to_owned()),
        _ => None,
    };
    let files: Vec<String> = match get("bibliography") {
        Some(Value::Text(t)) if !t.trim().is_empty() => vec![t.trim().to_owned()],
        Some(Value::List(l)) => l.clone(),
        _ => Vec::new(),
    };

    let found: Vec<(usize, Vec<Found>)> = doc
        .blocks()
        .iter()
        .enumerate()
        .map(|(i, b)| (i, find(&b.text, &b.spans)))
        .filter(|(_, f)| !f.is_empty())
        .collect();
    if files.is_empty() {
        let groups = found
            .iter()
            .flat_map(|(_, f)| f)
            .filter(|f| f.bracketed)
            .count();
        if groups > 0 {
            problems.push(Problem::NoBibliography(groups));
        }
        return Cited::default();
    }

    let mut library = Library::new();
    for file in &files {
        match read_library(file, load) {
            Ok(lib) => lib.iter().for_each(|e| library.push(e)),
            Err(error) => problems.push(Problem::Bibliography {
                file: file.clone(),
                error,
            }),
        }
    }
    let style = match style(text("csl").as_deref(), load) {
        Ok(s) => s,
        Err(name) => {
            problems.push(Problem::UnknownStyle(name));
            default_style()
        }
    };
    let Some(style) = style else {
        return Cited::default();
    };
    let locales = hayagriva::archive::locales();
    let locale = text("lang").map(LocaleCode);
    let note = style.settings.class == StyleClass::Note;
    // Year-only (`[-@a]`) means something in author-date styles only; prose citations, not in notes.
    let author_date = style.info.category.iter().any(|c| {
        matches!(
            c,
            StyleCategory::CitationFormat {
                format: CitationFormat::AuthorDate | CitationFormat::Author
            }
        )
    });

    // Bracketed groups with a key not in the bibliography stay as written; so do `@word`s in prose,
    // which may be anything (a handle, a mention).
    let mut unknown: Vec<String> = Vec::new();
    let mut kept: Vec<(usize, &Found)> = Vec::new();
    for (block, list) in &found {
        for f in list {
            let missing: Vec<&str> = f
                .items
                .iter()
                .map(|i| i.key.as_str())
                .filter(|k| library.get(k).is_none())
                .collect();
            if missing.is_empty() {
                kept.push((*block, f));
            } else if f.bracketed {
                unknown.extend(missing.into_iter().map(str::to_owned));
            }
        }
    }
    unknown.sort();
    unknown.dedup();
    if !unknown.is_empty() {
        problems.push(Problem::UnknownCitations(unknown));
    }

    // In a note style, a citation in prose keeps the author's name in the text: it gets a request of its
    // own, just before the note's.
    let named = |f: &Found| note && !f.bracketed;
    let mut driver = BibliographyDriver::new();
    let mut note_number = 0;
    for (_, f) in &kept {
        let request = |purpose: Option<CitePurpose>, number: Option<usize>| {
            let items = f
                .items
                .iter()
                .filter_map(|it| {
                    let entry = library.get(&it.key)?;
                    let locator = it
                        .locator
                        .as_ref()
                        .map(|(l, v)| SpecificLocator(*l, LocatorPayload::Str(v)));
                    let c = CitationItem::with_locator(entry, locator);
                    let purpose = purpose.or(if it.year_only && author_date && !note {
                        Some(CitePurpose::Year)
                    } else if !f.bracketed && !note {
                        Some(CitePurpose::Prose)
                    } else {
                        None
                    });
                    Some(match purpose {
                        Some(p) => c.kind(p),
                        None => c,
                    })
                })
                .collect();
            CitationRequest::new(items, &style, locale.clone(), &locales, number)
        };
        if named(f) {
            driver.citation(request(Some(CitePurpose::Author), None));
        }
        note_number += 1;
        driver.citation(request(None, Some(note_number)));
    }
    let rendered = driver.finish(BibliographyRequest::new(&style, locale, &locales));

    let mut cited = Cited {
        title: text("reference-section-title"),
        refs_at: doc.blocks().iter().position(|b| is_refs(&b.text)),
        ..Cited::default()
    };
    let mut out = rendered.citations.iter();
    for (block, f) in &kept {
        let runs_of = |r: Option<&hayagriva::RenderedCitation>| {
            let mut runs = Runs::new();
            if let Some(r) = r {
                push_children(&r.citation, &mut runs);
            }
            runs
        };
        let author = named(f).then(|| runs_of(out.next()));
        let mut runs = runs_of(out.next());
        affix(&mut runs, f, note, author_date);
        let cite = if note {
            capitalize(&mut runs);
            Cite {
                start: f.start,
                end: f.end,
                runs: author.unwrap_or_default(),
                note: Some(runs),
            }
        } else {
            Cite {
                start: f.start,
                end: f.end,
                runs,
                note: None,
            }
        };
        cited.cites.entry(*block).or_default().push(cite);
    }
    if let Some(bib) = rendered.bibliography {
        for item in bib.items {
            let mut runs = Runs::new();
            if let Some(first) = &item.first_field {
                push_child(first, Fmt::default(), &mut runs);
                runs.push((" ".to_owned(), Fmt::default()));
            }
            push_children(&item.content, &mut runs);
            cited.bibliography.push(runs);
        }
    }
    cited
}

/// A paragraph that is a Pandoc `::: {#refs}` block (empty, as written to place the bibliography).
fn is_refs(text: &str) -> bool {
    let t = text.trim();
    let Some(rest) = t.strip_prefix(":::") else {
        return false;
    };
    let rest = rest.trim_end_matches(':').trim();
    matches!(rest, "{#refs}" | "{ #refs }" | "#refs")
}

fn read_library(file: &str, load: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Library, String> {
    let bytes = load(file).ok_or_else(|| "not found in the document's folder".to_owned())?;
    let text = String::from_utf8_lossy(&bytes);
    let lower = file.to_ascii_lowercase();
    if lower.ends_with(".yml") || lower.ends_with(".yaml") {
        hayagriva::io::from_yaml_str(&text).map_err(|e| e.to_string())
    } else {
        hayagriva::io::from_biblatex_str(&text).map_err(|errors| {
            errors
                .first()
                .map_or_else(|| "unreadable".to_owned(), |e| format!("{e:?}"))
        })
    }
}

fn default_style() -> Option<IndependentStyle> {
    match DEFAULT_STYLE.get() {
        Style::Independent(s) => Some(s),
        Style::Dependent(_) => None,
    }
}

/// The style `name` gives: a style that comes with Feuillet, or a `.csl` file in the document's folder.
/// `Err` carries the name when it is neither.
fn style(
    name: Option<&str>,
    load: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Option<IndependentStyle>, String> {
    let Some(name) = name else {
        return Ok(default_style());
    };
    let style = if name.to_ascii_lowercase().ends_with(".csl") {
        load(name)
            .and_then(|b| Style::from_xml(&String::from_utf8_lossy(&b)).ok())
            .ok_or_else(|| name.to_owned())?
    } else {
        ArchivedStyle::by_name(name)
            .ok_or_else(|| name.to_owned())?
            .get()
    };
    match style {
        Style::Independent(s) => Ok(Some(s)),
        // A dependent style borrows another's rules; only the bundled ones can be its parent.
        Style::Dependent(d) => match ArchivedStyle::by_id(&d.parent_link.href).map(|s| s.get()) {
            Some(Style::Independent(s)) => Ok(Some(s)),
            _ => Err(name.to_owned()),
        },
    }
}

// ---- finding citations -----------------------------------------------------------------------------

/// The citations in a block's text, outside code and raw source.
fn find(text: &str, spans: &[feuillet_core::Span]) -> Vec<Found> {
    if !text.contains('@') {
        return Vec::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let shielded = |a: usize, b: usize| {
        spans.iter().any(|s| {
            matches!(s.mark, Mark::Code | Mark::Raw | Mark::Link(_)) && s.start < b && a < s.end
        })
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let close = (c == '[')
            .then(|| (i + 1..chars.len()).find(|&j| chars[j] == ']' || chars[j] == '['))
            .flatten()
            .filter(|&j| chars[j] == ']');
        // The text of a link or a reference (`[…](…)`, `[…][…]`) is not a citation.
        if let Some(close) = close
            && matches!(chars.get(close + 1), Some('(' | '['))
        {
            i = close + 1;
            continue;
        }
        if let Some(close) = close
            && !shielded(i, close + 1)
        {
            let inner: String = chars[i + 1..close].iter().collect();
            if let Some(items) = group(&inner) {
                out.push(Found {
                    start: i,
                    end: close + 1,
                    items,
                    bracketed: true,
                });
                i = close + 1;
                continue;
            }
        }
        if c == '@'
            && i.checked_sub(1).is_none_or(|p| !chars[p].is_alphanumeric())
            && let Some((key, len)) = key(&chars[i + 1..])
            && !is_crossref(&key)
            && !shielded(i, i + 1 + len)
        {
            out.push(Found {
                start: i,
                end: i + 1 + len,
                items: vec![Item {
                    key,
                    ..Item::default()
                }],
                bracketed: false,
            });
            i += 1 + len;
            continue;
        }
        i += 1;
    }
    out
}

/// The items of a bracketed citation group (`see @a, p. 4; -@b`), when every part cites a key.
fn group(inner: &str) -> Option<Vec<Item>> {
    inner
        .split(';')
        .map(|part| item(part).filter(|it| !is_crossref(&it.key)))
        .collect()
}

/// A pandoc-crossref label (`@fig:x`, `@tbl:x`, `@eq:x`, `@sec:x`, `@lst:x`): not a citation.
fn is_crossref(key: &str) -> bool {
    ["fig:", "tbl:", "eq:", "sec:", "lst:"]
        .iter()
        .any(|p| key.starts_with(p))
}

fn item(part: &str) -> Option<Item> {
    let chars: Vec<char> = part.chars().collect();
    let at = (0..chars.len()).find(|&i| {
        chars[i] == '@'
            && i.checked_sub(1)
                .is_none_or(|p| matches!(chars[p], ' ' | '-' | '\t'))
    })?;
    let (key, len) = key(&chars[at + 1..])?;
    let year_only = at > 0 && chars[at - 1] == '-';
    let prefix_end = if year_only { at - 1 } else { at };
    let prefix: String = chars[..prefix_end].iter().collect();
    let rest: String = chars[at + 1 + len..].iter().collect();
    let mut it = Item {
        key,
        prefix: prefix.trim().to_owned(),
        year_only,
        ..Item::default()
    };
    if let Some(after) = rest.trim_start().strip_prefix(',') {
        match locator(after.trim()) {
            Some(l) => it.locator = Some(l),
            None => it.suffix = format!(", {}", after.trim()),
        }
    } else if !rest.trim().is_empty() {
        it.suffix = format!(" {}", rest.trim());
    }
    Some(it)
}

/// A citation key after `@`: `@{any key}`, or letters, digits and `_` with inner punctuation. Returns
/// the key and how many chars it takes.
fn key(chars: &[char]) -> Option<(String, usize)> {
    if chars.first() == Some(&'{') {
        let close = chars.iter().position(|&c| c == '}')?;
        let key: String = chars[1..close].iter().collect();
        return (!key.trim().is_empty()).then(|| (key.trim().to_owned(), close + 1));
    }
    let word = |c: char| c.is_alphanumeric() || c == '_';
    if !chars.first().is_some_and(|&c| word(c)) {
        return None;
    }
    let mut len = chars
        .iter()
        .position(|&c| !(word(c) || ":.#$%&-+?<>~/".contains(c)))
        .unwrap_or(chars.len());
    // Punctuation ends a key only when a word char follows it.
    while len > 0 && !word(chars[len - 1]) {
        len -= 1;
    }
    Some((chars[..len].iter().collect(), len))
}

/// A Pandoc locator: a term (`p.`, `chap.`, `sec.`…) and its value, or a bare number (a page).
fn locator(s: &str) -> Option<(Locator, String)> {
    let (term, value) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
    let kind = match term.trim_end_matches('.').to_lowercase().as_str() {
        "p" | "pp" | "page" | "pages" => Some(Locator::Page),
        "chap" | "chaps" | "chapter" | "chapters" => Some(Locator::Chapter),
        "sec" | "secs" | "section" | "sections" | "§" | "§§" => Some(Locator::Section),
        "fig" | "figs" | "figure" | "figures" => Some(Locator::Figure),
        "vol" | "vols" | "volume" | "volumes" => Some(Locator::Volume),
        "para" | "paras" | "paragraph" | "paragraphs" | "¶" | "¶¶" => Some(Locator::Paragraph),
        "l" | "ll" | "line" | "lines" => Some(Locator::Line),
        "n" | "nn" | "note" | "notes" => Some(Locator::Note),
        "col" | "cols" | "column" | "columns" => Some(Locator::Column),
        "no" | "nos" | "number" | "numbers" => Some(Locator::Issue),
        "eq" | "eqs" | "equation" | "equations" => Some(Locator::Equation),
        "tab" | "tabs" | "table" | "tables" => Some(Locator::Table),
        "app" | "apps" | "appendix" | "appendices" => Some(Locator::Appendix),
        "pt" | "pts" | "part" | "parts" => Some(Locator::Part),
        "bk" | "bks" | "book" | "books" => Some(Locator::Book),
        "v" | "vv" | "verse" | "verses" => Some(Locator::Verse),
        _ => None,
    };
    match kind {
        Some(k) if !value.trim().is_empty() => Some((k, value.trim().to_owned())),
        Some(_) => None,
        None if s.starts_with(|c: char| c.is_ascii_digit()) => Some((Locator::Page, s.to_owned())),
        None => None,
    }
}

// ---- rendering -------------------------------------------------------------------------------------

/// Adds what hayagriva doesn't place: the first item's prefix and the last item's suffix go inside the
/// citation's brackets, and a year-only citation in brackets (author-date styles) keeps parentheses.
fn affix(runs: &mut Runs, f: &Found, note: bool, author_date: bool) {
    let year_only = author_date && f.bracketed && f.items.iter().all(|i| i.year_only);
    let opens = |runs: &Runs| runs.first().is_some_and(|(t, _)| t.starts_with(['(', '[']));
    if year_only && !note && !opens(runs) {
        runs.insert(0, ("(".to_owned(), Fmt::default()));
        runs.push((")".to_owned(), Fmt::default()));
    }
    let prefix = f.items.first().map_or("", |i| i.prefix.as_str());
    if !prefix.is_empty() {
        let at = usize::from(opens(runs) && !note);
        if at == 1
            && let Some((t, fmt)) = runs.first().cloned()
        {
            let (open, rest) = t.split_at(1);
            runs[0] = (rest.to_owned(), fmt.clone());
            runs.insert(0, (format!("{open}{prefix} "), fmt));
        } else {
            runs.insert(0, (format!("{prefix} "), Fmt::default()));
        }
    }
    let suffix = f.items.last().map_or("", |i| i.suffix.as_str());
    if !suffix.is_empty() {
        let closes = runs.last().is_some_and(|(t, _)| t.ends_with([')', ']']));
        if closes && !note {
            if let Some((t, fmt)) = runs.pop() {
                let (rest, close) = t.split_at(t.len() - 1);
                runs.push((rest.to_owned(), fmt.clone()));
                runs.push((format!("{suffix}{close}"), fmt));
            }
        } else {
            runs.push((suffix.to_owned(), Fmt::default()));
        }
    }
}

/// A note starts with a capital letter.
fn capitalize(runs: &mut Runs) {
    if let Some((t, _)) = runs.iter_mut().find(|(t, _)| !t.trim().is_empty()) {
        let start = t.len() - t.trim_start().len();
        if let Some(c) = t[start..].chars().next() {
            let upper: String = c.to_uppercase().collect();
            t.replace_range(start..start + c.len_utf8(), &upper);
        }
    }
}

fn push_children(children: &ElemChildren, out: &mut Runs) {
    for c in &children.0 {
        push_child(c, Fmt::default(), out);
    }
}

fn push_child(c: &ElemChild, base: Fmt, out: &mut Runs) {
    match c {
        ElemChild::Text(t) => out.push((t.text.clone(), fmt(base, &t.formatting))),
        ElemChild::Elem(e) => {
            for c in &e.children.0 {
                push_child(c, base.clone(), out);
            }
        }
        ElemChild::Markup(m) => out.push((m.clone(), base)),
        ElemChild::Link { text, url } => {
            let mut f = fmt(base, &text.formatting);
            f.link = Some(url.as_str().into());
            out.push((text.text.clone(), f));
        }
        ElemChild::Transparent { .. } => {}
    }
}

fn fmt(mut f: Fmt, from: &Formatting) -> Fmt {
    f.italic |= from.font_style == FontStyle::Italic;
    f.bold |= from.font_weight == FontWeight::Bold;
    f.underline |= from.text_decoration == TextDecoration::Underline;
    f.sup |= from.vertical_align == VerticalAlign::Sup;
    f.sub |= from.vertical_align == VerticalAlign::Sub;
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(found: &[Found]) -> Vec<Vec<&str>> {
        found
            .iter()
            .map(|f| f.items.iter().map(|i| i.key.as_str()).collect())
            .collect()
    }

    #[test]
    fn finds_groups_prose_citations_and_their_parts() {
        let f = find(
            "As [see @smith2020, p. 4; -@doe:2019] and @smith2020. Mail a@b.org, [link](x) [@{odd key}].",
            &[],
        );
        assert_eq!(
            keys(&f),
            [
                vec!["smith2020", "doe:2019"],
                vec!["smith2020"],
                vec!["odd key"]
            ]
        );
        let first = &f[0].items[0];
        assert_eq!(first.prefix, "see");
        assert_eq!(first.locator, Some((Locator::Page, "4".to_owned())));
        assert!(f[0].items[1].year_only);
        assert!(f[0].bracketed && !f[1].bracketed);
    }

    #[test]
    fn links_code_cross_references_and_text_in_brackets_are_not_citations() {
        assert!(find("[@a](https://x.org) [not @ a cite]", &[]).is_empty());
        assert!(find("See [@fig:gs] and @tbl:yield.", &[]).is_empty());
        let spans = [feuillet_core::Span::new(0, 7, Mark::Code)];
        assert!(find("[@a] x", &spans).is_empty());
    }

    #[test]
    fn a_bare_number_is_a_page_and_other_text_is_a_suffix() {
        let it = item("@a, 33-35").unwrap_or_default();
        assert_eq!(it.locator, Some((Locator::Page, "33-35".to_owned())));
        let it = item("@a, and elsewhere").unwrap_or_default();
        assert_eq!(it.locator, None);
        assert_eq!(it.suffix, ", and elsewhere");
    }

    #[test]
    fn the_refs_block_is_recognised_as_written() {
        assert!(is_refs("::: {#refs} :::"));
        assert!(is_refs("::: {#refs}"));
        assert!(!is_refs("::: note"));
    }
}
