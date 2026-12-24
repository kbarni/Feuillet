//! The writing assistant on the app's side (design §2.6, CLAUDE.md rule 22a): its server in the settings,
//! the window that says where the text goes and shows an answer before it changes anything, and the panel
//! with the feedback on a document, which is kept nowhere. The
//! request itself is [`feuillet_ai`]'s, on a thread of its own. Without a server, its commands open the
//! settings and send nothing.

use std::collections::HashSet;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use egui::{Align2, Button, Context, Id, Key as KeyName, Modifiers, RichText, Role, TextEdit, Ui};
use egui::{EventFilter, KeyboardShortcut, Label, Panel, Vec2, WidgetInfo, text::LayoutJob};
use feuillet_ai::{
    Address, Cancel, Conversation, Exchange, Job, Key, KeyStore, Passage, Refused, Server,
    Suggestions, Task, Trouble, VARIABLE, keyring_trouble,
};
use feuillet_core::{BlockKind, Mark, NewBlock, diff::Tag, text::byte_of};
use feuillet_store::prefs;
use feuillet_store::session::Page as _;

use crate::app::App;
use crate::commands::Command;
use crate::history::{Line, legend, show_lines};
use crate::i18n::{mark, tr};
use crate::theme::{self, Tokens};

const WIDTH: f32 = 560.0;
/// Suggestions drawn; more on request.
const PAGE: usize = 200;

/// The commands of the toolbar's menu, with their short names.
pub(crate) const ON_SELECTION: [(Command, &str); 6] = [
    (
        Command::AssistantCorrect,
        mark("Correct grammar and spelling"),
    ),
    (Command::AssistantReformulate, mark("Reformulate")),
    (Command::AssistantDevelop, mark("Develop this idea")),
    (Command::AssistantTranslate, mark("Translate…")),
    (Command::AssistantChange, mark("Ask for a change…")),
    (Command::AssistantQuestion, mark("Ask a question…")),
];

/// The assistant at work on one document. It is the page's, so it stops when another document opens.
#[derive(Debug, Default)]
pub(crate) struct Assist {
    /// A server is set up: the toolbar shows the commands.
    pub available: bool,
    asked: Option<Task>,
    run: Option<Run>,
    feedback: Option<Feedback>,
}

impl Assist {
    pub fn ask(&mut self, cmd: Command) {
        self.asked = match cmd {
            Command::AssistantCorrect => Some(Task::Correct),
            Command::AssistantReformulate => Some(Task::Reformulate),
            Command::AssistantDevelop => Some(Task::Develop),
            Command::AssistantTranslate => Some(Task::Translate),
            Command::AssistantFeedback => Some(Task::Feedback),
            Command::AssistantChange => Some(Task::Change),
            Command::AssistantQuestion => Some(Task::Question),
            _ => return,
        };
    }
}

/// What the server said of the document, shown beside it. Closing the panel or the document forgets it.
#[derive(Debug)]
struct Feedback {
    said: Conversation,
    /// The revision of the document the last feedback is about.
    revision: Option<u64>,
    /// The question being typed.
    question: String,
    /// The next frame shows the last answer.
    reveal: bool,
    /// The next frame gives the keyboard focus to the panel.
    focus: bool,
    focused: bool,
}

#[derive(Debug)]
struct Comments {
    blocks: Vec<NewBlock>,
    /// As it came, for the questions that follow.
    answer: String,
}

/// One command, from its request to what the user does with the answer.
#[derive(Debug)]
struct Run {
    task: Task,
    passage: Passage,
    /// What the user asks, for the tasks that are free.
    request: String,
    /// What was said before.
    earlier: Vec<Exchange>,
    /// The document's revision when it was asked.
    revision: u64,
    server: Server,
    cancel: Cancel,
    state: State,
    /// The next frame gives the keyboard focus to the window's first button.
    focus: bool,
    /// The window had the keyboard focus.
    focused: bool,
}

/// Closing the window, or the document, stops the request.
impl Drop for Run {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

#[derive(Debug)]
enum State {
    /// The user writes what they want.
    Asking,
    /// May the whole document be sent to this server?
    Permission,
    Waiting(Receiver<Result<Outcome, Trouble>>),
    Ready {
        answer: Answer,
        /// How many suggestions are drawn.
        limit: usize,
    },
    /// Goes to the panel; the window closes.
    Comments(Comments),
    Failed(Trouble),
}

/// What a request gives.
#[derive(Debug)]
enum Outcome {
    Rewrite(Answer),
    Comments(Comments),
}

#[derive(Debug)]
struct Answer {
    suggestions: Suggestions,
    /// What each one changes, and what a screen reader says of it.
    lines: Vec<(Vec<Line>, String)>,
    /// Those to accept: all of them, until the user says otherwise.
    on: Vec<bool>,
    /// The passage with the whole answer, in Markdown.
    text: String,
}

/// What the user chose in the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Close,
    Send,
    Accept,
    Copy,
    Settings,
    /// What was typed is what to ask.
    Ask,
    /// Back to the request, to ask for something else.
    Another,
}

/// The assistant's server and key.
#[derive(Debug, Default)]
pub(crate) struct Assistant {
    keys: KeyStore,
    /// The key of the environment variable, used instead of the keyring's.
    environment: Option<Key>,
    /// What servers refused to be told about reasoning.
    refused: Refused,
    /// What is being typed in the settings, while they are open.
    draft: Option<Draft>,
}

#[derive(Debug)]
struct Draft {
    address: String,
    model: String,
    key: Secret,
    /// Whether the keyring has a key for the server whose origin is given.
    kept: Option<(String, KeyState)>,
}

/// A key being typed.
#[derive(Default)]
struct Secret(String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(…)")
    }
}

#[derive(Debug)]
enum KeyState {
    Looking(Receiver<Result<bool, String>>),
    Known(bool),
    Failed(String),
}

impl Assistant {
    /// The settings of the server. Nothing is sent from here.
    pub(crate) fn settings(&mut self, ui: &mut Ui, values: &mut prefs::Assistant, focus: bool) {
        ui.label(tr(
            "Off until you give a server here. When you run one of the assistant's commands, the text it \
works on is sent to this server, and nothing else of your documents: not their names, their properties or the addresses of their links.",
        ));
        ui.add_space(8.0);
        let environment = self.environment.is_some();
        let keys = self.keys.clone();
        let draft = self.draft.get_or_insert_with(|| Draft {
            address: values.address.clone(),
            model: values.model.clone(),
            key: Secret::default(),
            kept: None,
        });
        let field = |ui: &mut Ui, name: &str, text: &mut String, hint: &str| {
            let label = ui.strong(name);
            ui.add(
                TextEdit::singleline(text)
                    .hint_text(hint)
                    .desired_width(320.0),
            )
            .labelled_by(label.id)
        };
        let r = field(
            ui,
            tr("Server address"),
            &mut draft.address,
            "http://localhost:11434/v1",
        );
        if focus {
            r.request_focus();
        }
        let typing = r.has_focus();
        let mut done = r.lost_focus();
        let address = Address::parse(&draft.address);
        match &address {
            Err(e) if !draft.address.trim().is_empty() => {
                ui.colored_label(ui.visuals().error_fg_color, e.message());
            }
            _ => {
                let help =
                    tr("Any server with an OpenAI-compatible API, on this computer or online.");
                ui.label(RichText::new(help).small());
                if let Some(w) = address.as_ref().ok().and_then(Address::warning) {
                    ui.colored_label(ui.visuals().warn_fg_color, w);
                }
            }
        }
        ui.add_space(4.0);
        done |= field(
            ui,
            tr("Model"),
            &mut draft.model,
            tr("Its name on the server"),
        )
        .lost_focus();
        ui.add_space(4.0);
        if done {
            draft.commit(values);
        }
        if address.is_err() && !environment {
            ui.strong(tr("API key (optional)"));
            ui.label(tr(
                "Give the server's address first: a key is kept for one server.",
            ));
        }
        if let Ok(address) = &address {
            if environment {
                ui.label(format!(
                    "{} {VARIABLE}.",
                    tr("The key is read from the variable")
                ));
            } else {
                draft.key_settings(ui, &keys, address, typing);
            }
        }
        if !values.address.is_empty() {
            ui.add_space(4.0);
            ui.strong(tr("Reasoning"));
            let own = &mut values.model_reasoning;
            ui.radio_value(own, false, tr("Automatic: none or little for quick tasks"));
            ui.radio_value(own, true, tr("The model's default"));
            ui.add_space(8.0);
            if ui.button(tr("Forget this server and its key")).clicked() {
                if let Ok(address) = Address::parse(&values.address) {
                    let ctx = ui.ctx().clone();
                    let looking =
                        in_background(&ctx, move || keys.set(&address, None).map(|()| false));
                    draft.kept = Some((String::new(), looking));
                }
                *values = prefs::Assistant::default();
                draft.address.clear();
                draft.model.clear();
                draft.key.0.clear();
            }
            if let Some((_, KeyState::Failed(e))) = &draft.kept
                && draft.address.is_empty()
            {
                ui.colored_label(ui.visuals().error_fg_color, keyring_trouble(e));
            }
        }
    }

    /// Takes in what was typed when the settings close.
    pub(crate) fn settings_closed(&mut self, values: &mut prefs::Assistant) {
        if let Some(draft) = self.draft.take() {
            draft.commit(values);
        }
    }
}

impl Draft {
    /// Keeps the server once its address is one that is accepted: a refused one may hold a password.
    fn commit(&self, values: &mut prefs::Assistant) {
        let address = self.address.trim();
        if address.is_empty() || Address::parse(address).is_ok() {
            address.clone_into(&mut values.address);
            self.model.trim().clone_into(&mut values.model);
        }
    }

    fn key_settings(&mut self, ui: &mut Ui, keys: &KeyStore, address: &Address, typing: bool) {
        let ctx = ui.ctx().clone();
        let label = ui.strong(tr("API key (optional)"));
        let mut keep = false;
        ui.horizontal(|ui| {
            let r = ui
                .add(
                    TextEdit::singleline(&mut self.key.0)
                        .password(true)
                        .desired_width(200.0),
                )
                .labelled_by(label.id);
            keep = r.lost_focus() && ui.input(|i| i.key_pressed(KeyName::Enter));
            let ready = Key::new(&self.key.0).is_some();
            keep |= ui
                .add_enabled(ready, Button::new(tr("Keep the key")))
                .clicked();
        });
        if keep && let Some(key) = Key::new(&self.key.0) {
            self.key.0.clear();
            let (keys, address) = (keys.clone(), address.clone());
            let origin = address.origin();
            let looking =
                in_background(&ctx, move || keys.set(&address, Some(&key)).map(|()| true));
            self.kept = Some((origin, looking));
        }
        // Looked up once the address is typed: the keyring may ask the user to unlock it.
        let origin = address.origin();
        if self.kept.as_ref().is_none_or(|(o, _)| *o != origin) && !typing {
            let (keys, address) = (keys.clone(), address.clone());
            let looking = in_background(&ctx, move || keys.get(&address).map(|k| k.is_some()));
            self.kept = Some((origin.clone(), looking));
        }
        let Some((_, state)) = self.kept.as_mut().filter(|(o, _)| *o == origin) else {
            // Its line stays: what is below mustn't move away under a click that ends the typing.
            ui.label("");
            return;
        };
        state.poll();
        let host = address.host();
        match state {
            KeyState::Looking(_) => {
                ui.label(tr("Looking in the system's keyring…"));
            }
            KeyState::Known(true) => {
                ui.label(format!(
                    "{} {host}.",
                    tr("The system's keyring holds a key for")
                ));
            }
            KeyState::Known(false) => {
                ui.label(format!("{} {host}.", tr("No key is kept for")));
            }
            KeyState::Failed(e) => {
                ui.colored_label(ui.visuals().error_fg_color, keyring_trouble(e));
            }
        }
    }
}

impl KeyState {
    fn poll(&mut self) {
        if let KeyState::Looking(rx) = self {
            *self = match rx.try_recv() {
                Ok(Ok(there)) => KeyState::Known(there),
                Ok(Err(e)) => KeyState::Failed(e),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => KeyState::Failed(String::new()),
            };
        }
    }
}

fn in_background(
    ctx: &Context,
    work: impl FnOnce() -> Result<bool, String> + Send + 'static,
) -> KeyState {
    match spawn(ctx, work) {
        Ok(rx) => KeyState::Looking(rx),
        Err(e) => KeyState::Failed(e.to_string()),
    }
}

/// Runs `work` on a thread of its own and shows its result when it comes.
fn spawn<T: Send + 'static>(
    ctx: &Context,
    work: impl FnOnce() -> T + Send + 'static,
) -> std::io::Result<Receiver<T>> {
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    std::thread::Builder::new()
        .name("assistant".to_owned())
        .spawn(move || {
            // Nobody listens any more after a cancellation.
            let _ = tx.send(work());
            ctx.request_repaint();
        })?;
    Ok(rx)
}

impl Run {
    /// Sends the passage.
    fn start(
        &mut self,
        ctx: &Context,
        assistant: &Assistant,
        model_reasoning: bool,
        language: String,
    ) {
        let job = Job {
            task: self.task,
            passage: self.passage.clone(),
            request: self.request.trim().to_owned(),
            earlier: self.earlier.clone(),
            language,
            server: self.server.clone(),
            keys: assistant.keys.clone(),
            environment: assistant.environment.clone(),
            reasoning: (!model_reasoning).then(|| assistant.refused.clone()),
            cancel: self.cancel.clone(),
        };
        let work = move || {
            Ok(match job.run()? {
                feuillet_ai::Outcome::Comments(blocks, answer) => {
                    Outcome::Comments(Comments { blocks, answer })
                }
                feuillet_ai::Outcome::Rewrite(suggestions, text) => {
                    Outcome::Rewrite(Answer::new(suggestions, text))
                }
            })
        };
        self.state = match spawn(ctx, work) {
            Ok(rx) => State::Waiting(rx),
            Err(e) => State::Failed(Trouble::NoThread(e.to_string())),
        };
        self.focus = true;
    }

    fn poll(&mut self) {
        if let State::Waiting(rx) = &self.state {
            self.state = match rx.try_recv() {
                Ok(Ok(Outcome::Comments(c))) => State::Comments(c),
                Ok(Ok(Outcome::Rewrite(answer))) => State::Ready {
                    answer,
                    limit: PAGE,
                },
                Ok(Err(t)) => State::Failed(t),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => State::Failed(Trouble::Unusable),
            };
            // Not when the user went on writing: Enter would accept what they haven't read.
            self.focus = self.focused;
        }
    }

    /// The window's content.
    fn show(&mut self, ui: &mut Ui, tokens: &Tokens, current: bool) -> Option<Choice> {
        let host = self.server.address.host();
        let mut choice = None;
        let accept;
        let mut buttons: Vec<(&str, Choice)> = Vec::new();
        let left_out = self.passage.leaves_out();
        let another = match self.task {
            Task::Change => Some(tr("Ask differently")),
            Task::Translate => Some(tr("Another language")),
            _ => None,
        };
        let (mut asking, mut ready) = (false, true);
        // The keyboard is on a suggestion; at least one is to be accepted.
        let (mut focused, mut chosen) = (false, true);
        match &mut self.state {
            State::Asking => {
                let about = match (self.task, self.passage.is_document()) {
                    (Task::Question, true) => {
                        tr("About the whole document. What do you want to know?")
                    }
                    (Task::Question, false) => {
                        tr("About the selected text. What do you want to know?")
                    }
                    (Task::Translate, _) => tr("Translate this text to which language?"),
                    _ if self.passage.text().is_empty() => tr("What should be written here?"),
                    _ => tr("What should be changed in this text?"),
                };
                let label = ui.label(about);
                let r = ui
                    .add(
                        TextEdit::multiline(&mut self.request)
                            .desired_rows(2)
                            .desired_width(WIDTH - 16.0)
                            .return_key(KeyboardShortcut::new(Modifiers::SHIFT, KeyName::Enter)),
                    )
                    .labelled_by(label.id);
                if std::mem::take(&mut self.focus) {
                    r.request_focus();
                }
                asking = r.has_focus();
                ready = !self.request.trim().is_empty();
                if asking
                    && ready
                    && ui.input_mut(|i| i.consume_key(Modifiers::NONE, KeyName::Enter))
                {
                    choice = Some(Choice::Ask);
                }
                let to = format!("{} {host}. {}", tr("Sent to"), tr("Shift+Enter: new line."));
                ui.label(RichText::new(to).small());
                let ask = if self.task == Task::Translate {
                    tr("Translate")
                } else {
                    tr("Ask")
                };
                buttons = vec![(ask, Choice::Ask), (tr("Cancel"), Choice::Close)];
            }
            State::Permission => {
                ui.label(format!(
                    "{} {host}?",
                    tr("Send the text of the whole document to")
                ));
                ui.label(tr(
                    "Its name, its properties and the addresses of its links are not sent. You won't be asked \
again for this server.",
                ));
                if let Some(w) = self.server.address.warning() {
                    ui.colored_label(ui.visuals().warn_fg_color, w);
                }
                buttons = vec![(tr("Send it"), Choice::Send), (tr("Cancel"), Choice::Close)];
            }
            State::Waiting(_) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(format!("{} {host}…", tr("Waiting for the answer of")));
                });
                buttons = vec![(tr("Cancel"), Choice::Close)];
            }
            State::Comments(_) => {}
            State::Failed(t) => {
                ui.label(t.message(&host));
                buttons.push((tr("Close"), Choice::Close));
                if let Some(another) = another {
                    buttons.push((another, Choice::Another));
                }
                if t.is_about_settings() {
                    buttons.push((tr("Settings"), Choice::Settings));
                }
            }
            State::Ready { answer, .. } if answer.lines.is_empty() => {
                let nothing = match self.task {
                    Task::Correct => tr("nothing to correct."),
                    _ => tr("no change proposed."),
                };
                ui.label(format!("{host}: {nothing}"));
                buttons = vec![(tr("Close"), Choice::Close)];
                if let Some(another) = another {
                    buttons.push((another, Choice::Another));
                }
            }
            State::Ready { answer, limit } => {
                ui.label(format!("{} {host}", tr("Answer of")));
                ui.horizontal(|ui| {
                    legend(ui, tokens, tr("− removed"), tr("+ added"));
                    if answer.on.len() > 1 {
                        let all = answer.on.iter().all(|on| *on);
                        let name = if all {
                            tr("Select none")
                        } else {
                            tr("Select all")
                        };
                        let r = ui.small_button(name);
                        focused |= r.has_focus();
                        if r.clicked() {
                            answer.on.fill(!all);
                        }
                    }
                });
                egui::Frame::new()
                    .fill(tokens.page_bg)
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(320.0)
                            .show(ui, |ui| {
                                ui.set_width(WIDTH - 16.0);
                                focused |= answer.show(ui, tokens, *limit);
                                if answer.lines.len() > *limit
                                    && ui.button(tr("Show more changes")).clicked()
                                {
                                    *limit += PAGE;
                                }
                            });
                    });
                if current {
                    accept = answer.suggestions.accept_name(&answer.on);
                    chosen = answer.on.contains(&true);
                    buttons.push((&accept, Choice::Accept));
                } else {
                    ui.label(tr(
                        "This text has changed since: the answer can only be copied.",
                    ));
                }
                if let Some(another) = another {
                    buttons.push((another, Choice::Another));
                }
                buttons.push((tr("Copy the answer"), Choice::Copy));
                buttons.push((tr("Reject"), Choice::Close));
            }
        }
        if left_out {
            let note = tr("Tables, code, formulas and pictures are not sent.");
            ui.label(RichText::new(note).small());
        }
        ui.add_space(4.0);
        self.focused = asking || focused;
        ui.horizontal(|ui| {
            for (i, (name, c)) in buttons.into_iter().enumerate() {
                let r = {
                    let enabled = match c {
                        Choice::Ask => ready,
                        Choice::Accept => chosen,
                        _ => true,
                    };
                    ui.add_enabled(enabled, Button::new(name))
                };
                if i == 0 && std::mem::take(&mut self.focus) {
                    r.request_focus();
                }
                self.focused |= r.has_focus();
                if r.clicked() {
                    choice = Some(c);
                }
            }
        });
        choice
    }
}

impl Answer {
    fn new(suggestions: Suggestions, text: String) -> Self {
        let lines = suggestions.list.iter().map(|s| {
            let changed = |tag| {
                let pieces = s.lines.iter().flatten().filter(|(t, _)| *t == tag);
                let texts: Vec<&str> = pieces.map(|(_, text)| text.trim()).collect();
                texts.join(" ")
            };
            let (removed, added) = (changed(Tag::Removed), changed(Tag::Added));
            let mut spoken = Vec::new();
            for (name, text) in [(tr("removed"), removed), (tr("added"), added)] {
                if !text.is_empty() {
                    spoken.push(format!("{name}: {text}"));
                }
            }
            let lines = s.lines.iter().cloned().map(Line::Changed).collect();
            (lines, spoken.join(", "))
        });
        Self {
            lines: lines.collect(),
            on: vec![true; suggestions.list.len()],
            suggestions,
            text,
        }
    }

    /// The suggestions, each with a box to take it or not when there are several. Returns whether one has the
    /// keyboard.
    fn show(&mut self, ui: &mut Ui, tokens: &Tokens, limit: usize) -> bool {
        let mut focused = false;
        let several = self.on.len() > 1;
        for ((lines, spoken), on) in self.lines.iter().zip(&mut self.on).take(limit) {
            ui.horizontal_top(|ui| {
                let mut width = WIDTH - 40.0;
                if several {
                    let r = ui.checkbox(on, "");
                    let on = *on;
                    r.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, spoken));
                    if r.gained_focus() {
                        r.scroll_to_me(None);
                    }
                    focused |= r.has_focus();
                    width -= r.rect.width() + ui.spacing().item_spacing.x;
                }
                ui.vertical(|ui| {
                    show_lines(ui, tokens, width, lines, &mut HashSet::new(), usize::MAX);
                });
            });
        }
        focused
    }
}

impl Feedback {
    fn show(&mut self, ui: &mut Ui, tokens: &Tokens) -> Option<Choice> {
        let mut choice = None;
        let all = self.said.turns.iter().all(|t| t.task == Task::Feedback);
        let title = if all {
            tr("Feedback of")
        } else {
            tr("Answers of")
        };
        ui.strong(format!("{title} {}", self.said.host()));
        let note = tr("It is not part of the document: it is gone when you close it.");
        ui.label(RichText::new(note).small());
        let mut scroll = 0.0;
        self.focused = false;
        ui.horizontal(|ui| {
            for (name, c) in [(tr("Close"), Choice::Close), (tr("Copy it"), Choice::Copy)] {
                let r = ui.button(name);
                if c == Choice::Close && std::mem::take(&mut self.focus) {
                    r.request_focus();
                }
                if r.clicked() {
                    choice = Some(c);
                }
                if r.has_focus() {
                    self.focused = true;
                    // The arrows go through the text.
                    let filter = EventFilter {
                        vertical_arrows: true,
                        escape: true,
                        ..EventFilter::default()
                    };
                    ui.memory_mut(|m| m.set_focus_lock_filter(r.id, filter));
                    let page = ui.available_height().max(200.0);
                    for (key, by) in [
                        (KeyName::ArrowDown, -40.0),
                        (KeyName::ArrowUp, 40.0),
                        (KeyName::PageDown, -page),
                        (KeyName::PageUp, page),
                    ] {
                        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                            scroll += by;
                        }
                    }
                    if ui.input_mut(|i| i.consume_key(Modifiers::NONE, KeyName::Escape)) {
                        choice = Some(Choice::Close);
                    }
                }
            }
        });
        ui.add_space(4.0);
        let r = ui.add(
            TextEdit::singleline(&mut self.question)
                .hint_text(tr("Ask something more…"))
                .desired_width(f32::INFINITY),
        );
        r.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, tr("Ask something more…")));
        self.focused |= r.has_focus();
        if r.lost_focus()
            && ui.input(|i| i.key_pressed(KeyName::Enter))
            && !self.question.trim().is_empty()
        {
            choice = Some(Choice::Ask);
        }
        ui.separator();
        let reveal = std::mem::take(&mut self.reveal);
        egui::ScrollArea::vertical()
            .id_salt("feedback")
            .auto_shrink(false)
            .show(ui, |ui| {
                if scroll != 0.0 {
                    ui.scroll_with_delta(Vec2::new(0.0, scroll));
                }
                // The numbers reached in the open lists, by level.
                let mut numbers: Vec<usize> = Vec::new();
                let turns = &self.said.turns;
                for (i, t) in turns.iter().enumerate() {
                    if turns.len() > 1 || t.task == Task::Question {
                        let r = ui.strong(t.title());
                        if reveal && i + 1 == turns.len() {
                            r.scroll_to_me(Some(egui::Align::TOP));
                        }
                    }
                    numbers.clear();
                    for b in &t.blocks {
                        let level = usize::from(b.indent) + 1;
                        let ordered = matches!(b.kind, BlockKind::ListItem { ordered: true, .. });
                        numbers.resize(if b.kind.nests() { level } else { 0 }, 0);
                        if let Some(n) = numbers.last_mut() {
                            *n = if ordered { *n + 1 } else { 0 };
                        }
                        comment(ui, tokens, b, numbers.last().copied().unwrap_or(0));
                    }
                }
            });
        choice
    }
}

/// One block of the feedback, as text; `number` is that of an item in a numbered list.
fn comment(ui: &mut Ui, tokens: &Tokens, b: &NewBlock, number: usize) {
    // The panel is narrow: a heading is bold text there.
    let heading = matches!(b.kind, BlockKind::Heading(_));
    let mut job = LayoutJob::default();
    let mut cuts: Vec<usize> = b.spans.iter().flat_map(|s| [s.start, s.end]).collect();
    cuts.extend([0, b.text.chars().count()]);
    cuts.sort_unstable();
    cuts.dedup();
    let size = egui::TextStyle::Body.resolve(ui.style()).size;
    for w in cuts.windows(2) {
        let on = b.spans.iter().filter(|s| s.start <= w[0] && w[1] <= s.end);
        let mut marks: Vec<Mark> = on.map(|s| s.mark.clone()).collect();
        if heading {
            marks.push(Mark::Bold);
        }
        let mut format = tokens.format(&BlockKind::Paragraph, &marks);
        format.font_id.size = size;
        format.line_height = None;
        let text = &b.text[byte_of(&b.text, w[0])..byte_of(&b.text, w[1])];
        job.append(text, 0.0, format);
    }
    let marker = match b.kind {
        BlockKind::ListItem { ordered: true, .. } => Some(format!("{number}.")),
        BlockKind::ListItem { .. } => Some("•".to_owned()),
        BlockKind::Quote => Some("“".to_owned()),
        _ => None,
    };
    ui.horizontal_top(|ui| {
        if let Some(marker) = marker {
            ui.add_space(12.0 * f32::from(b.indent));
            ui.label(marker);
        }
        ui.add(Label::new(job).wrap());
    });
    ui.add_space(4.0);
}

impl App {
    /// Where the assistant's keys are; without this there are none (tests, the sample).
    pub fn set_assistant_keys(&mut self, keys: KeyStore, environment: Option<Key>) {
        self.assistant.keys = keys;
        self.assistant.environment = environment;
    }

    /// Keeps the server of the settings.
    pub(crate) fn keep_server(&mut self, server: prefs::Assistant) {
        if server != self.values.assistant {
            self.values.assistant = server.clone();
            self.change_prefs(|p| p.assistant = server);
        }
    }

    /// Escape closes the assistant's window and stops its request, unless the user is writing.
    pub(crate) fn assistant_escape(&mut self, ui: &Ui) {
        if self.view.assistant.run.is_some()
            && !self.view.focused
            && !self.settings.is_open()
            && !self.palette_is_open()
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, KeyName::Escape))
        {
            self.view.assistant.run = None;
            self.view.focus();
        }
    }

    /// The feedback on the document, at the right of the page.
    pub(crate) fn show_feedback(&mut self, ui: &mut Ui, tokens: &Tokens) {
        let Some(mut feedback) = self.view.assistant.feedback.take() else {
            return;
        };
        if self.history_view_is_open() {
            self.view.assistant.feedback = Some(feedback);
            return;
        }
        let mut choice = None;
        Panel::right("feedback")
            .frame(theme::side_panel(ui))
            .resizable(true)
            .default_size(320.0)
            .show(ui, |ui| choice = feedback.show(ui, tokens));
        match choice {
            Some(Choice::Copy) => ui.copy_text(feedback.said.markdown().trim_end().to_owned()),
            Some(Choice::Ask) => {
                let settings = &self.values.assistant;
                let server = Server::new(&settings.address, &settings.model);
                let about = feedback.said.next_about(self.view.editor.doc());
                match (server, about) {
                    (None, _) => self.settings.open_assistant(),
                    // One at a time.
                    (Some(_), Some(_)) if self.view.assistant.run.is_some() => {}
                    (Some(server), Some(about)) => {
                        let mut run = self.new_run(Task::Question, about, server);
                        run.earlier = feedback.said.earlier(&run.server, &run.passage);
                        run.request = std::mem::take(&mut feedback.question);
                        self.ask_or_send(ui.ctx(), run);
                    }
                    (Some(_), None) => self.say_no_text(),
                }
            }
            Some(_) => {
                self.view.focus();
                return;
            }
            None => {}
        }
        self.view.assistant.feedback = Some(feedback);
    }

    /// Starts what was asked of the assistant, and shows its window.
    pub(crate) fn show_assistant(&mut self, ui: &Ui, tokens: &Tokens) {
        let ctx = ui.ctx().clone();
        let settings = &self.values.assistant;
        let server = Server::new(&settings.address, &settings.model);
        self.view.assistant.available = server.is_some();
        if let Some(task) = self.view.assistant.asked.take() {
            if let Some(run) = &mut self.view.assistant.run {
                // One at a time: back to the open one.
                run.focus = true;
            } else if let Some(feedback) = &mut self.view.assistant.feedback
                && task == Task::Feedback
                && !feedback.focused
                && feedback.revision == Some(self.view.editor.doc().revision())
            {
                // Nothing has changed: back to what was said.
                feedback.focus = true;
                ctx.request_repaint();
            } else if let Some(server) = server {
                self.start_assistant(&ctx, task, server);
            } else {
                self.settings.open_assistant();
            }
        }
        let Some(mut run) = self.view.assistant.run.take() else {
            return;
        };
        run.poll();
        let current = run.passage.is_current(self.view.editor.doc());
        if matches!(run.state, State::Comments(_))
            && let State::Comments(comments) = std::mem::replace(&mut run.state, State::Permission)
        {
            let open = self.view.assistant.feedback.take();
            let mut panel = open.unwrap_or_else(|| Feedback {
                said: Conversation::new(&run.server),
                revision: None,
                question: String::new(),
                reveal: false,
                focus: false,
                focused: false,
            });
            let Comments { blocks, answer } = comments;
            let request = run.request.trim();
            panel
                .said
                .add(&run.server, run.task, &run.passage, request, answer, blocks);
            if run.task == Task::Feedback {
                panel.revision = Some(run.revision);
            }
            (panel.focus, panel.reveal) = (run.focus, true);
            self.view.assistant.feedback = Some(panel);
            ctx.request_repaint();
            return;
        }
        let title = run.task.name();
        let shown = egui::Window::new(title)
            .id(Id::unique("feuillet-assistant"))
            .collapsible(false)
            .resizable(false)
            .default_size(Vec2::new(WIDTH, 120.0))
            .pivot(Align2::CENTER_BOTTOM)
            .default_pos(ctx.content_rect().center_bottom() - Vec2::new(0.0, 60.0))
            .show(&ctx, |ui| {
                ui.set_max_width(WIDTH);
                run.show(ui, tokens, current)
            });
        if let Some(shown) = &shown {
            shown
                .response
                .widget_info(|| WidgetInfo::labeled(Role::Window, true, title));
        }
        if run.focus {
            ctx.request_repaint();
        }
        match shown.and_then(|s| s.inner).flatten() {
            None => {
                self.view.assistant.run = Some(run);
                return;
            }
            Some(Choice::Ask) => {
                self.ask_or_send(&ctx, run);
                return;
            }
            Some(Choice::Another) => {
                run.state = State::Asking;
                run.focus = true;
                self.view.assistant.run = Some(run);
                ctx.request_repaint();
                return;
            }
            Some(Choice::Send) => {
                let mut agreed = self.values.assistant.clone();
                agreed.whole_documents = run.server.address.origin();
                self.keep_server(agreed);
                let language = self.document_language();
                run.start(
                    &ctx,
                    &self.assistant,
                    self.values.assistant.model_reasoning,
                    language,
                );
                self.view.assistant.run = Some(run);
                return;
            }
            Some(Choice::Accept) => {
                let doc = self.view.editor.doc();
                if let State::Ready { answer, .. } = &run.state
                    && let Some(blocks) = run
                        .passage
                        .applied(doc, &answer.suggestions.chosen(&answer.on))
                {
                    let properties = doc.front_matter.clone();
                    let now = ui.input(|i| i.time);
                    self.view.replace_document(blocks, properties, now);
                }
            }
            Some(Choice::Copy) => {
                if let State::Ready { answer, .. } = &run.state {
                    ctx.copy_text(answer.text.trim_end().to_owned());
                }
            }
            Some(Choice::Settings) => {
                self.settings.open_assistant();
                return;
            }
            Some(Choice::Close) => {}
        }
        self.view.focus();
        ctx.request_repaint();
    }

    fn start_assistant(&mut self, ctx: &Context, task: Task, server: Server) {
        let ed = &self.view.editor;
        let (doc, sel) = (ed.doc(), ed.selection());
        let passage = match task {
            Task::Feedback => Passage::document(doc),
            Task::Question => Conversation::about(doc, sel),
            Task::Change => Passage::to_change(doc, sel),
            _ => Passage::new(doc, sel),
        };
        let Some(passage) = passage else {
            self.say_no_text();
            return;
        };
        let mut run = self.new_run(task, passage, server);
        if task == Task::Question
            && let Some(panel) = &self.view.assistant.feedback
        {
            run.earlier = panel.said.earlier(&run.server, &run.passage);
        }
        if task.is_free() {
            run.state = State::Asking;
            self.view.assistant.run = Some(run);
            ctx.request_repaint();
        } else {
            self.ask_or_send(ctx, run);
        }
    }

    fn say_no_text(&mut self) {
        self.set_notice(tr("There is no text here for the assistant to work on.").to_owned());
    }

    fn new_run(&self, task: Task, passage: Passage, server: Server) -> Run {
        Run {
            task,
            passage,
            request: String::new(),
            earlier: Vec::new(),
            revision: self.view.editor.doc().revision(),
            server,
            cancel: Cancel::default(),
            state: State::Permission,
            focus: true,
            focused: false,
        }
    }

    /// Sends what is ready, or asks first whether the whole document may be sent.
    fn ask_or_send(&mut self, ctx: &Context, mut run: Run) {
        let agreed = self.values.assistant.whole_documents == run.server.address.origin();
        if run.passage.is_whole_document() && !agreed {
            run.state = State::Permission;
            run.focus = true;
        } else {
            let language = self.document_language();
            run.start(
                ctx,
                &self.assistant,
                self.values.assistant.model_reasoning,
                language,
            );
        }
        self.view.assistant.run = Some(run);
        ctx.request_repaint();
    }
}
