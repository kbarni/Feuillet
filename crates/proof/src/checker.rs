//! The checker: it answers from what it knows and looks up the rest on its own thread, because reading a
//! dictionary takes tens of milliseconds and suggestions up to a second. The caller asks again on later
//! frames; `wake` says when there is something new.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread;

use feuillet_core::Block;

use crate::dictionary::{Dictionary, elided, find};
use crate::words::{normal, words};

/// The most suggestions given for a word.
const SUGGESTIONS: usize = 7;
/// Words looked up between two answers, so the first ones don't wait for a long document.
const BATCH: usize = 200;

/// The state of the dictionary.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Status {
    /// No language set: nothing is checked.
    #[default]
    Off,
    Loading,
    /// Checking with this dictionary (`fr_CA`).
    Ready(String),
    /// No dictionary is installed for the language.
    Missing,
    /// The dictionary can't be read, and why.
    Failed(String),
}

/// The misspelled words of a block, as char ranges.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mistakes {
    pub words: Vec<(usize, usize)>,
    /// Every word was looked up; otherwise more may come.
    pub complete: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Suggestions {
    /// Being looked for.
    Pending,
    /// Best first; may be empty.
    Ready(Vec<String>),
}

enum Job {
    Load(String),
    Check(Vec<String>),
    Suggest(String),
}

enum Answer {
    Loaded(Status),
    Checked(Vec<(String, bool)>),
    Suggested(String, Vec<String>),
}

pub struct Checker {
    /// Each job and answer carries the number of the language it was made for: late ones are dropped.
    jobs: Sender<(u64, Job)>,
    answers: Receiver<(u64, Answer)>,
    language: Option<String>,
    turn: u64,
    status: Status,
    /// Words looked up, and whether they are right; `None` while waiting.
    known: HashMap<String, Option<bool>>,
    suggestions: HashMap<String, Suggestions>,
    /// The user's own words and those ignored until the app closes, lower case.
    own: HashSet<String>,
    ignored: HashSet<String>,
    generation: u64,
}

impl fmt::Debug for Checker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Checker")
            .field("language", &self.language)
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

impl Checker {
    /// A checker that looks for dictionaries in `folders`, in that order. `wake` is called from its thread
    /// when there are new answers for [`Checker::poll`].
    pub fn new(folders: Vec<PathBuf>, wake: impl Fn() + Send + 'static) -> Self {
        let (jobs, todo) = channel();
        let (done, answers) = channel();
        // Without a thread the channel closes, and `poll` says so.
        let _ = thread::Builder::new()
            .name("spelling".to_owned())
            .spawn(move || work(&folders, &todo, &done, &wake));
        Self {
            jobs,
            answers,
            language: None,
            turn: 0,
            status: Status::Off,
            known: HashMap::new(),
            suggestions: HashMap::new(),
            own: HashSet::new(),
            ignored: HashSet::new(),
            generation: 0,
        }
    }

    /// Checks in this language (a tag such as `fr` or `en-GB`) from now on; `None` checks nothing. Does
    /// nothing when it is the language already.
    pub fn set_language(&mut self, tag: Option<&str>) {
        if self.language.as_deref() == tag {
            return;
        }
        self.language = tag.map(str::to_owned);
        self.turn += 1;
        self.generation += 1;
        self.known.clear();
        self.suggestions.clear();
        self.status = Status::Off;
        if let Some(tag) = tag {
            self.status = Status::Loading;
            self.send(Job::Load(tag.to_owned()));
        }
    }

    pub fn language(&self) -> Option<&str> {
        self.language.as_deref()
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    /// Changes whenever [`Checker::mistakes`] may answer differently for the same block.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The user's own words, right in every language and in any case.
    pub fn set_own_words(&mut self, words: &[String]) {
        self.own = words.iter().map(|w| own_key(w)).collect();
        self.generation += 1;
    }

    /// Takes a word as right until the app closes.
    pub fn ignore(&mut self, word: &str) {
        self.ignored.insert(own_key(word));
        self.generation += 1;
    }

    /// Takes in what the thread found.
    pub fn poll(&mut self) {
        loop {
            match self.answers.try_recv() {
                Ok((turn, answer)) if turn == self.turn => self.take(answer),
                Ok(_) => {}
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    if !matches!(self.status, Status::Off | Status::Failed(_)) {
                        self.status = Status::Failed("the spell checker stopped".to_owned());
                        self.generation += 1;
                    }
                    return;
                }
            }
        }
    }

    fn take(&mut self, answer: Answer) {
        match answer {
            Answer::Loaded(status) => self.status = status,
            Answer::Checked(found) => {
                let found = found.into_iter().map(|(w, ok)| (w, Some(ok)));
                self.known.extend(found);
            }
            Answer::Suggested(word, list) => {
                self.suggestions.insert(word, Suggestions::Ready(list));
            }
        }
        self.generation += 1;
    }

    /// The misspelled words of a block, from what is known now; the others are looked up. Finds nothing
    /// without a dictionary.
    pub fn mistakes(&mut self, block: &Block) -> Mistakes {
        match self.status {
            Status::Ready(_) => {}
            Status::Loading => return Mistakes::default(),
            _ => {
                return Mistakes {
                    complete: true,
                    ..Mistakes::default()
                };
            }
        }
        let mut out = Mistakes {
            complete: true,
            ..Mistakes::default()
        };
        let mut unknown = Vec::new();
        for w in words(block) {
            match self.known.get(&w.text) {
                Some(Some(true)) => {}
                Some(Some(false)) if self.is_accepted(&w.text) => {}
                Some(Some(false)) => out.words.push((w.start, w.end)),
                Some(None) => out.complete = false,
                None => {
                    out.complete = false;
                    self.known.insert(w.text.clone(), None);
                    unknown.push(w.text);
                }
            }
        }
        if !unknown.is_empty() {
            self.send(Job::Check(unknown));
        }
        out
    }

    /// Whether the user took a word as right: itself, after an elision (`l'Inria`) or before `'s`.
    fn is_accepted(&self, word: &str) -> bool {
        let word = own_key(word);
        let has = |w: &str| self.own.contains(w) || self.ignored.contains(w);
        has(&word) || elided(&word).is_some_and(has) || word.strip_suffix("'s").is_some_and(has)
    }

    /// Corrections for a misspelled word, looked for the first time it is asked.
    pub fn suggestions(&mut self, word: &str) -> Suggestions {
        if let Some(s) = self.suggestions.get(word) {
            return s.clone();
        }
        if !matches!(self.status, Status::Ready(_)) {
            return Suggestions::Ready(Vec::new());
        }
        self.suggestions
            .insert(word.to_owned(), Suggestions::Pending);
        self.send(Job::Suggest(word.to_owned()));
        Suggestions::Pending
    }

    fn send(&self, job: Job) {
        // It fails only when the thread is gone, which `poll` reports.
        let _ = self.jobs.send((self.turn, job));
    }
}

/// How the user's words are compared.
fn own_key(word: &str) -> String {
    normal(word).to_lowercase()
}

fn work(
    folders: &[PathBuf],
    todo: &Receiver<(u64, Job)>,
    done: &Sender<(u64, Answer)>,
    wake: &dyn Fn(),
) {
    let mut dictionary: Option<Dictionary> = None;
    let mut current = 0;
    // `false` when the checker is gone.
    let answer = |turn: u64, a: Answer| {
        let sent = done.send((turn, a)).is_ok();
        if sent {
            wake();
        }
        sent
    };
    while let Ok((turn, job)) = todo.recv() {
        let sent = match (job, &dictionary) {
            (Job::Load(tag), _) => {
                current = turn;
                dictionary = None;
                let status = match find(folders, &tag) {
                    None => Status::Missing,
                    Some(files) => match Dictionary::open(&files) {
                        Ok(d) => {
                            dictionary = Some(d);
                            Status::Ready(files.name)
                        }
                        Err(e) => Status::Failed(format!("{}: {e}", files.dic.display())),
                    },
                };
                answer(turn, Answer::Loaded(status))
            }
            (Job::Check(words), Some(d)) if turn == current => words.chunks(BATCH).all(|some| {
                let found = some.iter().map(|w| (w.clone(), d.is_correct(w)));
                answer(turn, Answer::Checked(found.collect()))
            }),
            (Job::Suggest(word), Some(d)) if turn == current => {
                let list = d.suggest(&word, SUGGESTIONS);
                answer(turn, Answer::Suggested(word, list))
            }
            _ => true,
        };
        if !sent {
            return;
        }
    }
}
