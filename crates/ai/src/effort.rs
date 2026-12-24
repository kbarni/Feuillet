//! How long the model is asked to reason before it answers: enough for the task, and no more. Servers and
//! models differ in what they accept, so what one refuses is remembered, in memory only.

use std::sync::{Arc, Mutex, PoisonError};

use crate::server::Server;
use crate::task::Task;

/// A value of the API's `reasoning_effort`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Effort {
    None,
    Low,
}

impl Effort {
    pub(crate) fn value(self) -> &'static str {
        match self {
            Effort::None => "none",
            Effort::Low => "low",
        }
    }
}

impl Task {
    /// What to ask for, best first; after these, the model's own default.
    fn efforts(self) -> &'static [Effort] {
        match self {
            Task::Correct | Task::Reformulate | Task::Translate => &[Effort::None, Effort::Low],
            Task::Develop | Task::Change => &[Effort::Low],
            // They need the whole text understood.
            Task::Feedback | Task::Question => &[],
        }
    }
}

/// What servers refused, until the app closes. Clones share it.
#[derive(Clone, Debug, Default)]
pub struct Refused(Arc<Mutex<Vec<(Server, Effort)>>>);

impl Refused {
    /// What to try with this server, in order; `None` says nothing about reasoning.
    pub(crate) fn to_try(&self, task: Task, server: &Server) -> Vec<Option<Effort>> {
        let known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let refused = |e: Effort| known.iter().any(|(s, r)| s == server && *r == e);
        let efforts = task.efforts().iter().copied();
        let left = efforts.filter(|e| !refused(*e)).map(Some);
        left.chain([None]).collect()
    }

    pub(crate) fn add(&self, server: &Server, effort: Effort) {
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if !known.iter().any(|(s, e)| s == server && *e == effort) {
            known.push((server.clone(), effort));
        }
    }
}
