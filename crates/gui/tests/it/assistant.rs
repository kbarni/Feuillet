//! The writing assistant from the keyboard, with a server written here: nothing is sent without the user's
//! doing, and nothing changes before they accept it.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use feuillet_ai::KeyStore;
use feuillet_gui::app::App;
use feuillet_store::Prefs;

type Res = Result<(), Box<dyn std::error::Error>>;
type H = Harness<'static, App>;

const COMMAND: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::COMMAND
};

fn key(h: &mut H, key: Key, modifiers: Modifiers) {
    h.event(Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    });
    h.run_steps(3);
}

fn wait(h: &mut H, what: &str, done: impl Fn(&H) -> bool) -> Res {
    let start = Instant::now();
    while !done(h) {
        if start.elapsed() > Duration::from_secs(20) {
            return Err(format!("waited too long: {what}").into());
        }
        std::thread::sleep(Duration::from_millis(2));
        h.step();
    }
    h.run_steps(3);
    Ok(())
}

/// A server that corrects "chta", adds a paragraph to an idea to develop, and answers after `delay`. Gives each request's head and text.
fn serve(delay: Duration) -> std::io::Result<(String, Receiver<(String, String)>)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}/v1", listener.local_addr()?);
    let (tx, rx) = channel();
    std::thread::spawn(move || -> std::io::Result<()> {
        for stream in listener.incoming() {
            let mut stream = stream?;
            let mut reader = BufReader::new(stream.try_clone()?);
            let (mut head, mut len) = (String::new(), 0);
            loop {
                let mut line = String::new();
                reader.read_line(&mut line)?;
                if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                    len = n.trim().parse().unwrap_or(0);
                }
                if line.trim().is_empty() {
                    break;
                }
                head.push_str(&line);
            }
            let mut body = vec![0; len];
            reader.read_exact(&mut body)?;
            // The user's message is the last string of the body; it holds nothing to unescape but \n.
            let body = String::from_utf8_lossy(&body).into_owned();
            let text = body.rsplit_once("\"content\":\"").map_or("", |(_, t)| t);
            let text = text.split_once("\"}").map_or("", |(t, _)| t).to_owned();
            let mut answer = free(&body, &text).unwrap_or_else(|| text.replace("chta", "chat"));
            if body.contains("Develop its idea") {
                answer.push_str("\\n\\nEt plus.");
            }
            let _ = tx.send((head, text));
            std::thread::sleep(delay);
            // The user may have cancelled.
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n\
data: {{\"choices\":[{{\"delta\":{{\"content\":\"{answer}\"}},\"finish_reason\":\"stop\"}}]}}\n\n\
data: [DONE]\n\n"
            );
        }
        Ok(())
    });
    Ok((address, rx))
}

/// The answer to a request in the user's own words: the text as an item of a list, or the question again.
fn free(body: &str, text: &str) -> Option<String> {
    if body.contains("Do what the request asks") {
        let (_, inner) = text.split_once("<text>\\n")?;
        Some(format!("- {}", inner.split_once("\\n</text>")?.0))
    } else if body.contains("You are a careful translator") {
        // The same text, and the language asked for.
        let (_, inner) = text.split_once("<text>\\n")?;
        let (inner, language) = inner.split_once("\\n</text>\\n\\n")?;
        Some(format!("{inner} ({language})"))
    } else if body.contains("Answer in the language of the question") {
        Some(format!("Vu : {}", text.rsplit("\\n").next()?))
    } else {
        None
    }
}

fn open(dir: &Path, md: &str, server: Option<&str>) -> std::io::Result<H> {
    std::fs::write(dir.join("a.md"), md)?;
    let prefs = dir.join("prefs.txt");
    if let Some(address) = server {
        let text = format!("assistant-server={address}\nassistant-model=small\n");
        std::fs::write(&prefs, text)?;
    }
    let mut app = App::with_library(
        Some(dir.to_path_buf()),
        Some(dir.join("a.md")),
        Some((prefs.clone(), Prefs::load(&prefs))),
    );
    app.set_assistant_keys(KeyStore::Memory(Default::default()), None);
    let mut h = Harness::builder()
        .with_size([1000.0, 700.0])
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    h.run_steps(3);
    Ok(h)
}

fn text(h: &H) -> String {
    h.state().view.editor.doc().plain_text()
}

fn shown(h: &H, label: &str) -> bool {
    h.query_by_label(label).is_some()
}

const TWO: &str = "---\ntitle: Privé\nlang: fr\n---\n\nLe **chta** dort.\n\nSuite.\n";

#[test]
fn an_answer_is_shown_then_accepted_as_one_undo_step() -> Res {
    let dir = tempfile::tempdir()?;
    let (address, seen) = serve(Duration::ZERO)?;
    let mut h = open(dir.path(), TWO, Some(&address))?;
    key(&mut h, Key::G, COMMAND);
    wait(&mut h, "the answer", |h| shown(h, "Accept"))?;
    let (head, sent) = seen.recv()?;
    assert_eq!(sent, "Le **chta** dort.");
    assert!(!head.to_lowercase().contains("authorization"), "no key");
    // The user sees who answered, and nothing has changed yet.
    let host = address
        .trim_start_matches("http://")
        .trim_end_matches("/v1");
    assert!(shown(&h, &format!("Answer of {host}")));
    assert_eq!(text(&h), "Le chta dort.\nSuite.");

    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(text(&h), "Le chat dort.\nSuite.");
    let spans = &h.state().view.editor.doc().first().spans;
    assert_eq!((spans.len(), spans[0].start, spans[0].end), (1, 3, 7));
    assert!(!shown(&h, "Accept"));
    // The text has the keyboard again.
    key(&mut h, Key::Z, Modifiers::COMMAND);
    assert_eq!(text(&h), "Le chta dort.\nSuite.");
    assert!(seen.try_recv().is_err(), "one request");
    Ok(())
}

#[test]
fn escape_rejects_an_answer_or_stops_waiting_for_it() -> Res {
    let dir = tempfile::tempdir()?;
    let (address, seen) = serve(Duration::from_millis(300))?;
    let mut h = open(dir.path(), TWO, Some(&address))?;
    key(&mut h, Key::G, COMMAND);
    seen.recv_timeout(Duration::from_secs(20))?;
    assert!(shown(&h, "Cancel"));
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert!(!shown(&h, "Cancel"));

    key(&mut h, Key::G, COMMAND);
    wait(&mut h, "the answer", |h| shown(h, "Accept"))?;
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert!(!shown(&h, "Accept"));
    assert_eq!(text(&h), "Le chta dort.\nSuite.");
    h.event(Event::Text("Oh ".to_owned()));
    h.run_steps(3);
    assert_eq!(text(&h), "Oh Le chta dort.\nSuite.");
    Ok(())
}

#[test]
fn an_answer_for_a_text_changed_meanwhile_can_only_be_copied() -> Res {
    let dir = tempfile::tempdir()?;
    let (address, seen) = serve(Duration::from_millis(300))?;
    let mut h = open(dir.path(), TWO, Some(&address))?;
    key(&mut h, Key::G, COMMAND);
    seen.recv_timeout(Duration::from_secs(20))?;
    h.state_mut().view.focus();
    h.run_steps(3);
    h.event(Event::Text("Oh ".to_owned()));
    h.run_steps(3);
    wait(&mut h, "the answer", |h| shown(h, "Copy the answer"))?;
    assert!(!shown(&h, "Accept"));
    // The user is writing: the window doesn't take the keyboard.
    h.event(Event::Text("là ".to_owned()));
    h.run_steps(3);
    assert_eq!(text(&h), "Oh là Le chta dort.\nSuite.");
    // The command again goes to the window.
    key(&mut h, Key::G, COMMAND);
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert!(!shown(&h, "Copy the answer"));
    Ok(())
}

#[test]
fn another_document_stops_the_assistant() -> Res {
    let dir = tempfile::tempdir()?;
    let (address, seen) = serve(Duration::from_millis(100))?;
    std::fs::write(dir.path().join("b.md"), "Autre chta.\n\nFin.\n")?;
    let mut h = open(dir.path(), TWO, Some(&address))?;
    key(&mut h, Key::G, COMMAND);
    seen.recv_timeout(Duration::from_secs(20))?;
    assert!(h.state_mut().open(&dir.path().join("b.md")));
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(400) {
        std::thread::sleep(Duration::from_millis(10));
        h.step();
    }
    assert!(!shown(&h, "Accept") && !shown(&h, "Cancel"));
    assert_eq!(text(&h), "Autre chta.\nFin.");
    Ok(())
}

#[test]
fn a_whole_document_is_sent_after_asking_once() -> Res {
    let dir = tempfile::tempdir()?;
    let (address, seen) = serve(Duration::ZERO)?;
    let mut h = open(dir.path(), TWO, Some(&address))?;
    key(&mut h, Key::A, Modifiers::COMMAND);
    key(&mut h, Key::G, COMMAND);
    assert!(shown(&h, "Send it"));
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert!(!shown(&h, "Send it"));
    assert!(seen.recv_timeout(Duration::from_millis(100)).is_err());

    key(&mut h, Key::G, COMMAND);
    key(&mut h, Key::Enter, Modifiers::NONE);
    wait(&mut h, "the answer", |h| shown(h, "Accept"))?;
    assert_eq!(seen.recv()?.1, "Le **chta** dort.\\n\\nSuite.");
    key(&mut h, Key::Escape, Modifiers::NONE);

    // Not asked again, also after a restart.
    let mut h = open(dir.path(), TWO, None)?;
    key(&mut h, Key::A, Modifiers::COMMAND);
    key(&mut h, Key::G, COMMAND);
    wait(&mut h, "the answer", |h| shown(h, "Accept"))?;

    // Another server is.
    let (other, _seen) = serve(Duration::ZERO)?;
    let prefs = std::fs::read_to_string(dir.path().join("prefs.txt"))?;
    let changed = format!("assistant-server={other}");
    let prefs = prefs.replace(&format!("assistant-server={address}"), &changed);
    std::fs::write(dir.path().join("prefs.txt"), prefs)?;
    let mut h = open(dir.path(), TWO, None)?;
    key(&mut h, Key::A, Modifiers::COMMAND);
    key(&mut h, Key::G, COMMAND);
    assert!(shown(&h, "Send it"));
    Ok(())
}

fn field<'a>(h: &'a H, label: &'a str) -> egui_kittest::Node<'a> {
    h.get_by(move |n| {
        n.label().as_deref() == Some(label)
            && matches!(
                n.role(),
                Role::TextInput | Role::MultilineTextInput | Role::PasswordInput
            )
    })
}

fn fill(h: &mut H, label: &str, with: &str) {
    field(h, label).focus();
    h.run_steps(2);
    key(h, Key::A, Modifiers::COMMAND);
    h.event(Event::Text(with.to_owned()));
    h.run_steps(3);
}

#[test]
fn without_a_server_the_command_opens_its_settings() -> Res {
    let dir = tempfile::tempdir()?;
    let (address, seen) = serve(Duration::ZERO)?;
    let prefs = || std::fs::read_to_string(dir.path().join("prefs.txt")).unwrap_or_default();
    let mut h = open(dir.path(), TWO, None)?;
    key(&mut h, Key::G, COMMAND);
    assert!(!shown(&h, "Cancel"));

    // An address that is refused is explained, and not kept: it can hold a password.
    fill(&mut h, "Server address", "https://me:secret@example.org");
    fill(&mut h, "Model", "small");
    assert!(shown(
        &h,
        "Leave the user name and password out of the address."
    ));
    assert!(!prefs().contains("secret"));

    // One that isn't encrypted is accepted, with a warning.
    let warning = "Not encrypted: others on the network could read the text and the key.";
    fill(&mut h, "Server address", "http://192.0.2.1:11434");
    assert!(shown(&h, warning) && shown(&h, "API key (optional)"));

    fill(&mut h, "Server address", &address);
    assert!(!shown(&h, warning));
    fill(&mut h, "API key (optional)", "sk-test");
    key(&mut h, Key::Enter, Modifiers::NONE);
    let host = address
        .trim_start_matches("http://")
        .trim_end_matches("/v1");
    let kept = format!("The system's keyring holds a key for {host}.");
    wait(&mut h, "the key", |h| shown(h, &kept))?;
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert!(prefs().contains(&format!(
        "assistant-server={address}\nassistant-model=small\n"
    )));
    assert!(!prefs().contains("sk-test"));
    assert!(seen.try_recv().is_err(), "nothing sent by the settings");

    key(&mut h, Key::G, COMMAND);
    wait(&mut h, "the answer", |h| shown(h, "Accept"))?;
    assert!(seen.recv()?.0.contains("Bearer sk-test"));
    key(&mut h, Key::Escape, Modifiers::NONE);

    // How much the model reasons can be left to it.
    key(&mut h, Key::Comma, Modifiers::COMMAND);
    h.get_by_label("The model's default").click();
    h.run_steps(3);
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert!(prefs().contains("assistant-reasoning=model\n"));

    // Forgetting the server turns the assistant off and deletes the key.
    key(&mut h, Key::Comma, Modifiers::COMMAND);
    h.get_by_label("Forget this server and its key").click();
    h.run_steps(5);
    assert!(!prefs().contains("assistant"));
    fill(&mut h, "Server address", &address);
    field(&h, "Model").focus();
    let none = format!("No key is kept for {host}.");
    wait(&mut h, "no key", |h| shown(h, &none))?;
    Ok(())
}

const LIST: &str = "\n1. Un.\n2. Deux.\n";

/// Runs a command by its name in the palette.
fn palette(h: &mut H, name: &str) {
    key(h, Key::P, Modifiers::COMMAND);
    h.event(Event::Text(name.to_owned()));
    h.run_steps(3);
    key(h, Key::Enter, Modifiers::NONE);
    h.run_steps(3);
}

#[test]
fn an_idea_is_developed_from_the_palette_as_one_undo_step() -> Res {
    let dir = tempfile::tempdir()?;
    let (address, seen) = serve(Duration::ZERO)?;
    let mut h = open(dir.path(), TWO, Some(&address))?;
    palette(&mut h, "Develop this idea");
    wait(&mut h, "the answer", |h| shown(h, "Accept all"))?;
    assert_eq!(seen.recv()?.1, "Le **chta** dort.");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(text(&h), "Le chat dort.\nEt plus.\nSuite.");
    key(&mut h, Key::Z, Modifiers::COMMAND);
    assert_eq!(text(&h), "Le chta dort.\nSuite.");

    palette(&mut h, "Reformulate");
    wait(&mut h, "the answer", |h| shown(h, "Accept"))?;
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(text(&h), "Le chat dort.\nSuite.");
    Ok(())
}

#[test]
fn feedback_is_shown_beside_the_document_and_changes_nothing() -> Res {
    let dir = tempfile::tempdir()?;
    let (address, seen) = serve(Duration::ZERO)?;
    let mut h = open(dir.path(), &format!("{TWO}{LIST}"), Some(&address))?;
    palette(&mut h, "Give feedback");
    // All the document is sent: asked first, with nothing selected too.
    assert!(shown(&h, "Send it"));
    assert!(seen.recv_timeout(Duration::from_millis(100)).is_err());
    key(&mut h, Key::Enter, Modifiers::NONE);
    wait(&mut h, "the feedback", |h| shown(h, "Le chat dort."))?;
    assert_eq!(
        seen.recv()?.1,
        "Le **chta** dort.\\n\\nSuite.\\n\\n1. Un.\\n2. Deux."
    );
    assert!(!shown(&h, "Accept"));
    assert!(shown(&h, "2."));

    // The keyboard is in the panel, then in the text, and back without asking the server again.
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert!(!shown(&h, "Le chat dort."));
    palette(&mut h, "Give feedback");
    wait(&mut h, "the feedback", |h| shown(h, "Le chat dort."))?;
    seen.recv()?;
    h.state_mut().view.focus();
    h.run_steps(3);
    palette(&mut h, "Give feedback");
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    assert!(shown(&h, "Le chat dort."));
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert!(!shown(&h, "Le chat dort."));
    assert!(seen.recv_timeout(Duration::from_millis(100)).is_err());

    assert_eq!(text(&h), "Le chta dort.\nSuite.\nUn.\nDeux.");
    let file = std::fs::read_to_string(dir.path().join("a.md"))?;
    assert_eq!(file, format!("{TWO}{LIST}"));
    h.event(Event::Text("Oh ".to_owned()));
    h.run_steps(3);
    assert!(text(&h).starts_with("Oh Le chta dort.\n"));
    Ok(())
}

#[test]
fn a_change_is_asked_in_the_users_words_then_differently() -> Res {
    let dir = tempfile::tempdir()?;
    let (address, seen) = serve(Duration::ZERO)?;
    let mut h = open(dir.path(), TWO, Some(&address))?;
    key(&mut h, Key::A, COMMAND);
    let what = "What should be changed in this text?";
    assert!(field(&h, what).is_focused(), "typing goes to the request");
    // Nothing typed is nothing sent.
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert!(seen.recv_timeout(Duration::from_millis(100)).is_err());
    h.event(Event::Text("Fais-en une liste".to_owned()));
    h.run_steps(3);
    key(&mut h, Key::Enter, Modifiers::NONE);
    wait(&mut h, "the answer", |h| shown(h, "Accept"))?;
    let sent = seen.recv()?.1;
    assert_eq!(
        sent,
        "<text>\\nLe **chta** dort.\\n</text>\\n\\nFais-en une liste"
    );
    assert_eq!(text(&h), "Le chta dort.\nSuite.");

    h.get_by_label("Ask differently").click();
    h.run_steps(4);
    assert!(field(&h, what).is_focused());
    h.event(Event::Text(" courte".to_owned()));
    h.run_steps(3);
    key(&mut h, Key::Enter, Modifiers::NONE);
    wait(&mut h, "the answer", |h| shown(h, "Accept"))?;
    assert!(seen.recv()?.1.ends_with("liste courte"));
    key(&mut h, Key::Enter, Modifiers::NONE);
    let md = |h: &H| feuillet_md::write(h.state().view.editor.doc());
    assert!(
        md(&h).ends_with("- Le **chta** dort.\n\nSuite.\n"),
        "{}",
        md(&h)
    );
    key(&mut h, Key::Z, Modifiers::COMMAND);
    assert_eq!(md(&h), TWO);
    Ok(())
}

#[test]
fn questions_follow_each_other_beside_the_document() -> Res {
    let dir = tempfile::tempdir()?;
    let (address, seen) = serve(Duration::ZERO)?;
    let mut h = open(dir.path(), TWO, Some(&address))?;
    palette(&mut h, "Ask a question");
    assert!(shown(
        &h,
        "About the whole document. What do you want to know?"
    ));
    h.event(Event::Text("Qui dort ?".to_owned()));
    h.run_steps(3);
    key(&mut h, Key::Enter, Modifiers::NONE);
    // The whole document is only sent once agreed.
    assert!(shown(&h, "Send it") && seen.recv_timeout(Duration::from_millis(100)).is_err());
    key(&mut h, Key::Enter, Modifiers::NONE);
    wait(&mut h, "the answer", |h| shown(h, "Vu : Qui dort ?"))?;
    assert!(seen.recv()?.1.ends_with("</text>\\n\\nQui dort ?"));

    fill(&mut h, "Ask something more…", "Depuis quand ?");
    key(&mut h, Key::Enter, Modifiers::NONE);
    wait(&mut h, "the next answer", |h| {
        shown(h, "Vu : Depuis quand ?")
    })?;
    assert!(shown(&h, "Vu : Qui dort ?") && shown(&h, "Qui dort ?"));
    assert_eq!(
        seen.recv()?.1,
        "Depuis quand ?",
        "after what was said before"
    );
    assert_eq!(text(&h), "Le chta dort.\nSuite.");
    Ok(())
}

#[test]
fn suggestions_are_taken_one_by_one_or_all_together() -> Res {
    let dir = tempfile::tempdir()?;
    let (address, _seen) = serve(Duration::ZERO)?;
    let md = "Le chta dort, un autre chta mange et le chta gris boit.\n\nFin.\n";
    let mut h = open(dir.path(), md, Some(&address))?;
    let correct = |h: &mut H| -> Res {
        key(h, Key::G, COMMAND);
        wait(h, "the answer", |h| shown(h, "Accept all"))
    };
    let before = text(&h);
    correct(&mut h)?;
    let boxes = h.query_all_by_label("removed: chta, added: chat").count();
    assert_eq!(boxes, 3);
    // Back from the button to the last one, with the keyboard.
    let last = h.query_all_by_label("removed: chta, added: chat").last();
    last.ok_or("a box")?.focus();
    h.run_steps(3);
    key(&mut h, Key::Space, Modifiers::NONE);
    h.get_by_label("Accept 2 of 3").click();
    h.run_steps(4);
    let two = "Le chat dort, un autre chat mange et le chta gris boit.\nFin.";
    assert_eq!(text(&h), two);
    key(&mut h, Key::Z, Modifiers::COMMAND);
    assert_eq!(text(&h), before, "one undo step");

    // None, then only the second one.
    correct(&mut h)?;
    h.get_by_label("Select none").click();
    h.run_steps(4);
    h.get_by_label("Accept 0 of 3").click();
    h.run_steps(4);
    assert!(shown(&h, "Accept 0 of 3"), "there is nothing to accept");
    let second = h.query_all_by_label("removed: chta, added: chat").nth(1);
    second.ok_or("a second box")?.click();
    h.run_steps(4);
    h.get_by_label("Accept 1 of 3").click();
    h.run_steps(4);
    let one = "Le chta dort, un autre chat mange et le chta gris boit.\nFin.";
    assert_eq!(text(&h), one);
    key(&mut h, Key::Z, Modifiers::COMMAND);

    correct(&mut h)?;
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(text(&h), before.replace("chta", "chat"));
    Ok(())
}

#[test]
fn a_text_is_translated_to_the_language_typed_then_to_another() -> Res {
    let dir = tempfile::tempdir()?;
    let (address, seen) = serve(Duration::ZERO)?;
    let mut h = open(dir.path(), TWO, Some(&address))?;
    palette(&mut h, "Translate");
    let what = "Translate this text to which language?";
    assert!(field(&h, what).is_focused(), "typing goes to the language");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert!(seen.recv_timeout(Duration::from_millis(100)).is_err());
    h.event(Event::Text("Hongrois".to_owned()));
    h.run_steps(3);
    key(&mut h, Key::Enter, Modifiers::NONE);
    wait(&mut h, "the answer", |h| shown(h, "Accept"))?;
    assert_eq!(
        seen.recv()?.1,
        "<text>\\nLe **chta** dort.\\n</text>\\n\\nHongrois"
    );
    assert_eq!(text(&h), "Le chta dort.\nSuite.");

    h.get_by_label("Another language").click();
    h.run_steps(4);
    assert!(field(&h, what).is_focused());
    h.event(Event::Text(" ancien".to_owned()));
    h.run_steps(3);
    key(&mut h, Key::Enter, Modifiers::NONE);
    wait(&mut h, "the answer", |h| shown(h, "Accept"))?;
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(text(&h), "Le chta dort. (Hongrois ancien)\nSuite.");
    key(&mut h, Key::Z, Modifiers::COMMAND);
    assert_eq!(text(&h), "Le chta dort.\nSuite.");
    Ok(())
}
