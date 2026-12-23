//! Spelling: the checker on the document's language, the mistakes of the blocks on screen, the way to the
//! next one, and the user's own words.

use std::collections::HashMap;
use std::path::PathBuf;

use feuillet_core::find::Match;
use feuillet_core::i18n::tr;
use feuillet_core::keymap::Command;
use feuillet_core::{BlockId, Pos, Selection, Typography, props};
use feuillet_proof::{Checker, Mistakes, Status, system_language};
use feuillet_store::words;

use crate::app::App;

/// Blocks looked up ahead when going to the next mistake.
const AHEAD: usize = 100;

/// Where dictionaries and the user's words are.
#[derive(Clone, Debug, Default)]
pub struct Places {
    /// Folders with Hunspell dictionaries; the first one that has a language wins.
    pub dictionaries: Vec<PathBuf>,
    /// The file with the user's own words.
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

/// A search for the next mistake, which can wait for words to be looked up.
#[derive(Clone, Copy, Debug)]
struct Seek {
    /// What it started from: it stops if the user does something else.
    from: (u64, Selection),
    block: usize,
    offset: usize,
    /// Blocks gone through.
    done: usize,
}

#[derive(Debug, Default)]
pub struct Spelling {
    /// `None` checks nothing (tests, unless they set it).
    pub places: Option<Places>,
    pub checker: Option<Checker>,
    /// The user's words, in alphabetical order.
    pub words: Vec<String>,
    pub system: Option<String>,
    found: HashMap<BlockId, (u64, u64, Mistakes)>,
    seek: Option<Seek>,
}

/// Why nothing is checked, if so.
fn trouble(checker: &Checker) -> Option<String> {
    let language = checker.language().unwrap_or_default();
    match checker.status() {
        Status::Missing => Some(format!("{} {language}", tr("No spelling dictionary for"))),
        Status::Failed(e) => Some(format!("{}: {e}", tr("Spelling isn't checked"))),
        Status::Off | Status::Loading | Status::Ready(_) => None,
    }
}

impl App {
    /// Checks spelling from now on, unless the preferences say not to.
    pub fn set_spelling(&mut self, places: Places) {
        if let Some(path) = &places.words {
            match words::load(path) {
                Ok(list) => self.spelling.words = list,
                Err(e) => {
                    let what = tr("Can't read your dictionary");
                    self.say(format!("{what} {}: {e}", path.display()));
                }
            }
        }
        self.spelling.system = system_language();
        self.spelling.places = Some(places);
        self.spelling.checker = None;
    }

    /// The open document's language: its own, else the one in the settings, else the system's.
    pub(crate) fn document_language(&self) -> String {
        let own = props::language(self.page.editor.doc().front_matter.as_deref());
        own.or_else(|| self.settings.language.clone())
            .or_else(|| self.spelling.system.clone())
            .unwrap_or_else(|| "en".to_owned())
    }

    /// Keeps the checker and the typography rules on the document's language, and takes in what was found.
    pub(crate) fn update_spelling(&mut self) {
        let tag = self.document_language();
        let rules = Typography::new(&tag, self.settings.typography);
        self.page.editor.set_typography(rules);
        let checked = self.has_doc();
        let Some(places) = self
            .spelling
            .places
            .as_ref()
            .filter(|_| !self.settings.spelling_off)
        else {
            self.spelling.checker = None;
            self.spelling.found.clear();
            return;
        };
        let checker = self.spelling.checker.get_or_insert_with(|| {
            let mut c = Checker::new(places.dictionaries.clone(), self.wake.waker());
            c.set_own_words(&self.spelling.words);
            c
        });
        checker.set_language(checked.then_some(tag.as_str()));
        checker.poll();
        self.continue_seek();
    }

    /// The mistakes of block number `i`, from what is known now.
    fn check_block(&mut self, i: usize) -> Mistakes {
        let s = &mut self.spelling;
        let (Some(checker), Some(b)) = (&mut s.checker, self.page.editor.doc().blocks().get(i))
        else {
            return Mistakes::default();
        };
        let now = (b.rev, checker.generation());
        match s.found.get(&b.id) {
            Some((rev, generation, m)) if (*rev, *generation) == now => m.clone(),
            _ => {
                let m = checker.mistakes(b);
                s.found.insert(b.id, (now.0, now.1, m.clone()));
                m
            }
        }
    }

    /// Looks up the blocks on screen.
    pub(crate) fn check_shown(&mut self, height: usize) {
        if self.spelling.checker.is_none() {
            return;
        }
        if self.spelling.found.len() > 2 * self.page.editor.doc().len() + AHEAD {
            self.spelling.found.clear();
        }
        let rows = self.page.rows().iter().skip(self.page.scroll).take(height);
        let mut shown: Vec<usize> = rows.map(|r| r.block).collect();
        shown.dedup();
        for i in shown {
            self.check_block(i);
        }
    }

    /// The misspelled words known in a block, but not the one being typed.
    pub(crate) fn misspelled(&self, block: BlockId) -> impl Iterator<Item = (usize, usize)> + '_ {
        let sel = self.page.editor.selection();
        let typing = move |b: usize| sel.is_caret() && sel.head == Pos::new(block, b);
        let found = self.spelling.found.get(&block);
        found
            .into_iter()
            .flat_map(|(_, _, m)| m.words.iter().copied())
            .filter(move |(_, b)| !typing(*b))
    }

    pub(crate) fn run_spelling(&mut self, cmd: Command) {
        let Some(checker) = &self.spelling.checker else {
            self.say(tr("Spelling isn't checked.").to_owned());
            return;
        };
        if let Some(why) = trouble(checker) {
            self.say(why);
            return;
        }
        let doc = self.page.editor.doc();
        let sel = self.page.editor.selection();
        if cmd == Command::NextMistake {
            let (_, end) = sel.ordered(doc);
            self.spelling.seek = doc.index_of(end.block).map(|block| Seek {
                from: (doc.revision(), sel),
                block,
                offset: end.offset,
                done: 0,
            });
            self.continue_seek();
            return;
        }
        let (at, end) = sel.ordered(doc);
        let Some(i) = doc.index_of(at.block) else {
            return;
        };
        let known = self.check_block(i);
        let on = |(a, b): &&(usize, usize)| *a <= at.offset && end.offset <= *b;
        let Some(&(start, end)) = known.words.iter().find(on) else {
            self.say(tr("There is no spelling mistake at the caret.").to_owned());
            return;
        };
        let text = &self.page.editor.doc().blocks()[i].text;
        let word: String = text.chars().skip(start).take(end - start).collect();
        let block = at.block;
        self.open_corrections(Match { block, start, end }, word);
    }

    fn continue_seek(&mut self) {
        let Some(mut seek) = self.spelling.seek.take() else {
            return;
        };
        let ed = &self.page.editor;
        if seek.from != (ed.doc().revision(), ed.selection()) {
            return;
        }
        let n = ed.doc().len();
        // The first block comes again at the end, for what is before the caret.
        while seek.done <= n {
            let i = (seek.block + seek.done) % n;
            let m = self.check_block(i);
            if !m.complete {
                for ahead in 1..AHEAD.min(n) {
                    self.check_block((i + ahead) % n);
                }
                self.spelling.seek = Some(seek);
                return;
            }
            let from = if seek.done == 0 { seek.offset } else { 0 };
            if let Some(&(start, end)) = m.words.iter().find(|(a, _)| *a >= from) {
                let block = self.page.editor.doc().blocks()[i].id;
                self.page.select_match(Match { block, start, end });
                return;
            }
            seek.done += 1;
        }
        self.say(tr("No spelling mistakes found.").to_owned());
    }

    /// Adds a word to the user's dictionary, or takes it out.
    pub(crate) fn change_words(&mut self, word: &str, add: bool) {
        let file = self.spelling.places.as_ref().and_then(|p| p.words.as_ref());
        let changed = match file {
            Some(path) if add => words::add(path, word),
            Some(path) => words::remove(path, word),
            None => return,
        };
        match changed {
            Ok(list) => {
                if let Some(c) = &mut self.spelling.checker {
                    c.set_own_words(&list);
                }
                self.spelling.words = list;
            }
            Err(e) => self.say(format!("{}: {e}", tr("Your dictionary wasn't changed"))),
        }
    }

    /// For the status bar: why the document isn't checked, when it should be.
    pub(crate) fn spelling_trouble(&self) -> Option<String> {
        self.spelling.checker.as_ref().and_then(trouble)
    }
}
