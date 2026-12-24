//! Spelling and grammar: the checkers on the document's language, the mistakes of the blocks on screen, the way to the
//! next one, and the user's own words.

use std::collections::HashMap;
use std::path::PathBuf;

use feuillet_core::find::Match;
use feuillet_core::i18n::tr;
use feuillet_core::keymap::Command;
use feuillet_core::{BlockId, Pos, Selection, Typography, props};
use feuillet_proof::{Checker, Found, Grammar, Proof, Status, system_language};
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

type Generation = (Option<u64>, Option<u64>);

#[derive(Debug, Default)]
pub struct Spelling {
    /// `None` checks nothing (tests, unless they set it).
    pub places: Option<Places>,
    pub proof: Proof,
    /// The user's words, in alphabetical order.
    pub words: Vec<String>,
    pub system: Option<String>,
    found: HashMap<BlockId, (u64, Generation, Found)>,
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
        self.spelling.proof = Proof::default();
    }

    /// The open document's language: its own, else the one in the settings, else the system's.
    pub(crate) fn document_language(&self) -> String {
        let own = props::language(self.page.editor.doc().front_matter.as_deref());
        own.or_else(|| self.settings.language.clone())
            .or_else(|| self.spelling.system.clone())
            .unwrap_or_else(|| "en".to_owned())
    }

    /// Keeps the checkers and the typography rules on the document's language, and takes in what was found.
    pub(crate) fn update_spelling(&mut self) {
        let tag = self.document_language();
        let rules = Typography::new(&tag, self.settings.typography);
        self.page.editor.set_typography(rules);
        let tag = self.has_doc().then_some(tag.as_str());
        let s = &mut self.spelling;
        let Some(places) = &s.places else {
            return;
        };
        if self.settings.spelling_off {
            s.proof.checker = None;
        } else {
            let checker = s.proof.checker.get_or_insert_with(|| {
                let mut c = Checker::new(places.dictionaries.clone(), self.wake.waker());
                c.set_own_words(&s.words);
                c
            });
            checker.set_language(tag);
            checker.poll();
        }
        if self.settings.grammar_off {
            s.proof.grammar = None;
        } else {
            let wake = &self.wake;
            let new = || Grammar::new(wake.waker());
            let grammar = s.proof.grammar.get_or_insert_with(new);
            grammar.set_language(tag);
            grammar.poll();
        }
        if !s.proof.is_on() {
            s.found.clear();
            s.seek = None;
            return;
        }
        self.continue_seek();
    }

    /// The mistakes of block number `i`, from what is known now.
    fn check_block(&mut self, i: usize) -> Found {
        let s = &mut self.spelling;
        let Some(b) = self.page.editor.doc().blocks().get(i) else {
            return Found::default();
        };
        let now = (b.rev, s.proof.generation());
        match s.found.get(&b.id) {
            Some((rev, generation, m)) if (*rev, *generation) == now => m.clone(),
            _ => {
                let m = s.proof.check(b);
                s.found.insert(b.id, (now.0, now.1, m.clone()));
                m
            }
        }
    }

    /// Looks up the blocks on screen.
    pub(crate) fn check_shown(&mut self, height: usize) {
        if !self.spelling.proof.is_on() {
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

    /// The mistakes known in a block and whether each is of spelling, but not on the word being typed.
    pub(crate) fn mistakes(
        &self,
        block: BlockId,
    ) -> impl Iterator<Item = ((usize, usize), bool)> + '_ {
        let sel = self.page.editor.selection();
        let typing = move |b: usize| sel.is_caret() && sel.head == Pos::new(block, b);
        let found = self.spelling.found.get(&block);
        found
            .into_iter()
            .flat_map(|(_, _, m)| {
                let words = m.words.iter().map(|w| (*w, true));
                words.chain(m.remarks.iter().map(|r| ((r.start, r.end), false)))
            })
            .filter(move |((_, b), _)| !typing(*b))
    }

    pub(crate) fn run_spelling(&mut self, cmd: Command) {
        let proof = &self.spelling.proof;
        if !proof.is_on() {
            self.say(tr("Spelling isn't checked.").to_owned());
            return;
        }
        // Without a dictionary there is still the grammar.
        let grammar = proof.has_grammar();
        if let Some(why) = self.spelling_trouble().filter(|_| !grammar) {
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
        let on = |a: usize, b: usize| a <= at.offset && end.offset <= b;
        let word = known.words.into_iter().find(|(a, b)| on(*a, *b));
        let remark = known.remarks.into_iter().find(|r| on(r.start, r.end));
        let Some((start, end)) = word.or(remark.as_ref().map(|r| (r.start, r.end))) else {
            let nothing = if grammar {
                tr("There is no mistake at the caret.")
            } else {
                tr("There is no spelling mistake at the caret.")
            };
            self.say(nothing.to_owned());
            return;
        };
        let text = &self.page.editor.doc().blocks()[i].text;
        let text: String = text.chars().skip(start).take(end - start).collect();
        let block = at.block;
        let at = Match { block, start, end };
        match remark {
            Some(remark) if word.is_none() => self.open_remark(at, text, remark),
            _ => self.open_corrections(at, text),
        }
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
            if let Some((start, end)) = m.next(from) {
                let block = self.page.editor.doc().blocks()[i].id;
                self.page.select_match(Match { block, start, end });
                if let Some(r) = m.remarks.into_iter().find(|r| r.start == start) {
                    self.say(r.message);
                }
                return;
            }
            seek.done += 1;
        }
        let nothing = if self.spelling.proof.has_grammar() {
            tr("No mistakes found.")
        } else {
            tr("No spelling mistakes found.")
        };
        self.say(nothing.to_owned());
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
                if let Some(c) = &mut self.spelling.proof.checker {
                    c.set_own_words(&list);
                }
                self.spelling.words = list;
            }
            Err(e) => self.say(format!("{}: {e}", tr("Your dictionary wasn't changed"))),
        }
    }

    /// For the status bar: why the document isn't checked, when it should be.
    pub(crate) fn spelling_trouble(&self) -> Option<String> {
        self.spelling.proof.checker.as_ref().and_then(trouble)
    }
}
