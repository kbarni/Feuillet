//! Undo and redo. Consecutive typing (or deleting) within a short pause is one undo step, as long as the
//! caret didn't jump in between; every structural edit is its own step.

use crate::model::Document;
use crate::ops::{Op, OpError};
use crate::selection::Selection;

/// Pause, in seconds, after which the next keystroke starts a new undo step.
const BURST_PAUSE: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    Typing,
    Deleting,
    Other,
}

#[derive(Clone, Debug)]
pub struct Transaction {
    pub ops: Vec<Op>,
    pub before: Selection,
    pub after: Selection,
}

#[derive(Clone, Debug, Default)]
pub struct History {
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
    last: Option<(EditKind, f64)>,
}

impl History {
    pub fn record(&mut self, tx: Transaction, kind: EditKind, now: f64) {
        if tx.ops.is_empty() {
            return;
        }
        self.redo.clear();
        let joins = kind != EditKind::Other
            && self
                .last
                .is_some_and(|(k, t)| k == kind && now - t < BURST_PAUSE)
            && self.undo.last().is_some_and(|prev| prev.after == tx.before);
        match self.undo.last_mut() {
            Some(prev) if joins => {
                prev.ops.extend(tx.ops);
                prev.after = tx.after;
            }
            _ => self.undo.push(tx),
        }
        self.last = Some((kind, now));
    }

    /// Ends the current burst, so the next edit is a new undo step (after a caret move, for instance).
    pub fn break_burst(&mut self) {
        self.last = None;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Reverts the last step and returns the selection from before it.
    pub fn undo(&mut self, doc: &mut Document) -> Result<Option<Selection>, OpError> {
        let Some(tx) = self.undo.pop() else {
            return Ok(None);
        };
        for op in tx.ops.iter().rev() {
            op.inverse().apply(doc)?;
        }
        let sel = tx.before;
        self.redo.push(tx);
        self.last = None;
        Ok(Some(sel))
    }

    /// Re-applies the last undone step and returns the selection from after it.
    pub fn redo(&mut self, doc: &mut Document) -> Result<Option<Selection>, OpError> {
        let Some(tx) = self.redo.pop() else {
            return Ok(None);
        };
        for op in &tx.ops {
            op.apply(doc)?;
        }
        let sel = tx.after;
        self.undo.push(tx);
        self.last = None;
        Ok(Some(sel))
    }
}
