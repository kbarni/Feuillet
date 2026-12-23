//! User-facing text goes through [`tr`] with English as the key (CLAUDE.md, rule 20). There are no
//! translations yet, so it returns the English text.

pub fn tr(english: &'static str) -> &'static str {
    english
}
