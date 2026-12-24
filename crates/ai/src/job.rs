//! One command of the assistant, from the key to the answer read: what the front ends run on a thread, and
//! how they say what went wrong.

use feuillet_core::NewBlock;
use feuillet_core::i18n::tr;

use crate::client::{Cancel, Error, Message, ask_for};
use crate::conversation::Exchange;
use crate::effort::Refused;
use crate::key::{Key, KeyStore, VARIABLE};
use crate::passage::Passage;
use crate::server::{Address, BadAddress, Server};
use crate::suggestions::Suggestions;
use crate::task::Task;

/// A request ready to be sent.
#[derive(Clone, Debug)]
pub struct Job {
    pub task: Task,
    pub passage: Passage,
    /// What the user wrote, for the tasks that are free.
    pub request: String,
    /// What was said before, for a question.
    pub earlier: Vec<Exchange>,
    pub language: String,
    pub server: Server,
    pub keys: KeyStore,
    /// The key of the environment variable, used instead of the keyring's.
    pub environment: Option<Key>,
    /// Asks the model to reason only as much as the task needs; `None` leaves it to the model.
    pub reasoning: Option<Refused>,
    pub cancel: Cancel,
}

/// What a request gives.
#[derive(Clone, Debug)]
pub enum Outcome {
    /// For the passage, once accepted; and the passage with it, in Markdown.
    Rewrite(Suggestions, String),
    /// About the document; and the answer as it came, for the questions that follow.
    Comments(Vec<NewBlock>, String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    Server(Error),
    /// The answer doesn't fit the text.
    Unusable,
    Keyring(String),
    NoThread(String),
}

impl Job {
    /// Sends the passage and reads the answer. Waits for the server, and for the user to unlock the
    /// keyring: run it on a thread of its own.
    pub fn run(self) -> Result<Outcome, Trouble> {
        let key = match self.environment {
            Some(k) => Some(k),
            None => match self.keys.get(&self.server.address) {
                Ok(k) => k,
                // A server at home rarely needs one, and says so if it does.
                Err(_) if self.server.address.is_local() || self.server.address.is_exposed() => {
                    None
                }
                Err(e) => return Err(Trouble::Keyring(e)),
            },
        };
        let (task, passage) = (self.task, self.passage);
        let (server, key, cancel) = (&self.server, key.as_ref(), &self.cancel);
        let shapes = task.is_free() && passage.shapes();
        let instructions = task.instructions(&self.language, shapes);
        let mut said = Vec::new();
        if task.is_free() {
            for e in &self.earlier {
                said.extend([e.question.clone(), e.answer.clone()]);
            }
            said.push(self.request.clone());
            // The text goes with the first thing asked: questions and answers have to take turns.
            said[0] = format!("<text>\n{}\n</text>\n\n{}", passage.text(), said[0]);
        } else {
            said.push(passage.text().to_owned());
        }
        let mut messages = vec![Message::system(&instructions)];
        messages.extend(said.iter().enumerate().map(|(i, text)| match i % 2 {
            0 => Message::user(text),
            _ => Message::assistant(text),
        }));
        let reasoning = self.reasoning.as_ref();
        let answer =
            ask_for(task, server, key, &messages, reasoning, cancel).map_err(Trouble::Server)?;
        if !task.rewrites() {
            return Ok(Outcome::Comments(passage.comments(&answer), answer));
        }
        let rewrite = passage.read(task, &answer).map_err(|_| Trouble::Unusable)?;
        let text = passage.after(&rewrite);
        Ok(Outcome::Rewrite(passage.suggestions(task, rewrite), text))
    }
}

impl Task {
    pub fn name(self) -> &'static str {
        match self {
            Task::Correct => tr("Correct grammar and spelling"),
            Task::Reformulate => tr("Reformulate"),
            Task::Develop => tr("Develop this idea"),
            Task::Translate => tr("Translate"),
            Task::Feedback => tr("Give feedback on the document"),
            Task::Change => tr("Ask for a change"),
            Task::Question => tr("Ask a question"),
        }
    }
}

impl Address {
    /// What the user has to know before using this server.
    pub fn warning(&self) -> Option<&'static str> {
        self.is_exposed()
            .then(|| tr("Not encrypted: others on the network could read the text and the key."))
    }
}

impl BadAddress {
    pub fn message(self) -> &'static str {
        match self {
            BadAddress::Unreadable => tr("A server's address starts with https:// or http://."),
            BadAddress::Credentials => tr("Leave the user name and password out of the address."),
            BadAddress::Query => tr("Leave out what follows ? or # in the address."),
        }
    }
}

/// What to say when the keyring gives the error `e`.
pub fn keyring_trouble(e: &str) -> String {
    format!(
        "{} ({e}). {} {VARIABLE}.",
        tr("The system's keyring can't be used"),
        tr("The key can also be given in the environment variable"),
    )
}

impl Trouble {
    /// Whether the settings are where to do something about it.
    pub fn is_about_settings(&self) -> bool {
        matches!(
            self,
            Trouble::Keyring(_)
                | Trouble::Server(Error::Key | Error::NotFound(_) | Error::Moved | Error::NoAnswer)
        )
    }

    pub fn message(&self, host: &str) -> String {
        let with = |text: &str, detail: &str| {
            if detail.is_empty() {
                format!("{host}: {text}.")
            } else {
                format!("{host}: {text} ({detail}).")
            }
        };
        match self {
            Trouble::Unusable => with(
                tr(
                    "the answer doesn't fit this text, so it can't be used; try again, or with less text",
                ),
                "",
            ),
            Trouble::Keyring(e) => keyring_trouble(e),
            Trouble::NoThread(e) => format!("{}: {e}", tr("Nothing was sent")),
            Trouble::Server(e) => match e {
                Error::Cancelled => tr("Cancelled.").to_owned(),
                Error::Unreachable(e) => with(tr("the server can't be reached"), e),
                Error::TimedOut => with(tr("the server didn't answer in time"), ""),
                Error::Key => with(tr("the server refuses the key, or needs one"), ""),
                Error::NotFound(e) => with(tr("no such model, or not the address of an API"), e),
                Error::Busy(e) => with(tr("too many requests, or no credit left"), e),
                Error::Moved => with(
                    tr("the server sends to another address, which Feuillet doesn't follow"),
                    "",
                ),
                Error::Refused(status, e) => {
                    with(&format!("{} {status}", tr("the server reports error")), e)
                }
                Error::Cut => with(
                    tr("the answer stops before its end, so it can't be used; try with less text"),
                    "",
                ),
                Error::NoAnswer => with(tr("this isn't an answer Feuillet can read"), ""),
            },
        }
    }
}
