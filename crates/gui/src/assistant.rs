//! The writing assistant on the app's side (design §2.6, CLAUDE.md rule 22a): its server in the settings,
//! the window that says where the text goes and shows an answer before it changes anything, and the panel
//! with the feedback on a document, which is kept nowhere. The
//! request itself is [`feuillet_ai`]'s, on a thread of its own. Without a server, its commands open the
//! settings and send nothing.

use std::collections::HashSet;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use egui::{Align2, Button, Context, Id, Key as KeyName, Modifiers, RichText, Role, TextEdit, Ui};
use egui::{EventFilter, Label, Panel, Vec2, WidgetInfo, text::LayoutJob};
use feuillet_ai::{
    Address, BadAddress, Cancel, Error, Key, KeyStore, Passage, Rewrite, Server, Task, VARIABLE,
};
use feuillet_core::{BlockKind, Mark, NewBlock, text::byte_of};
use feuillet_store::prefs;
use feuillet_store::session::Page as _;

use crate::app::App;
use crate::commands::Command;
use crate::history::{Line, changed_lines, legend, show_lines};
use crate::i18n::tr;
use crate::theme::{self, Tokens};

const WIDTH: f32 = 560.0;
/// Lines of a comparison drawn; more on request.
const PAGE: usize = 200;

/// The commands of the toolbar's menu, with their short names.
pub(crate) const ON_SELECTION: [(Command, &str); 3] = [
    (Command::AssistantCorrect, "Correct grammar and spelling"),
    (Command::AssistantReformulate, "Reformulate"),
    (Command::AssistantDevelop, "Develop this idea"),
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
            Command::AssistantFeedback => Some(Task::Feedback),
            _ => return,
        };
    }
}

/// What the server said of the document, shown beside it. Closing the panel or the document forgets it.
#[derive(Debug)]
struct Feedback {
    host: String,
    comments: Comments,
    /// The revision of the document it is about.
    revision: u64,
    /// The next frame gives the keyboard focus to the panel.
    focus: bool,
    focused: bool,
}

#[derive(Debug)]
struct Comments {
    blocks: Vec<NewBlock>,
    /// The same in Markdown, to copy.
    text: String,
}

/// One command, from its request to what the user does with the answer.
#[derive(Debug)]
struct Run {
    task: Task,
    passage: Passage,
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
    /// May the whole document be sent to this server?
    Permission,
    Waiting(Receiver<Result<Outcome, Trouble>>),
    Ready {
        answer: Answer,
        /// Unchanged stretches opened, and how many lines are drawn.
        opened: HashSet<usize>,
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
    rewrite: Rewrite,
    /// The passage with the answer, in Markdown.
    text: String,
    /// What it changes; empty when nothing.
    lines: Vec<Line>,
}

#[derive(Debug)]
enum Trouble {
    Server(Error),
    /// The answer doesn't fit the text.
    Unusable,
    Keyring(String),
    NoThread(String),
}

/// What the user chose in the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Close,
    Send,
    Accept,
    Copy,
    Settings,
}

/// The assistant's server and key.
#[derive(Debug, Default)]
pub(crate) struct Assistant {
    keys: KeyStore,
    /// The key of the environment variable, used instead of the keyring's.
    environment: Option<Key>,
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
    /// The key for a server. Can wait for the user to unlock the keyring.
    fn key(
        environment: Option<Key>,
        keys: &KeyStore,
        server: &Address,
    ) -> Result<Option<Key>, String> {
        match environment {
            Some(k) => Ok(Some(k)),
            None => keys.get(server),
        }
    }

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
                ui.colored_label(ui.visuals().error_fg_color, bad_address(*e));
            }
            _ => {
                let help =
                    tr("Any server with an OpenAI-compatible API, on this computer or online.");
                ui.label(RichText::new(help).small());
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
        let label = ui.strong(tr("Key, if the server needs one"));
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
    fn start(&mut self, ctx: &Context, assistant: &Assistant, language: String) {
        let (keys, environment) = (assistant.keys.clone(), assistant.environment.clone());
        let (server, passage) = (self.server.clone(), self.passage.clone());
        let (task, cancel) = (self.task, self.cancel.clone());
        let work = move || {
            let key = Assistant::key(environment, &keys, &server.address);
            let key = match key {
                Ok(k) => k,
                // A server on this computer rarely needs one.
                Err(_) if server.address.is_local() => None,
                Err(e) => return Err(Trouble::Keyring(e)),
            };
            let text = passage.text();
            let answer = feuillet_ai::ask(&server, key.as_ref(), task, text, &language, &cancel)
                .map_err(Trouble::Server)?;
            if !task.rewrites() {
                let blocks = passage.comments(&answer);
                let text = feuillet_md::write_blocks(None, &blocks);
                return Ok(Outcome::Comments(Comments { blocks, text }));
            }
            let rewrite = passage.read(task, &answer).map_err(|_| Trouble::Unusable)?;
            let text = passage.after(&rewrite);
            Ok(Outcome::Rewrite(Answer {
                lines: changed_lines(&passage.before(), &text),
                rewrite,
                text,
            }))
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
                    opened: HashSet::new(),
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
        let mut buttons: Vec<(&str, Choice)> = Vec::new();
        let left_out = self.passage.leaves_out();
        match &mut self.state {
            State::Permission => {
                ui.label(format!(
                    "{} {host}?",
                    tr("Send the text of the whole document to")
                ));
                ui.label(tr(
                    "Its name, its properties and the addresses of its links are not sent. You won't be asked \
again for this server.",
                ));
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
                ui.label(trouble(t, &host));
                buttons.push((tr("Close"), Choice::Close));
                if matches!(
                    t,
                    Trouble::Keyring(_)
                        | Trouble::Server(
                            Error::Key | Error::NotFound(_) | Error::Moved | Error::NoAnswer
                        )
                ) {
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
            }
            State::Ready {
                answer,
                opened,
                limit,
            } => {
                ui.label(format!("{} {host}", tr("Answer of")));
                legend(ui, tokens, tr("− removed"), tr("+ added"));
                egui::Frame::new()
                    .fill(tokens.page_bg)
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(320.0)
                            .show(ui, |ui| {
                                ui.set_width(WIDTH - 16.0);
                                let width = WIDTH - 40.0;
                                let more =
                                    show_lines(ui, tokens, width, &answer.lines, opened, *limit);
                                if more && ui.button(tr("Show more changes")).clicked() {
                                    *limit += PAGE;
                                }
                            });
                    });
                if current {
                    buttons.push((tr("Accept"), Choice::Accept));
                } else {
                    ui.label(tr(
                        "This text has changed since: the answer can only be copied.",
                    ));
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
        self.focused = false;
        ui.horizontal(|ui| {
            for (i, (name, c)) in buttons.into_iter().enumerate() {
                let r = ui.button(name);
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

impl Feedback {
    fn show(&mut self, ui: &mut Ui, tokens: &Tokens) -> Option<Choice> {
        let mut choice = None;
        ui.strong(format!("{} {}", tr("Feedback of"), self.host));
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
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("feedback")
            .auto_shrink(false)
            .show(ui, |ui| {
                if scroll != 0.0 {
                    ui.scroll_with_delta(Vec2::new(0.0, scroll));
                }
                // The numbers reached in the open lists, by level.
                let mut numbers: Vec<usize> = Vec::new();
                for b in &self.comments.blocks {
                    let level = usize::from(b.indent) + 1;
                    let ordered = matches!(b.kind, BlockKind::ListItem { ordered: true, .. });
                    numbers.resize(if b.kind.nests() { level } else { 0 }, 0);
                    if let Some(n) = numbers.last_mut() {
                        *n = if ordered { *n + 1 } else { 0 };
                    }
                    comment(ui, tokens, b, numbers.last().copied().unwrap_or(0));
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
            Some(Choice::Copy) => ui.copy_text(feedback.comments.text.trim_end().to_owned()),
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
                && feedback.revision == self.view.editor.doc().revision()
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
            self.view.assistant.feedback = Some(Feedback {
                host: run.server.address.host(),
                comments,
                revision: run.revision,
                focus: run.focus,
                focused: false,
            });
            ctx.request_repaint();
            return;
        }
        let title = match run.task {
            Task::Correct => tr("Correct grammar and spelling"),
            Task::Reformulate => tr("Reformulate"),
            Task::Develop => tr("Develop this idea"),
            Task::Feedback => tr("Give feedback on the document"),
        };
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
            Some(Choice::Send) => {
                let mut agreed = self.values.assistant.clone();
                agreed.whole_documents = run.server.address.origin();
                self.keep_server(agreed);
                let language = self.document_language();
                run.start(&ctx, &self.assistant, language);
                self.view.assistant.run = Some(run);
                return;
            }
            Some(Choice::Accept) => {
                let doc = self.view.editor.doc();
                if let State::Ready { answer, .. } = &run.state
                    && let Some(blocks) = run.passage.applied(doc, &answer.rewrite)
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
        let revision = ed.doc().revision();
        let passage = if task.rewrites() {
            Passage::new(ed.doc(), ed.selection())
        } else {
            Passage::document(ed.doc())
        };
        let Some(passage) = passage else {
            self.set_notice(tr("There is no text here for the assistant to work on.").to_owned());
            return;
        };
        let agreed = self.values.assistant.whole_documents == server.address.origin();
        let ask = passage.is_whole_document() && !agreed;
        let mut run = Run {
            task,
            passage,
            revision,
            server,
            cancel: Cancel::default(),
            state: State::Permission,
            focus: true,
            focused: false,
        };
        if !ask {
            let language = self.document_language();
            run.start(ctx, &self.assistant, language);
        }
        self.view.assistant.run = Some(run);
    }
}

fn bad_address(e: BadAddress) -> &'static str {
    match e {
        BadAddress::Unreadable => tr("A server's address starts with https://."),
        BadAddress::NotEncrypted => {
            tr("Only a server on this computer can use http://. Any other needs https://.")
        }
        BadAddress::Credentials => tr("Leave the user name and password out of the address."),
        BadAddress::Query => tr("Leave out what follows ? or # in the address."),
    }
}

fn keyring_trouble(e: &str) -> String {
    format!(
        "{} ({e}). {} {VARIABLE}.",
        tr("The system's keyring can't be used"),
        tr("The key can also be given in the environment variable"),
    )
}

fn trouble(t: &Trouble, host: &str) -> String {
    let with = |text: &str, detail: &str| {
        if detail.is_empty() {
            format!("{host}: {text}.")
        } else {
            format!("{host}: {text} ({detail}).")
        }
    };
    match t {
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
