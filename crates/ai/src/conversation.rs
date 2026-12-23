//! What the user asked about a document and what was answered: kept in memory only, and sent again with the
//! next question, so that it can follow from the last answer.

use feuillet_core::{BlockKind, Document, NewBlock, Selection};

use crate::passage::{CLOSE, OPEN, Passage};
use crate::server::Server;
use crate::task::Task;

/// A question and its answer, as they were sent and received.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exchange {
    pub question: String,
    pub answer: String,
}

#[derive(Clone, Debug)]
pub struct Turn {
    pub task: Task,
    pub exchange: Exchange,
    /// The answer, to show.
    pub blocks: Vec<NewBlock>,
}

#[derive(Clone, Debug)]
pub struct Conversation {
    /// The server that answered last: what it was told is told to no other.
    server: Server,
    /// What the last question was about, when it was a part of the document.
    selected: Option<Passage>,
    /// The text that was sent with it.
    text: String,
    pub turns: Vec<Turn>,
}

impl Conversation {
    pub fn new(server: &Server) -> Self {
        Self {
            server: server.clone(),
            selected: None,
            text: String::new(),
            turns: Vec::new(),
        }
    }

    /// What a question is about: the selected text, or the whole document.
    pub fn about(doc: &Document, sel: Selection) -> Option<Passage> {
        if sel.is_caret() {
            Passage::document(doc)
        } else {
            Passage::new(doc, sel)
        }
    }

    /// What a question that follows is about: the same as the last one.
    pub fn next_about(&self, doc: &Document) -> Option<Passage> {
        self.selected.clone().or_else(|| Passage::document(doc))
    }

    /// What to send with a question about `passage`.
    pub fn earlier(&self, server: &Server, passage: &Passage) -> Vec<Exchange> {
        if server.address.origin() != self.server.address.origin() {
            return Vec::new();
        }
        let same = passage.text() == self.text;
        let said = self.turns.iter().map(|t| t.exchange.clone());
        said.map(|mut e| {
            if !same {
                // The numbers stand for something else now.
                e.answer = without_numbers(&e.answer);
            }
            e
        })
        .collect()
    }

    pub fn add(
        &mut self,
        server: &Server,
        task: Task,
        passage: &Passage,
        request: &str,
        answer: String,
        blocks: Vec<NewBlock>,
    ) {
        if server.address.origin() != self.server.address.origin() {
            // What another server said is not sent to this one, so the answers don't follow from it.
            self.turns.clear();
        } else if passage.text() != self.text {
            for t in &mut self.turns {
                t.exchange.answer = without_numbers(&t.exchange.answer);
            }
        }
        self.server = server.clone();
        self.selected = (task == Task::Question && !passage.is_document()).then(|| passage.clone());
        passage.text().clone_into(&mut self.text);
        let question = match task {
            Task::Feedback => "Give me your feedback on this document.",
            _ => request,
        };
        self.turns.push(Turn {
            task,
            exchange: Exchange {
                question: question.to_owned(),
                answer,
            },
            blocks,
        });
    }

    pub fn host(&self) -> String {
        self.server.address.host()
    }

    pub fn has_feedback(&self) -> bool {
        self.turns.iter().any(|t| t.task == Task::Feedback)
    }

    /// All of it in Markdown, to copy.
    pub fn markdown(&self) -> String {
        feuillet_md::write_blocks(None, &self.blocks())
    }

    /// Everything said, each question as a title over its answer.
    pub fn blocks(&self) -> Vec<NewBlock> {
        let mut out = Vec::new();
        for t in &self.turns {
            if self.turns.len() > 1 || t.task == Task::Question {
                out.push(NewBlock::new(BlockKind::Heading(3), t.title()));
            }
            out.extend(t.blocks.iter().cloned());
        }
        out
    }
}

impl Turn {
    /// What was asked, on one line.
    pub fn title(&self) -> String {
        match self.task {
            Task::Question => {
                let words: Vec<&str> = self.exchange.question.split_whitespace().collect();
                words.join(" ")
            }
            t => t.name().to_owned(),
        }
    }
}

fn without_numbers(text: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in text.chars() {
        match c {
            OPEN => {
                inside = true;
                out.push('…');
            }
            CLOSE => inside = false,
            c if inside && c.is_ascii_digit() => {}
            c => {
                inside = false;
                out.push(c);
            }
        }
    }
    out
}
