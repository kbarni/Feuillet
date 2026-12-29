//! What a numbered figure, table or equation is called: "Fig. 2", "Tableau 1", "Éq. 3". The words follow
//! the document's language (`lang:` in its front matter), not the language of the user interface, so the
//! editor and every export show the same text.

use crate::inline::Token;
use crate::model::{Block, Document};
use crate::numbering::{Numbers, Target, label_of};
use crate::props::{self, Value};

/// Between a caption's number and its text.
const DASH: &str = " — ";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Words {
    pub figure: &'static str,
    pub table: &'static str,
    pub equation: &'static str,
}

impl Default for Words {
    fn default() -> Self {
        Self::of_lang("en")
    }
}

impl Words {
    /// The words of a language tag (`fr`, `fr-CA`…); English for a language not known here.
    pub fn of_lang(tag: &str) -> Words {
        let lang = tag.split(['-', '_']).next().unwrap_or("");
        let (figure, table, equation) = match lang.trim().to_ascii_lowercase().as_str() {
            "fr" => ("Fig.", "Tableau", "Éq."),
            "de" => ("Abb.", "Tabelle", "Gl."),
            "es" => ("Fig.", "Tabla", "Ec."),
            "it" => ("Fig.", "Tabella", "Eq."),
            "nl" => ("Fig.", "Tabel", "Vgl."),
            "pt" => ("Fig.", "Tabela", "Eq."),
            _ => ("Fig.", "Table", "Eq."),
        };
        Words {
            figure,
            table,
            equation,
        }
    }

    /// The words of a document's `lang:`.
    pub fn of(doc: &Document) -> Words {
        let props = props::properties(doc.front_matter.as_deref());
        match props.iter().find(|p| p.key == "lang").map(|p| &p.value) {
            Some(Value::Text(t)) => Words::of_lang(t),
            _ => Words::default(),
        }
    }

    /// What a reference to `target` shows: "Fig. 2" (with a no-break space), or a section's title.
    pub fn shown(&self, target: &Target) -> String {
        let (word, n) = match target {
            Target::Figure(n) => (self.figure, n),
            Target::Table(n) => (self.table, n),
            Target::Equation(n) => (self.equation, n),
            Target::Section(title) => return title.clone(),
        };
        format!("{word}\u{a0}{n}")
    }
}

impl Numbers {
    /// What `@label` shows; `None` when nothing in the document has the label.
    pub fn shown(&self, label: &str) -> Option<String> {
        self.target(label).map(|t| self.words().shown(t))
    }

    /// The number before the caption of a labelled figure or table: "Fig. 2", followed by a dash when
    /// there is a caption.
    pub fn caption_prefix(&self, block: &Block, has_caption: bool) -> Option<String> {
        let label = label_of(block)?;
        let target = self.target(&label)?;
        if !matches!(target, Target::Figure(_) | Target::Table(_)) {
            return None;
        }
        let dash = if has_caption { DASH } else { "" };
        Some(format!("{}{dash}", self.words().shown(target)))
    }
}

/// The text an inline element is drawn as.
pub fn shown(token: &Token, numbers: &Numbers) -> String {
    match token {
        Token::Math { tex, .. } => tex.clone(),
        Token::Footnote { label } => numbers
            .footnote(label)
            .map_or_else(|| label.clone(), |n| n.to_string()),
        Token::Wiki(w) => w.shown(),
        Token::Image { alt, url, .. } => format!("[{}]", if alt.is_empty() { url } else { alt }),
        Token::Ref { label } => numbers.shown(label).unwrap_or_else(|| format!("@{label}")),
        Token::Cite { source } => source.clone(),
        Token::Comment { text } if text.is_empty() => "…".to_owned(),
        Token::Comment { text } => text.clone(),
        Token::Attrs(_) | Token::BlockId(_) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_follow_the_documents_language() {
        let mut doc = Document::new();
        assert_eq!(Words::of(&doc), Words::of_lang("en"));
        doc.front_matter = Some("---\nlang: fr-CA\n---\n\n".into());
        let words = Words::of(&doc);
        assert_eq!(words.shown(&Target::Table(1)), "Tableau\u{a0}1");
        assert_eq!(words.shown(&Target::Equation(3)), "Éq.\u{a0}3");
        // The languages of the interface with a word of their own.
        for tag in ["de", "es", "it", "nl", "pt-BR"] {
            assert_ne!(Words::of_lang(tag).table, Words::default().table, "{tag}");
        }
        assert_eq!(Words::of_lang("xx"), Words::default());
    }
}
