//! Numbers of labelled figures, tables and equations and of footnotes, in document order: what a
//! reference (`@fig:x`, `[^1]`) shows. As in pandoc-crossref, only what has a label is numbered.

use std::collections::HashMap;

use crate::attrs::Attrs;
use crate::comments;
use crate::inline::{self, Token};
use crate::labels::Words;
use crate::model::{Block, BlockKind, Document};

/// What a cross-reference points to.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Figure(usize),
    Table(usize),
    Equation(usize),
    /// The heading's text.
    Section(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Numbers {
    labels: HashMap<String, Target>,
    footnotes: HashMap<String, usize>,
    words: Words,
}

impl Numbers {
    pub fn of(doc: &Document) -> Numbers {
        let mut n = Numbers {
            words: Words::of(doc),
            ..Numbers::default()
        };
        let (mut figures, mut tables, mut equations) = (0, 0, 0);
        for b in doc.blocks() {
            if let Some(label) = label_of(b) {
                // The first block with a label owns it.
                let next = |count: &mut usize| {
                    *count += 1;
                    *count
                };
                let target = match &b.kind {
                    _ if n.labels.contains_key(&label) => None,
                    BlockKind::Image { .. } if label.starts_with("fig:") => {
                        Some(Target::Figure(next(&mut figures)))
                    }
                    BlockKind::Table(_) if label.starts_with("tbl:") => {
                        Some(Target::Table(next(&mut tables)))
                    }
                    BlockKind::Math { .. } if label.starts_with("eq:") => {
                        Some(Target::Equation(next(&mut equations)))
                    }
                    BlockKind::Heading(_) if label.starts_with("sec:") => {
                        let text = comments::without(b);
                        let text = Attrs::split_trailing(&text).map_or("", |(t, _)| t);
                        Some(Target::Section(text.to_owned()))
                    }
                    _ => None,
                };
                if let Some(t) = target {
                    n.labels.insert(label, t);
                }
            }
            for f in inline::tokens(b) {
                if let Token::Footnote { label } = f.token {
                    let next = n.footnotes.len() + 1;
                    n.footnotes.entry(label).or_insert(next);
                }
            }
        }
        n
    }

    /// What figures, tables and equations are called in the document's language.
    pub fn words(&self) -> &Words {
        &self.words
    }

    /// What `@label` refers to; `None` when nothing in the document has the label.
    pub fn target(&self, label: &str) -> Option<&Target> {
        self.labels.get(label)
    }

    /// The number of a footnote, from where it is first referred to.
    pub fn footnote(&self, label: &str) -> Option<usize> {
        self.footnotes.get(label).copied()
    }

    /// Every label that can be referred to, with what it names, sorted by label.
    pub fn labels(&self) -> Vec<(&str, &Target)> {
        let mut out: Vec<_> = self.labels.iter().map(|(l, t)| (l.as_str(), t)).collect();
        out.sort_by_key(|(l, _)| *l);
        out
    }
}

/// The label a block carries (`{#fig:x}`), if any.
pub fn label_of(b: &Block) -> Option<String> {
    match &b.kind {
        BlockKind::Image { attrs, .. } | BlockKind::Math { attrs } => attrs.id.clone(),
        BlockKind::Table(t) => t.attrs.id.clone(),
        BlockKind::Heading(_) => Attrs::split_trailing(&b.text).and_then(|(_, a)| a.id),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::NewBlock;
    use crate::spans::{Mark, Span};

    #[test]
    fn labels_are_numbered_by_kind_and_notes_by_first_use() {
        let id = |l: &str| Attrs {
            id: Some(l.to_owned()),
            ..Attrs::default()
        };
        let image = |l: &str| {
            let url = "x.png".to_owned();
            NewBlock::new(BlockKind::Image { url, attrs: id(l) }, "")
        };
        let doc = Document::from_blocks([
            NewBlock::new(BlockKind::Heading(1), "Intro {#sec:intro}"),
            NewBlock::new(BlockKind::Paragraph, "a[^b][^a][^b]").spans(vec![Span::new(
                1,
                13,
                Mark::Raw,
            )]),
            image("fig:one"),
            NewBlock::new(BlockKind::Math { attrs: id("eq:m") }, "x"),
            image("fig:two"),
        ]);
        let n = Numbers::of(&doc);
        assert_eq!(n.target("fig:two"), Some(&Target::Figure(2)));
        assert_eq!(n.target("eq:m"), Some(&Target::Equation(1)));
        assert_eq!(
            n.target("sec:intro"),
            Some(&Target::Section("Intro".into()))
        );
        assert_eq!(n.target("fig:none"), None);
        assert_eq!((n.footnote("b"), n.footnote("a")), (Some(1), Some(2)));
    }
}
