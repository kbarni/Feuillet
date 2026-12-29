//! The `/` menu: its entries and how a typed query picks them. Entry names are English keys; the front end
//! translates them and matches the query against both.

use crate::attrs::Attrs;
use crate::containers::callout;
use crate::editor::BlockAction;
use crate::model::{BlockKind, NewBlock};
use crate::table_edit::new_table;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlashEntry {
    /// English name, also the translation key.
    pub name: &'static str,
    /// Other words that find the entry (English and French).
    pub keywords: &'static [&'static str],
    pub action: BlockAction,
}

const BULLET: BlockKind = BlockKind::ListItem {
    ordered: false,
    checked: None,
};

pub fn entries() -> Vec<SlashEntry> {
    let e = |name, keywords, action| SlashEntry {
        name,
        keywords,
        action,
    };
    let kind = BlockAction::Kind;
    vec![
        e(
            "Text",
            &["paragraph", "texte", "paragraphe", "p"],
            kind(BlockKind::Paragraph),
        ),
        e(
            "Heading 1",
            &["h1", "title", "titre"],
            kind(BlockKind::Heading(1)),
        ),
        e("Heading 2", &["h2", "titre"], kind(BlockKind::Heading(2))),
        e("Heading 3", &["h3", "titre"], kind(BlockKind::Heading(3))),
        e(
            "Bulleted list",
            &["ul", "bullet", "liste", "puces"],
            kind(BULLET),
        ),
        e(
            "Numbered list",
            &["ol", "ordered", "liste", "numérotée"],
            kind(BlockKind::ListItem {
                ordered: true,
                checked: None,
            }),
        ),
        e(
            "Checklist",
            &["todo", "task", "tâche", "cases"],
            kind(BlockKind::ListItem {
                ordered: false,
                checked: Some(false),
            }),
        ),
        e("Quote", &["blockquote", "citation"], kind(BlockKind::Quote)),
        e(
            "Divider",
            &["hr", "rule", "separator", "séparateur", "ligne"],
            BlockAction::Divider,
        ),
        e(
            "Formula",
            &["math", "equation", "latex", "formule", "équation"],
            BlockAction::Insert(crate::math::formula()),
        ),
        e(
            "Image",
            &["picture", "photo", "figure", "img"],
            // No file yet: the front end asks for one.
            BlockAction::Insert(NewBlock::new(
                BlockKind::Image {
                    url: String::new(),
                    attrs: Attrs::default(),
                },
                "",
            )),
        ),
        e(
            "Callout",
            &["encadré", "note", "attention", "admonition", "warning"],
            BlockAction::Wrap(callout("note", false)),
        ),
        e(
            "Toggle",
            &["repliable", "collapsible", "fold", "details", "encadré"],
            BlockAction::Wrap(callout("note", true)),
        ),
        e(
            "Code block",
            &["bloc de code", "source", "```", "programme"],
            BlockAction::Insert(NewBlock::new(
                BlockKind::Code {
                    info: String::new(),
                },
                "",
            )),
        ),
        e(
            "Table",
            &["tableau", "grid", "grille"],
            BlockAction::Insert(new_table(3, 3)),
        ),
        e(
            "Footnote",
            &["note de bas de page", "fn", "renvoi"],
            BlockAction::Footnote,
        ),
        e(
            "Note to self",
            &["comment", "commentaire", "<!--", "todo", "annotation"],
            BlockAction::Comment,
        ),
    ]
}

/// The score of letters that are only in order.
const LOOSE: u32 = 3;

/// How well `query` matches an entry shown as `label`: `None` for no match, lower is better. A prefix of
/// the label beats a prefix of a word in it, which beats a keyword prefix, which beats letters in order.
pub fn score(query: &str, label: &str, keywords: &[&str]) -> Option<u32> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Some(0);
    }
    let l = label.to_lowercase();
    if l.starts_with(&q) {
        return Some(0);
    }
    if l.split_whitespace().any(|w| w.starts_with(&q)) {
        return Some(1);
    }
    if keywords.iter().any(|k| k.to_lowercase().starts_with(&q)) {
        return Some(2);
    }
    let mut rest = l.chars().filter(|c| !c.is_whitespace());
    q.chars()
        .filter(|c| !c.is_whitespace())
        .all(|c| rest.any(|r| r == c))
        .then_some(LOOSE)
}

/// The entries matching `query`, best first; ties keep menu order. `label` gives each entry's shown name.
pub fn filter<'a>(
    entries: &'a [SlashEntry],
    query: &str,
    label: impl Fn(&'static str) -> String,
) -> Vec<&'a SlashEntry> {
    let mut found: Vec<(u32, usize)> = entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            // By its English name too: the user may know it from elsewhere.
            let shown = score(query, &label(e.name), e.keywords);
            let english = score(query, e.name, &[]).filter(|s| *s < LOOSE);
            Some((shown.into_iter().chain(english).min()?, i))
        })
        .collect();
    found.sort_unstable();
    found.into_iter().map(|(_, i)| &entries[i]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(q: &str) -> Vec<&'static str> {
        let all = entries();
        filter(&all, q, str::to_owned)
            .iter()
            .map(|e| e.name)
            .collect()
    }

    #[test]
    fn queries_rank_label_prefixes_first() {
        assert_eq!(names("h2")[0], "Heading 2");
        assert_eq!(names("quo")[0], "Quote");
        assert_eq!(names("list")[..2], ["Bulleted list", "Numbered list"]);
        // A French keyword finds the entry; nonsense finds nothing.
        assert_eq!(names("tâche"), ["Checklist"]);
        assert!(names("zzz").is_empty());
        assert_eq!(names("").len(), entries().len());
    }
}
