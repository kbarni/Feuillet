//! The writing assistant (design §2.6, CLAUDE.md rule 22a): the window that says where the text goes and
//! shows an answer before it changes anything, the feedback on a document, which is kept nowhere, and the
//! server's settings. The request is [`feuillet_ai::Job`], on a thread of its own. Without a server, the
//! commands open its settings and send nothing.

use std::borrow::Cow;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use crossterm::event::{KeyCode, KeyEvent};
use feuillet_ai::{
    Address, Cancel, Conversation, Exchange, Job, Key, KeyStore, Outcome, Passage, Refused, Server,
    Suggestions, Task, Trouble, VARIABLE, keyring_trouble,
};
use feuillet_core::diff::Tag;
use feuillet_core::i18n::tr;
use feuillet_core::keymap::Command;
use feuillet_core::{BlockId, Document, Editor};
use feuillet_store::prefs;
use feuillet_store::session::Page as _;

use crate::app::{App, Wake};
use crate::lists::{Ask, DiffLine, Item, List, Overlay, Pick};
use crate::page::Page;

/// The assistant's keys, and what it said of the open document.
#[derive(Debug, Default)]
pub struct Assistant {
    keys: KeyStore,
    /// The key of the environment variable, used instead of the keyring's.
    environment: Option<Key>,
    /// What servers refused to be told about reasoning.
    refused: Refused,
    /// Whether the keyring has a key for the server whose origin is given.
    kept: Option<(String, KeyState)>,
    pub feedback: Option<Feedback>,
}

#[derive(Debug)]
enum KeyState {
    Looking(Receiver<Result<bool, String>>),
    Known(bool),
    Failed,
}

/// What the server said of the document. Forgotten with it.
#[derive(Debug)]
pub struct Feedback {
    said: Conversation,
    pub page: Page,
    /// The question to show first, the next time it is drawn.
    pub reveal: Option<BlockId>,
}

impl Feedback {
    pub fn title(&self) -> String {
        let all = self.said.turns.iter().all(|t| t.task == Task::Feedback);
        let title = if all {
            tr("Feedback of")
        } else {
            tr("Answers of")
        };
        format!("{title} {}", self.said.host())
    }

    /// Shows all that was said, from the last question.
    fn show(said: Conversation) -> Self {
        let last = said.turns.last().map_or(0, |t| t.blocks.len());
        let doc = Document::from_blocks(said.blocks());
        let title = doc.len().saturating_sub(last + 1);
        let title = doc.blocks().get(title).map(|b| b.id);
        let mut page = Page::new(Editor::new(doc));
        page.read_only = true;
        Self {
            reveal: title.filter(|_| said.turns.len() > 1),
            said,
            page,
        }
    }
}

/// One command, from its request to what the user does with the answer.
#[derive(Debug)]
pub struct Run {
    task: Task,
    passage: Passage,
    /// What the user asks, and what was said before.
    request: String,
    earlier: Vec<Exchange>,
    server: Server,
    cancel: Cancel,
    state: State,
    /// The button Enter presses.
    pub selected: usize,
    /// The first line shown.
    pub scroll: usize,
    /// The suggestion the arrows are on, and whether the next drawing has to show it.
    at: usize,
    pub reveal: bool,
    /// The suggestion on each line, once cut to the window's width.
    pub rows: Vec<Option<usize>>,
}

/// A line of the window, and the suggestion it belongs to.
pub type AnswerLine = (DiffLine, Option<usize>);

/// Closing the window, or the document, stops the request.
impl Drop for Run {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

#[derive(Debug)]
enum State {
    /// May the whole document be sent to this server?
    Permission,
    Waiting(Receiver<Result<Outcome, Trouble>>),
    Ready {
        suggestions: Suggestions,
        /// Those to accept: all of them, until the user says otherwise.
        on: Vec<bool>,
        /// The passage with the whole answer, in Markdown.
        text: String,
    },
    Failed(Trouble),
}

/// What a button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Close,
    Send,
    Accept,
    Copy,
    Settings,
    Again,
    /// Asks something in the user's own words.
    Ask,
    Forget,
}

pub type Buttons = Vec<(Cow<'static, str>, Choice)>;

/// The buttons under the feedback.
pub fn feedback_buttons() -> Buttons {
    vec![
        (tr("Back to the text").into(), Choice::Close),
        (tr("Copy it").into(), Choice::Copy),
        (tr("Ask something more").into(), Choice::Ask),
        (tr("New feedback").into(), Choice::Again),
        (tr("Forget it").into(), Choice::Forget),
    ]
}

/// Runs `work` on a thread of its own; its result wakes the app.
fn spawn<T: Send + 'static>(
    wake: &Wake,
    work: impl FnOnce() -> T + Send + 'static,
) -> std::io::Result<Receiver<T>> {
    let (tx, rx) = channel();
    let wake = wake.waker();
    std::thread::Builder::new()
        .name("assistant".to_owned())
        .spawn(move || {
            // Nobody listens any more after a cancellation.
            let _ = tx.send(work());
            wake();
        })?;
    Ok(rx)
}

fn plain(text: impl Into<String>) -> DiffLine {
    vec![(Tag::Same, text.into())]
}

impl Run {
    pub fn title(&self) -> String {
        format!("{} · {}", self.task.name(), self.server.address.host())
    }

    /// Said under the text.
    pub fn note(&self) -> &'static str {
        if self.several().is_some() {
            tr("↑ ↓ choose a suggestion, Space takes it or leaves it, A all or none.")
        } else if self.passage.leaves_out() {
            tr("Tables, code, formulas and pictures are not sent.")
        } else {
            ""
        }
    }

    /// Whether the passage is still in the document as it was sent.
    pub fn is_current(&self, doc: &Document) -> bool {
        self.passage.is_current(doc)
    }

    pub fn buttons(&self, current: bool) -> Buttons {
        let another = self.task.is_free();
        let name = if self.task == Task::Translate {
            tr("Another language")
        } else {
            tr("Ask differently")
        };
        let another = another.then(|| (name.into(), Choice::Ask));
        match &self.state {
            State::Permission => {
                vec![
                    (tr("Send it").into(), Choice::Send),
                    (tr("Cancel").into(), Choice::Close),
                ]
            }
            // Only Escape: Enter must not be a key the user is about to press when the answer comes.
            State::Waiting(_) => vec![],
            State::Failed(t) if t.is_about_settings() => vec![
                (tr("Close").into(), Choice::Close),
                (tr("Settings").into(), Choice::Settings),
            ],
            State::Failed(_) => {
                let close = Some((tr("Close").into(), Choice::Close));
                close.into_iter().chain(another).collect()
            }
            State::Ready { suggestions, .. } if suggestions.list.is_empty() => {
                let close = Some((tr("Close").into(), Choice::Close));
                close.into_iter().chain(another).collect()
            }
            State::Ready {
                suggestions, on, ..
            } => {
                let accept = suggestions.accept_name(on);
                let accept = current.then(|| (accept.into(), Choice::Accept));
                let others = [
                    (tr("Copy the answer").into(), Choice::Copy),
                    (tr("Reject").into(), Choice::Close),
                ];
                accept.into_iter().chain(another).chain(others).collect()
            }
        }
    }

    /// The text of the window.
    pub fn text(&self, current: bool) -> Vec<AnswerLine> {
        let State::Ready {
            suggestions, on, ..
        } = &self.state
        else {
            return self.message().into_iter().map(|l| (l, None)).collect();
        };
        if on.is_empty() {
            return self.message().into_iter().map(|l| (l, None)).collect();
        }
        let changed = (!current).then(|| {
            plain(tr(
                "This text has changed since: the answer can only be copied.",
            ))
        });
        let mut out: Vec<AnswerLine> = changed.into_iter().map(|l| (l, None)).collect();
        for (i, (s, on_it)) in suggestions.list.iter().zip(on).enumerate() {
            for (n, line) in s.lines.iter().enumerate() {
                let mut line = line.clone();
                if on.len() > 1 {
                    let here = if i == self.at { "›" } else { " " };
                    let mark = match (n, on_it) {
                        (0, true) => format!("{here} [x] "),
                        (0, false) => format!("{here} [ ] "),
                        _ => " ".repeat(6),
                    };
                    line.insert(0, (Tag::Same, mark));
                }
                out.push((line, Some(i)));
            }
        }
        out
    }

    /// What is said while there is nothing to choose.
    fn message(&self) -> Vec<DiffLine> {
        let host = self.server.address.host();
        match &self.state {
            State::Permission => [
                Some(plain(format!(
                    "{} {host}?",
                    tr("Send the text of the whole document to")
                ))),
                Some(plain(tr(
                    "Its name, its properties and the addresses of its links are not sent. You won't be asked \
again for this server.",
                ))),
                self.server.address.warning().map(plain),
            ]
            .into_iter()
            .flatten()
            .collect(),
            State::Waiting(_) => vec![
                plain(format!("{} {host}…", tr("Waiting for the answer of"))),
                plain(tr("Escape cancels.")),
            ],
            State::Failed(t) => vec![plain(t.message(&host))],
            State::Ready { .. } => vec![plain(match self.task {
                Task::Correct => tr("Nothing to correct."),
                _ => tr("No change proposed."),
            })],
        }
    }

    /// How many suggestions there are, when there is a choice.
    fn several(&self) -> Option<usize> {
        match &self.state {
            State::Ready { on, .. } if on.len() > 1 => Some(on.len()),
            _ => None,
        }
    }

    /// The suggestion the arrows are on.
    pub fn at(&self) -> Option<usize> {
        self.several().map(|_| self.at)
    }

    /// Goes to a suggestion; `take` also takes it, or leaves it.
    pub fn choose(&mut self, at: usize, take: bool) {
        let Some(n) = self.several() else {
            return;
        };
        (self.at, self.reveal) = (at.min(n - 1), true);
        if let State::Ready { on, .. } = &mut self.state
            && take
        {
            on[self.at] = !on[self.at];
        }
    }

    /// Takes all of them, or none if they all are.
    fn choose_all(&mut self) {
        if let State::Ready { on, .. } = &mut self.state {
            let all = on.iter().all(|on| *on);
            on.fill(!all);
        }
    }

    /// The keys that choose among several suggestions. Returns whether `code` is one.
    fn choice_key(&mut self, code: KeyCode) -> bool {
        let Some(at) = self.at() else {
            return false;
        };
        match code {
            KeyCode::Up => self.choose(at.saturating_sub(1), false),
            KeyCode::Down => self.choose(at + 1, false),
            KeyCode::Home => self.choose(0, false),
            KeyCode::End => self.choose(usize::MAX, false),
            KeyCode::Char(' ') => self.choose(at, true),
            KeyCode::Char('a' | 'A') => self.choose_all(),
            _ => return false,
        }
        true
    }

    fn send(
        &mut self,
        assistant: &Assistant,
        model_reasoning: bool,
        language: String,
        wake: &Wake,
    ) {
        let job = Job {
            task: self.task,
            passage: self.passage.clone(),
            request: self.request.clone(),
            earlier: self.earlier.clone(),
            language,
            server: self.server.clone(),
            keys: assistant.keys.clone(),
            environment: assistant.environment.clone(),
            reasoning: (!model_reasoning).then(|| assistant.refused.clone()),
            cancel: self.cancel.clone(),
        };
        self.selected = 0;
        self.state = match spawn(wake, move || job.run()) {
            Ok(rx) => State::Waiting(rx),
            Err(e) => State::Failed(Trouble::NoThread(e.to_string())),
        };
    }

    /// What came, if anything did.
    fn poll(&mut self) -> Option<Result<Outcome, Trouble>> {
        let State::Waiting(rx) = &self.state else {
            return None;
        };
        match rx.try_recv() {
            Ok(came) => Some(came),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(Trouble::Unusable)),
        }
    }
}

impl App {
    /// Where the assistant's keys are; without this there are none (tests).
    pub fn set_assistant_keys(&mut self, keys: KeyStore, environment: Option<Key>) {
        self.assistant.keys = keys;
        self.assistant.environment = environment;
    }

    // ---- the commands ---------------------------------------------------------------------------------

    pub(crate) fn run_assistant(&mut self, cmd: Command) {
        let task = match cmd {
            Command::AssistantCorrect => Task::Correct,
            Command::AssistantReformulate => Task::Reformulate,
            Command::AssistantDevelop => Task::Develop,
            Command::AssistantTranslate => Task::Translate,
            Command::AssistantFeedback => Task::Feedback,
            Command::AssistantChange => Task::Change,
            Command::AssistantQuestion => Task::Question,
            _ => return,
        };
        let said = self.assistant.feedback.as_ref();
        if task.is_free() {
            self.ask_request(task, "");
        } else if task == Task::Feedback && said.is_some_and(|f| f.said.has_feedback()) {
            // Back to what was said; it has a button to ask again.
            self.overlay = Some(Overlay::Feedback(0));
        } else {
            self.start_assistant(task, "");
        }
    }

    /// Asks the user what they want, once there is a server and a text.
    fn ask_request(&mut self, task: Task, request: &str) {
        let settings = &self.settings.assistant;
        let Some(server) = Server::new(&settings.address, &settings.model) else {
            self.open_assistant_settings();
            return;
        };
        let Some(passage) = self.passage_for(task) else {
            self.say(tr("There is no text here for the assistant to work on."));
            return;
        };
        let about = match (task, passage.is_document()) {
            (Task::Question, true) => tr("About the whole document. What do you want to know?"),
            (Task::Question, false) => tr("About the selected text. What do you want to know?"),
            (Task::Translate, _) => tr("Translate this text to which language?"),
            _ if passage.text().is_empty() => tr("What should be written here?"),
            _ => tr("What should be changed in this text?"),
        };
        let hint = format!("{about} {} {}.", tr("Sent to"), server.address.host());
        self.ask(task.name(), request, &hint, Ask::AssistantRequest(task));
    }

    /// What was typed for a free task.
    pub(crate) fn send_request(&mut self, task: Task, text: &str) -> Result<(), String> {
        if text.trim().is_empty() {
            let missing = if task == Task::Translate {
                tr("Type the name of a language.")
            } else {
                tr("Type what you want to ask.")
            };
            return Err(missing.to_owned());
        }
        self.start_assistant(task, text.trim());
        Ok(())
    }

    fn passage_for(&self, task: Task) -> Option<Passage> {
        let ed = &self.page.editor;
        let (doc, sel) = (ed.doc(), ed.selection());
        match task {
            Task::Feedback => Passage::document(doc),
            Task::Question => match &self.assistant.feedback {
                // What follows an answer is about the same text, unless another one is selected.
                Some(f) if sel.is_caret() => f.said.next_about(doc),
                _ => Conversation::about(doc, sel),
            },
            Task::Change => Passage::to_change(doc, sel),
            _ => Passage::new(doc, sel),
        }
    }

    fn start_assistant(&mut self, task: Task, request: &str) {
        let settings = &self.settings.assistant;
        let Some(server) = Server::new(&settings.address, &settings.model) else {
            self.open_assistant_settings();
            return;
        };
        let Some(passage) = self.passage_for(task) else {
            self.say(tr("There is no text here for the assistant to work on."));
            return;
        };
        let agreed = settings.whole_documents == server.address.origin();
        let ask = passage.is_whole_document() && !agreed;
        self.page.popup = None;
        let said = self.assistant.feedback.as_ref();
        let earlier = said.filter(|_| task == Task::Question);
        let earlier = earlier.map(|f| f.said.earlier(&server, &passage));
        let mut run = Run {
            task,
            passage,
            request: request.to_owned(),
            earlier: earlier.unwrap_or_default(),
            server,
            cancel: Cancel::default(),
            state: State::Permission,
            // "Cancel": the key that ran the command must not send a document by being pressed twice.
            selected: 1,
            scroll: 0,
            at: 0,
            reveal: false,
            rows: Vec::new(),
        };
        if !ask {
            run.send(
                &self.assistant,
                self.settings.assistant.model_reasoning,
                self.document_language(),
                &self.wake,
            );
        }
        self.overlay = Some(Overlay::Assistant(Box::new(run)));
    }

    /// Takes in what came from the threads. Returns whether something did.
    pub(crate) fn update_assistant(&mut self) -> bool {
        let looked = self.update_key();
        let Some(Overlay::Assistant(run)) = &mut self.overlay else {
            return looked;
        };
        let Some(came) = run.poll() else {
            return looked;
        };
        run.state = match came {
            Ok(Outcome::Comments(blocks, answer)) => {
                let said = self.assistant.feedback.take().map(|f| f.said);
                let mut said = said.unwrap_or_else(|| Conversation::new(&run.server));
                let request = &run.request;
                said.add(&run.server, run.task, &run.passage, request, answer, blocks);
                self.assistant.feedback = Some(Feedback::show(said));
                self.overlay = Some(Overlay::Feedback(0));
                return true;
            }
            Ok(Outcome::Rewrite(suggestions, text)) => State::Ready {
                on: vec![true; suggestions.list.len()],
                suggestions,
                text,
            },
            Err(t) => State::Failed(t),
        };
        true
    }

    // ---- the windows ----------------------------------------------------------------------------------

    /// The buttons of the open window, and the one selected.
    fn assistant_buttons(&mut self) -> Option<(Buttons, &mut usize)> {
        match &mut self.overlay {
            Some(Overlay::Assistant(run)) => {
                let current = run.is_current(self.page.editor.doc());
                Some((run.buttons(current), &mut run.selected))
            }
            Some(Overlay::Feedback(selected)) => Some((feedback_buttons(), selected)),
            _ => None,
        }
    }

    /// Keys while one of the assistant's windows is open. Returns whether one is.
    pub(crate) fn assistant_key(&mut self, k: &KeyEvent, now: f64) -> bool {
        if let Some(Overlay::Assistant(run)) = &mut self.overlay
            && run.choice_key(k.code)
        {
            return true;
        }
        let Some((buttons, selected)) = self.assistant_buttons() else {
            return false;
        };
        let n = buttons.len();
        match k.code {
            KeyCode::Esc => {
                self.overlay = None;
                self.say_kept();
            }
            KeyCode::Left | KeyCode::BackTab if n > 0 => *selected = (*selected + n - 1) % n,
            KeyCode::Right | KeyCode::Tab if n > 0 => *selected = (*selected + 1) % n,
            KeyCode::Enter => {
                let i = *selected;
                self.press_assistant(i, now);
            }
            KeyCode::Up => self.scroll_assistant(-1),
            KeyCode::Down => self.scroll_assistant(1),
            KeyCode::PageUp => self.scroll_assistant(-10),
            KeyCode::PageDown => self.scroll_assistant(10),
            KeyCode::Home => self.scroll_assistant(isize::MIN),
            KeyCode::End => self.scroll_assistant(isize::MAX),
            _ => {}
        }
        true
    }

    /// Scrolls the text of the open window; drawing it knows where it ends.
    pub(crate) fn scroll_assistant(&mut self, by: isize) {
        match (&mut self.overlay, &mut self.assistant.feedback) {
            (Some(Overlay::Assistant(run)), _) => {
                run.scroll = run.scroll.saturating_add_signed(by);
            }
            (Some(Overlay::Feedback(_)), Some(f)) => f.page.scroll_by(by),
            _ => {}
        }
    }

    /// The feedback stays when its window closes: say how to come back to it.
    fn say_kept(&mut self) {
        if self.assistant.feedback.is_some() && self.overlay.is_none() {
            self.say(tr(
                "The feedback is there until you close the document: the same command shows it again.",
            ));
        }
    }

    pub(crate) fn press_assistant(&mut self, button: usize, now: f64) {
        let Some((buttons, _)) = self.assistant_buttons() else {
            return;
        };
        let Some(&(_, choice)) = buttons.get(button) else {
            return;
        };
        match self.overlay.take() {
            Some(Overlay::Assistant(run)) => self.finish_run(run, choice, now),
            Some(Overlay::Feedback(_)) => match choice {
                Choice::Copy => {
                    if let Some(f) = &self.assistant.feedback {
                        let text = f.said.markdown();
                        self.clipboard.copy(text.trim_end().to_owned());
                        self.say(tr("Copied."));
                    }
                    self.overlay = Some(Overlay::Feedback(button));
                }
                Choice::Again => self.start_assistant(Task::Feedback, ""),
                Choice::Ask => self.ask_request(Task::Question, ""),
                Choice::Forget => self.assistant.feedback = None,
                _ => self.say_kept(),
            },
            other => self.overlay = other,
        }
    }

    fn finish_run(&mut self, mut run: Box<Run>, choice: Choice, now: f64) {
        match (choice, &run.state) {
            (Choice::Send, _) => {
                self.settings.assistant.whole_documents = run.server.address.origin();
                self.keep_settings();
                run.send(
                    &self.assistant,
                    self.settings.assistant.model_reasoning,
                    self.document_language(),
                    &self.wake,
                );
                self.overlay = Some(Overlay::Assistant(run));
            }
            (Choice::Accept, State::Ready { on, .. }) if !on.contains(&true) => {
                self.say(tr("No suggestion is selected: Space selects one."));
                self.overlay = Some(Overlay::Assistant(run));
            }
            (
                Choice::Accept,
                State::Ready {
                    suggestions, on, ..
                },
            ) => {
                let doc = self.page.editor.doc();
                if let Some(blocks) = run.passage.applied(doc, &suggestions.chosen(on)) {
                    let properties = doc.front_matter.clone();
                    self.page.replace_document(blocks, properties, now);
                    self.page.after_edit();
                }
            }
            (Choice::Copy, State::Ready { text, .. }) => {
                self.clipboard.copy(text.trim_end().to_owned());
                self.say(tr("Copied."));
            }
            (Choice::Settings, _) => self.open_assistant_settings(),
            (Choice::Ask, _) => self.ask_request(run.task, &run.request),
            _ => {}
        }
    }

    // ---- the settings ---------------------------------------------------------------------------------

    pub(crate) fn open_assistant_settings(&mut self) {
        self.look_for_key();
        self.open_list(tr("Writing assistant"), false, List::Assistant);
    }

    /// The server's host, for the list of settings.
    pub(crate) fn assistant_host(&self) -> String {
        let s = &self.settings.assistant;
        Server::new(&s.address, &s.model).map_or_else(|| tr("off").to_owned(), |s| s.address.host())
    }

    /// The rows of the assistant's settings, and what is said under them.
    pub(crate) fn assistant_items(&self) -> (Vec<Item>, String) {
        let s = &self.settings.assistant;
        let ask = |ask: Ask, text: &str| Pick::Ask(Box::new((ask, text.to_owned())));
        let mut items = vec![
            Item::new(
                tr("Server address"),
                s.address.clone(),
                ask(Ask::AssistantServer, &s.address),
            ),
            Item::new(
                tr("Model"),
                s.model.clone(),
                ask(Ask::AssistantModel, &s.model),
            ),
        ];
        if let Ok(address) = Address::parse(&s.address) {
            let origin = address.origin();
            let state = self.assistant.kept.as_ref();
            let state = state.filter(|(o, _)| *o == origin).map(|(_, s)| s);
            items.push(if self.assistant.environment.is_some() {
                let from = format!("{} {VARIABLE}", tr("read from the variable"));
                Item::new(tr("Key"), from, Pick::Nothing)
            } else {
                let kept = match state {
                    Some(KeyState::Known(true)) => tr("in the system's keyring"),
                    Some(KeyState::Looking(_)) => tr("looking in the system's keyring…"),
                    Some(KeyState::Failed) => tr("the system's keyring can't be used"),
                    Some(KeyState::Known(false)) | None => tr("none"),
                };
                let name = tr("API key (optional)");
                Item::new(name, kept, ask(Ask::AssistantKey, ""))
            });
        }
        if s.address.is_empty() && self.assistant.environment.is_none() {
            let first = tr("give the server's address first");
            items.push(Item::new(tr("API key (optional)"), first, Pick::Nothing));
        }
        if !s.address.is_empty() {
            let reasoning = if s.model_reasoning {
                tr("the model's default")
            } else {
                tr("automatic: none or little for quick tasks")
            };
            items.push(Item::new(tr("Reasoning"), reasoning, Pick::Reasoning));
            let forget = tr("Forget this server and its key");
            items.push(Item::new(forget, "", Pick::ForgetServer));
        }
        let note = tr("Off without a server. Only the text a command works on is sent.");
        let warning = Address::parse(&s.address).ok().and_then(|a| a.warning());
        (items, warning.unwrap_or(note).to_owned())
    }

    /// What was typed for one of the rows.
    pub(crate) fn set_assistant(&mut self, ask: &Ask, text: &str) -> Result<(), String> {
        let text = text.trim();
        match ask {
            Ask::AssistantServer => {
                // A refused address is not kept: it may hold a password.
                if !text.is_empty() {
                    Address::parse(text).map_err(|e| e.message().to_owned())?;
                }
                text.clone_into(&mut self.settings.assistant.address);
                self.keep_settings();
            }
            Ask::AssistantModel => {
                text.clone_into(&mut self.settings.assistant.model);
                self.keep_settings();
            }
            _ => {
                let key = Key::new(text).ok_or_else(|| {
                    tr("A key is letters, digits and signs, without spaces.").to_owned()
                })?;
                if let Ok(address) = Address::parse(&self.settings.assistant.address) {
                    self.in_keyring(&address, move |keys, a| {
                        keys.set(a, Some(&key)).map(|()| true)
                    });
                }
            }
        }
        self.open_assistant_settings();
        self.select(|p| matches!(p, Pick::Ask(a) if a.0 == *ask));
        Ok(())
    }

    pub(crate) fn switch_reasoning(&mut self) {
        let own = &mut self.settings.assistant.model_reasoning;
        *own = !*own;
        self.keep_settings();
        self.open_assistant_settings();
        self.select(|p| *p == Pick::Reasoning);
    }

    pub(crate) fn forget_server(&mut self) {
        if let Ok(address) = Address::parse(&self.settings.assistant.address) {
            self.in_keyring(&address, |keys, a| keys.set(a, None).map(|()| false));
        }
        self.settings.assistant = prefs::Assistant::default();
        self.keep_settings();
        self.open_assistant_settings();
    }

    /// Looks whether the server has a key, once for each server: the keyring may ask the user to unlock it.
    fn look_for_key(&mut self) {
        let Ok(address) = Address::parse(&self.settings.assistant.address) else {
            return;
        };
        let origin = address.origin();
        let known = self.assistant.kept.as_ref().is_some_and(|k| k.0 == origin);
        if !known && self.assistant.environment.is_none() {
            self.in_keyring(&address, |keys, a| keys.get(a).map(|k| k.is_some()));
        }
    }

    /// Works with the keyring on a thread. The result is whether it holds a key for this server then.
    fn in_keyring(
        &mut self,
        address: &Address,
        work: impl FnOnce(&KeyStore, &Address) -> Result<bool, String> + Send + 'static,
    ) {
        let (keys, address) = (self.assistant.keys.clone(), address.clone());
        let origin = address.origin();
        let state = match spawn(&self.wake, move || work(&keys, &address)) {
            Ok(rx) => KeyState::Looking(rx),
            Err(e) => {
                self.say(keyring_trouble(&e.to_string()));
                KeyState::Failed
            }
        };
        self.assistant.kept = Some((origin, state));
    }

    fn update_key(&mut self) -> bool {
        let Some((_, state)) = &mut self.assistant.kept else {
            return false;
        };
        let KeyState::Looking(rx) = state else {
            return false;
        };
        let error = match rx.try_recv() {
            Ok(Ok(there)) => {
                *state = KeyState::Known(there);
                None
            }
            Ok(Err(e)) => Some(e),
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Some(String::new()),
        };
        if let Some(e) = error {
            *state = KeyState::Failed;
            self.say(keyring_trouble(&e));
        }
        if matches!(&self.overlay, Some(Overlay::List(c)) if matches!(c.list, List::Assistant)) {
            self.fill_list();
        }
        true
    }
}
