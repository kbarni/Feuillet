//! Spelling and grammar, on the app's side: the language of the open document, its dictionary, and the user's own
//! words. The page itself is in `editor/spelling.rs`.

use std::path::PathBuf;

use egui::{Context, Ui};
use feuillet_core::i18n::Language;
use feuillet_core::{Typography, props};
use feuillet_proof::{Checker, Grammar, Proof, Status, installed, system_language};
use feuillet_store::words;

use crate::app::App;
use crate::i18n::{mark, tr};

/// Where dictionaries and the user's words are.
#[derive(Clone, Debug, Default)]
pub struct Places {
    /// Folders with Hunspell dictionaries; the first one that has a language wins.
    pub dictionaries: Vec<PathBuf>,
    /// The file with the user's own words; `None` keeps them until the app closes.
    pub words: Option<PathBuf>,
}

impl Places {
    /// The user's own dictionaries, then the system's.
    pub fn system() -> Self {
        let mut dictionaries: Vec<PathBuf> = words::dictionaries_folder().into_iter().collect();
        dictionaries.extend(feuillet_proof::system_folders());
        Self {
            dictionaries,
            words: words::default_path(),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Spelling {
    /// `None` checks nothing (tests, unless they set it).
    places: Option<Places>,
    proof: Proof,
    /// The user's words, in alphabetical order.
    pub words: Vec<String>,
    /// The names of the dictionaries, listed when the settings open.
    pub installed: Option<Vec<String>>,
    /// The language of the session.
    pub system: Option<String>,
    /// The properties the document's language was read from, and it.
    document: (Option<String>, Option<String>),
}

impl App {
    /// Checks spelling from now on, unless the preferences say not to.
    pub fn set_spelling(&mut self, places: Places) {
        if let Some(path) = &places.words {
            match words::load(path) {
                Ok(list) => self.spelling.words = list,
                Err(e) => self.set_notice(format!(
                    "{} {}: {e}",
                    tr("Can't read your dictionary"),
                    path.display()
                )),
            }
        }
        self.spelling.system = system_language();
        self.spelling.places = Some(places);
        self.spelling.proof = Proof::default();
    }

    /// Keeps the checkers on the document's language, and takes in what they found.
    pub(crate) fn update_spelling(&mut self, ctx: &Context) {
        let tag = self.document_language();
        let has_doc = self.has_doc();
        let tag = has_doc.then_some(tag.as_str());
        let (spelling, grammar) = (!self.values.spelling_off, !self.values.grammar_off);
        let s = &mut self.spelling;
        let Some(places) = &s.places else {
            return;
        };
        let wake = || {
            let ctx = ctx.clone();
            move || ctx.request_repaint()
        };
        if spelling {
            let checker = s.proof.checker.get_or_insert_with(|| {
                let mut c = Checker::new(places.dictionaries.clone(), wake());
                c.set_own_words(&s.words);
                c
            });
            checker.set_language(tag);
            checker.poll();
        } else {
            s.proof.checker = None;
        }
        if grammar {
            let grammar = s.proof.grammar.get_or_insert_with(|| Grammar::new(wake()));
            grammar.set_language(tag);
            grammar.poll();
        } else {
            s.proof.grammar = None;
        }
    }

    /// The open document's language: its own, else the one in the settings, else the system's.
    pub(crate) fn document_language(&mut self) -> String {
        let fm = &self.view.editor.doc().front_matter;
        if self.spelling.document.0 != *fm {
            self.spelling.document = (fm.clone(), props::language(fm.as_deref()));
        }
        let s = &self.spelling;
        [&s.document.1, &self.values.language, &s.system]
            .into_iter()
            .find_map(|l| l.as_deref())
            .unwrap_or("en")
            .to_owned()
    }

    /// Shows the page, with the checkers lent to it.
    /// Gives the editor the typing rules of the document's language that the user chose.
    pub(crate) fn use_typography(&mut self) {
        let typography = Typography::new(&self.document_language(), self.values.typography);
        self.view.editor.set_typography(typography);
    }

    pub(crate) fn show_page(&mut self, ui: &mut Ui, tokens: &crate::theme::Tokens) {
        self.view.swap_proof(&mut self.spelling.proof);
        self.use_typography();
        self.view.show(ui, tokens);
        self.view.swap_proof(&mut self.spelling.proof);
        if let Some(word) = self.view.spelling.added.take() {
            self.change_words(&word, true);
        }
    }

    /// Adds a word to the user's dictionary, or takes it out.
    pub(crate) fn change_words(&mut self, word: &str, add: bool) {
        let file = self.spelling.places.as_ref().and_then(|p| p.words.as_ref());
        let changed = match file {
            Some(path) if add => words::add(path, word),
            Some(path) => words::remove(path, word),
            None => {
                let mut list = self.spelling.words.clone();
                list.retain(|w| w != word);
                if add {
                    list.push(word.to_owned());
                }
                Ok(list)
            }
        };
        match changed {
            Ok(list) => {
                if let Some(c) = &mut self.spelling.proof.checker {
                    c.set_own_words(&list);
                }
                self.spelling.words = list;
            }
            Err(e) => self.set_notice(format!("{}: {e}", tr("Your dictionary wasn't changed"))),
        }
    }

    /// The names of the dictionaries to choose from.
    pub(crate) fn list_dictionaries(&mut self) {
        let folders = self.spelling.places.as_ref().map(|p| &p.dictionaries);
        let files = folders.map(|f| installed(f)).unwrap_or_default();
        self.spelling.installed = Some(files.into_iter().map(|f| f.name).collect());
    }

    /// In the status bar: the document's language.
    pub(crate) fn language_status(&mut self, ui: &mut Ui) {
        ui.label(language_name(&self.document_language()))
            .on_hover_text(tr(LANGUAGE_HELP));
    }

    /// In the status bar: why the document isn't checked, when it should be.
    pub(crate) fn spelling_status(&self, ui: &mut Ui) {
        if let Some(text) = self.spelling.proof.checker.as_ref().and_then(trouble) {
            ui.separator();
            ui.label(egui::RichText::new(text).weak())
                .on_hover_text(tr(HELP));
        }
    }
}

const LANGUAGE_HELP: &str = mark(
    "The language of the document, for spelling and typography: its property lang, or else the one chosen in the settings, under Spelling.",
);

/// A language's own name, with its tag when that says more (`English (en_GB)`); the tag alone for a language
/// that has no name here.
fn language_name(tag: &str) -> String {
    match Language::from_tag(tag) {
        // The interface's Portuguese is Brazil's; the document's may not be.
        Some(l) => {
            let name = l.name().split(" (").next().unwrap_or_default();
            if tag == l.code() {
                name.to_owned()
            } else {
                format!("{name} ({tag})")
            }
        }
        None => tag.to_owned(),
    }
}

/// How to get a dictionary.
pub(crate) const HELP: &str = mark(
    "Feuillet uses the Hunspell dictionaries of your system. Install the one for this \
language (such as the package hunspell-fr), or put its .aff and .dic files in the folder “dictionaries” next to \
Feuillet's preferences, then start Feuillet again.",
);

/// Why nothing is checked, if so.
pub(crate) fn trouble(checker: &Checker) -> Option<String> {
    let language = checker.language().unwrap_or_default();
    match checker.status() {
        Status::Missing => Some(format!("{} {language}", tr("No spelling dictionary for"))),
        Status::Failed(e) => Some(format!("{}: {e}", tr("Spelling isn't checked"))),
        Status::Off | Status::Loading | Status::Ready(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::language_name;

    #[test]
    fn a_language_is_named_with_the_country_of_its_tag_only() {
        assert_eq!(language_name("pt"), "Português");
        assert_eq!(language_name("pt_PT"), "Português (pt_PT)");
        assert_eq!(language_name("hu_HU"), "hu_HU");
    }
}
