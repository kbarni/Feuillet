//! Grammar, in English only, with the rules of Harper: whole blocks are checked on a thread of their own,
//! since reading its word list takes half a second. Spelling is left to [`crate::Checker`], and advice on
//! style isn't given. The caller asks again on later frames; `wake` says when there is something new.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread;

use feuillet_core::table::is_sep;
use feuillet_core::{Block, BlockId, BlockKind};
use harper_core::linting::{Lint, LintGroup, LintKind, Linter, Suggestion};
use harper_core::parsers::{Parser, PlainEnglish};
use harper_core::spell::{Dictionary, FstDictionary};
use harper_core::{Dialect, Document, Span, Token, TokenKind, remove_overlaps};

use crate::words::prose;

/// The most corrections given for a remark.
const FIXES: usize = 7;
/// Blocks remembered before starting again.
const KEPT: usize = 20_000;
/// Rules not used. Those on spelling and names are the dictionary's business, and take `backlinks`, `file name`
/// or `30 MB` for mistakes. The next ones guess, and are wrong on good text more often than not. The last ones
/// print the text they are given on the terminal.
const OFF: [&str; 17] = [
    "SpellCheck",
    "SplitWords",
    "CompoundNouns",
    "OrthographicConsistency",
    "ExpandMemoryShorthands",
    "ExpandTimeShorthands",
    "RoadMap",
    "WrongNegative",
    "PhrasalVerbAsCompoundNoun",
    "MissingDeterminer",
    "MissingPreposition",
    "MissingTo",
    "ModalBeAdjective",
    "ExpandIme",
    "SeemsLikeAdjective",
    "ChickenAndEgg",
    "LookingForwardTo",
];
/// The rule that wants a capital at the start: not for list items, headings or cells.
const CAPITALS: &str = "SentenceCapitalization";

/// Something wrong at the chars `start..end` of a block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remark {
    pub start: usize,
    pub end: usize,
    /// What is wrong, in English.
    pub message: String,
    /// What can be put in its place; an empty one takes it out.
    pub fixes: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Remarks {
    /// In the order of the text; they don't overlap.
    pub list: Vec<Remark>,
    /// The block was checked as it is now; otherwise more may come.
    pub complete: bool,
}

/// What is sent to the thread for a block. The same passage always has the same remarks.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Passage {
    chars: Vec<char>,
    /// Chars that aren't English: code, formulas, addresses.
    skip: Vec<bool>,
    paragraph: bool,
}

/// The variety of English, and whether the document says which.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Variety {
    dialect: Dialect,
    known: bool,
}

struct Job {
    turn: u64,
    variety: Variety,
    block: BlockId,
    passage: Passage,
}

struct Answer {
    turn: u64,
    block: BlockId,
    passage: Passage,
    remarks: Vec<Remark>,
}

#[derive(Debug, Default)]
struct Known {
    /// What was checked last, and what was found.
    checked: Option<(Passage, Vec<Remark>)>,
    /// What the thread was asked since.
    asked: Option<Passage>,
}

pub struct Grammar {
    jobs: Sender<Job>,
    answers: Receiver<Answer>,
    variety: Option<Variety>,
    /// Changes with the variety: answers for an earlier one are dropped.
    turn: u64,
    known: HashMap<BlockId, Known>,
    /// Remarks the user doesn't want until the app closes: the message and the text.
    ignored: HashSet<(String, String)>,
    generation: u64,
    stopped: bool,
}

impl fmt::Debug for Grammar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Grammar")
            .field("variety", &self.variety)
            .field("stopped", &self.stopped)
            .finish_non_exhaustive()
    }
}

impl Grammar {
    /// `wake` is called from the thread when there are new answers for [`Grammar::poll`]. The word list is
    /// read only when there is something in English to check.
    pub fn new(wake: impl Fn() + Send + 'static) -> Self {
        let (jobs, todo) = channel();
        let (done, answers) = channel();
        // Without a thread the channel closes, and `poll` sees it.
        let _ = thread::Builder::new()
            .name("grammar".to_owned())
            .spawn(move || work(&todo, &done, &wake));
        Self {
            jobs,
            answers,
            variety: None,
            turn: 0,
            known: HashMap::new(),
            ignored: HashSet::new(),
            generation: 0,
            stopped: false,
        }
    }

    /// Checks documents in this language (a tag such as `en` or `en-GB`) from now on. Nothing is checked
    /// in a language other than English.
    pub fn set_language(&mut self, tag: Option<&str>) {
        let variety = tag.and_then(variety);
        if self.variety != variety {
            self.variety = variety;
            self.turn += 1;
            self.generation += 1;
            self.known.clear();
        }
    }

    /// Whether the language set is one it checks.
    pub fn is_active(&self) -> bool {
        self.variety.is_some() && !self.stopped
    }

    /// Changes whenever [`Grammar::remarks`] may answer differently for the same block.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Doesn't make this remark on this text again until the app closes.
    pub fn ignore(&mut self, message: &str, text: &str) {
        self.ignored.insert((message.to_owned(), text.to_owned()));
        self.generation += 1;
    }

    /// Takes in what the thread found.
    pub fn poll(&mut self) {
        loop {
            match self.answers.try_recv() {
                Ok(a) if a.turn == self.turn => {
                    let known = self.known.entry(a.block).or_default();
                    if known.asked.as_ref() == Some(&a.passage) {
                        known.asked = None;
                    }
                    known.checked = Some((a.passage, a.remarks));
                    self.generation += 1;
                }
                Ok(_) => {}
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    if !self.stopped {
                        self.stopped = true;
                        self.generation += 1;
                    }
                    return;
                }
            }
        }
    }

    /// What is wrong in a block, from what is known now; if it changed, it is checked again, and the remarks
    /// on the parts that didn't change stay meanwhile.
    pub fn remarks(&mut self, block: &Block) -> Remarks {
        let nothing = Remarks {
            complete: true,
            ..Remarks::default()
        };
        let Some(variety) = self.variety.filter(|_| !self.stopped) else {
            return nothing;
        };
        if !block.kind.is_text() || block.text.trim().is_empty() {
            return nothing;
        }
        let (chars, skip) = prose(block);
        let passage = Passage {
            chars,
            skip,
            paragraph: block.kind == BlockKind::Paragraph,
        };
        if self.known.len() > KEPT {
            self.known.clear();
        }
        let known = self.known.entry(block.id).or_default();
        let (mut list, complete) = match &known.checked {
            Some((p, list)) if *p == passage => (list.clone(), true),
            Some((p, list)) => (carried(&p.chars, list, &passage.chars), false),
            None => (Vec::new(), false),
        };
        list.retain(|r| {
            let text = passage.chars[r.start..r.end].iter().collect();
            !self.ignored.contains(&(r.message.clone(), text))
        });
        if !complete && known.asked.as_ref() != Some(&passage) {
            known.asked = Some(passage.clone());
            // It fails only when the thread is gone, which `poll` sees.
            let _ = self.jobs.send(Job {
                turn: self.turn,
                variety,
                block: block.id,
                passage,
            });
        }
        Remarks { list, complete }
    }
}

/// The remarks on the start and the end that `old` and `new` have in common, at their place in `new`.
fn carried(old: &[char], remarks: &[Remark], new: &[char]) -> Vec<Remark> {
    let same = |(a, b): &(&char, &char)| a == b;
    let shortest = old.len().min(new.len());
    let before = old.iter().zip(new).take_while(same).count();
    let after = old.iter().rev().zip(new.iter().rev());
    let after = after.take(shortest - before).take_while(same).count();
    remarks
        .iter()
        .filter_map(|r| {
            // What touches the change may not be wrong any more.
            if r.end < before {
                Some(r.clone())
            } else if r.start > old.len() - after {
                Some(Remark {
                    start: r.start + new.len() - old.len(),
                    end: r.end + new.len() - old.len(),
                    ..r.clone()
                })
            } else {
                None
            }
        })
        .collect()
}

/// The variety of English of a language tag; `None` for another language.
fn variety(tag: &str) -> Option<Variety> {
    let mut parts = tag.split(['-', '_', '.', '@']);
    if !parts.next()?.eq_ignore_ascii_case("en") {
        return None;
    }
    let region = parts.next().unwrap_or_default().to_ascii_uppercase();
    let dialect = match region.as_str() {
        "GB" | "IE" | "NZ" | "ZA" => Some(Dialect::British),
        "AU" => Some(Dialect::Australian),
        "CA" => Some(Dialect::Canadian),
        "IN" => Some(Dialect::Indian),
        "US" => Some(Dialect::American),
        _ => None,
    };
    Some(Variety {
        dialect: dialect.unwrap_or(Dialect::American),
        known: dialect.is_some(),
    })
}

// ---- on the thread ----------------------------------------------------------------------------------------

fn work(todo: &Receiver<Job>, done: &Sender<Answer>, wake: &dyn Fn()) {
    let mut rules: Option<(Dialect, LintGroup)> = None;
    while let Ok(first) = todo.recv() {
        let jobs: Vec<Job> = std::iter::once(first).chain(todo.try_iter()).collect();
        for (i, job) in jobs.iter().enumerate() {
            // A block being typed in is asked for at each key: only the last one counts.
            if jobs[i + 1..].iter().any(|j| j.block == job.block) {
                continue;
            }
            let dialect = job.variety.dialect;
            let mut group = match rules.take() {
                Some((d, group)) if d == dialect => group,
                _ => LintGroup::new_curated(FstDictionary::curated(), dialect),
            };
            // A rule that fails on some text must not end the checks: that block has no remark, and the
            // rules are made again.
            let found = catch_unwind(AssertUnwindSafe(|| {
                check(&mut group, &job.passage, job.variety)
            }));
            if found.is_ok() {
                rules = Some((dialect, group));
            }
            let answer = Answer {
                turn: job.turn,
                block: job.block,
                passage: job.passage.clone(),
                remarks: found.unwrap_or_default(),
            };
            if done.send(answer).is_err() {
                return;
            }
            wake();
        }
    }
}

/// Cuts a passage in English, things that aren't, and the cells of a table.
struct Pieces<'a>(&'a Passage);

impl Parser for Pieces<'_> {
    fn parse(&self, source: &[char]) -> Vec<Token> {
        #[derive(PartialEq)]
        enum Is {
            English,
            Other,
            Border,
        }
        let is = |i: usize| {
            if is_sep(source[i]) {
                Is::Border
            } else if self.0.skip[i] {
                Is::Other
            } else {
                Is::English
            }
        };
        let mut tokens = Vec::new();
        let mut start = 0;
        while start < source.len() {
            let what = is(start);
            let len = (start..source.len()).take_while(|i| is(*i) == what).count();
            let span = Span::new(start, start + len);
            match what {
                Is::Border => tokens.push(Token::new(span, TokenKind::ParagraphBreak)),
                Is::Other => tokens.push(Token::new(span, TokenKind::Unlintable)),
                Is::English => {
                    let mut piece = PlainEnglish.parse(&source[start..start + len]);
                    piece.iter_mut().for_each(|t| t.span.push_by(start));
                    tokens.append(&mut piece);
                }
            }
            start += len;
        }
        tokens
    }
}

fn check(group: &mut LintGroup, passage: &Passage, variety: Variety) -> Vec<Remark> {
    for rule in OFF {
        group.config.set_rule_enabled(rule, false);
    }
    group.config.set_rule_enabled(CAPITALS, passage.paragraph);
    let text = plain(&passage.chars);
    let words = FstDictionary::curated();
    let document = Document::new(&text, &Pieces(passage), &*words);
    let mut lints = group.lint(&document);
    lints.retain(|l| is_mistake(l, variety) && is_in_prose(l, passage));
    // A name can start a sentence without a capital: `egui`, `iPhone`.
    lints.retain(|l| {
        l.lint_kind != LintKind::Capitalization
            || words.contains_word(&passage.chars[l.span.start..l.span.end])
    });
    remove_overlaps(&mut lints);
    lints.sort_by_key(|l| l.span.start);
    lints.iter().map(|l| remark(l, &passage.chars)).collect()
}

/// The text with the apostrophes of its words as `'`, the only ones some rules know. Offsets stay the same.
fn plain(chars: &[char]) -> String {
    let letter = |i: Option<usize>| {
        i.and_then(|i| chars.get(i))
            .is_some_and(|c| c.is_alphabetic())
    };
    let apostrophe = |i: usize| letter(i.checked_sub(1)) && letter(Some(i + 1));
    let plain = |(i, c): (usize, &char)| match c {
        '\u{2019}' if apostrophe(i) => '\'',
        c => *c,
    };
    chars.iter().enumerate().map(plain).collect()
}

/// Whether a remark is about a mistake, not spelling or taste.
fn is_mistake(lint: &Lint, variety: Variety) -> bool {
    match lint.lint_kind {
        LintKind::Spelling
        | LintKind::Readability
        | LintKind::Enhancement
        | LintKind::Redundancy
        | LintKind::Style
        | LintKind::Formatting => false,
        // Whether a word is American or British matters only if the document says which it is.
        LintKind::Regionalism => variety.known,
        _ => true,
    }
}

/// Whether a remark is on something, and its corrections would touch only English in one cell.
fn is_in_prose(lint: &Lint, passage: &Passage) -> bool {
    let (a, b) = (lint.span.start, lint.span.end);
    a < b
        && b <= passage.chars.len()
        && !passage.skip[a..b].contains(&true)
        && !passage.chars[a..b].iter().any(|c| is_sep(*c))
}

fn remark(lint: &Lint, chars: &[char]) -> Remark {
    let (start, end) = (lint.span.start, lint.span.end);
    let found: String = chars[start..end].iter().collect();
    let curly = chars.contains(&'\u{2019}');
    let mut fixes: Vec<String> = Vec::new();
    for s in &lint.suggestions {
        let with: String = match s {
            Suggestion::ReplaceWith(with) => with.iter().collect(),
            Suggestion::InsertAfter(more) => found.chars().chain(more.iter().copied()).collect(),
            Suggestion::Remove => String::new(),
        };
        let with = if curly {
            with.replace('\'', "\u{2019}")
        } else {
            with
        };
        if with != found && !fixes.iter().any(|f| f.trim() == with.trim()) {
            fixes.push(with);
        }
    }
    fixes.truncate(FIXES);
    Remark {
        start,
        end,
        message: quoted(&lint.message),
        fixes,
    }
}

/// Harper writes its messages in Markdown: `` `word` `` becomes “word”.
fn quoted(message: &str) -> String {
    let mut open = false;
    message
        .chars()
        .map(|c| {
            if c != '`' {
                return c;
            }
            open = !open;
            if open { '“' } else { '”' }
        })
        .collect()
}
