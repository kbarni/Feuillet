//! Spelling and grammar together, as the front ends show them.

use feuillet_core::Block;

use crate::{Checker, Grammar, Remark};

/// What checks the open document; a part that is `None` is turned off.
#[derive(Debug, Default)]
pub struct Proof {
    pub checker: Option<Checker>,
    pub grammar: Option<Grammar>,
}

/// What is wrong in a block.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// The misspelled words, as char ranges.
    pub words: Vec<(usize, usize)>,
    /// The other mistakes. None is on a misspelled word: that comes first.
    pub remarks: Vec<Remark>,
    /// Everything was looked up; otherwise more may come.
    pub complete: bool,
}

impl Proof {
    /// Whether anything can be found in the open document's language.
    pub fn is_on(&self) -> bool {
        self.checker.is_some() || self.has_grammar()
    }

    /// Whether grammar is checked too: it is turned on, and the document is in English.
    pub fn has_grammar(&self) -> bool {
        self.grammar.as_ref().is_some_and(Grammar::is_active)
    }

    /// Changes whenever [`Proof::check`] may answer differently for the same block.
    pub fn generation(&self) -> (Option<u64>, Option<u64>) {
        (
            self.checker.as_ref().map(Checker::generation),
            self.grammar.as_ref().map(Grammar::generation),
        )
    }

    /// The mistakes of a block, from what is known now; the rest is looked up.
    pub fn check(&mut self, block: &Block) -> Found {
        let spelling = self.checker.as_mut().map(|c| c.mistakes(block));
        let grammar = self.grammar.as_mut().map(|g| g.remarks(block));
        let complete = spelling.as_ref().is_none_or(|m| m.complete)
            && grammar.as_ref().is_none_or(|r| r.complete);
        let words = spelling.unwrap_or_default().words;
        let mut remarks = grammar.unwrap_or_default().list;
        remarks.retain(|r| !words.iter().any(|&(a, b)| a < r.end && r.start < b));
        Found {
            words,
            remarks,
            complete,
        }
    }
}

impl Found {
    /// The first mistake that starts at `from` or after.
    pub fn next(&self, from: usize) -> Option<(usize, usize)> {
        let remarks = self.remarks.iter().map(|r| (r.start, r.end));
        let all = self.words.iter().copied().chain(remarks);
        all.filter(|(a, _)| *a >= from).min()
    }
}
