//! The writing assistant from the keyboard, with a server written here: nothing is sent without the user's
//! doing, and nothing changes before they accept it.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};

use feuillet_ai::KeyStore;

use super::*;

/// A server that corrects "chta", adds a paragraph to an idea to develop, and answers after `delay`. Gives
/// each request's head and body.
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
            let body = String::from_utf8_lossy(&body).into_owned();
            let text = sent(&body);
            let mut answer = free(&body, &text).unwrap_or_else(|| text.replace("chta", "chat"));
            if body.contains("Develop its idea") {
                answer.push_str("\\n\\nEt plus.");
            }
            let _ = tx.send((head, body));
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

/// The user's message: the last string of the body. It holds nothing to unescape but \n.
fn sent(body: &str) -> String {
    let text = body.rsplit_once("\"content\":\"").map_or("", |(_, t)| t);
    text.split_once("\"}").map_or("", |(t, _)| t).to_owned()
}

const TWO: &str = "---\ntitle: Privé\nlang: fr\n---\n\nLe **chta** dort.\n\nSuite.\n";
const LIMIT: Duration = Duration::from_secs(20);
const QUIET: Duration = Duration::from_millis(80);

/// A document and an assistant whose server was typed in the settings.
fn with_server(files: &[(&str, &str)], address: &str) -> Result<Bench, Box<dyn Error>> {
    let mut b = Bench::sized(files, 100, 30)?;
    b.app
        .set_assistant_keys(KeyStore::Memory(Default::default()), None);
    b.command("Settings…");
    b.key(KeyCode::End);
    b.key(KeyCode::Enter);
    b.key(KeyCode::Enter);
    b.type_text(address);
    b.key(KeyCode::Enter);
    b.key(KeyCode::Down);
    b.key(KeyCode::Enter);
    b.type_text("small\n");
    b.key(KeyCode::Esc);
    Ok(b)
}

fn prefs(b: &Bench) -> String {
    std::fs::read_to_string(b.dir.path().join("prefs")).unwrap_or_default()
}

#[test]
fn an_answer_is_shown_then_accepted_as_one_undo_step() -> Res {
    let (address, seen) = serve(Duration::ZERO)?;
    let mut b = with_server(&[("a.md", TWO)], &address)?;
    b.alt('g');
    b.until(|b| b.shows("Accept"));
    let (head, body) = seen.recv_timeout(LIMIT)?;
    assert_eq!(sent(&body), "Le **chta** dort.");
    assert!(!head.to_lowercase().contains("authorization"), "no key");
    // Neither the document's name nor its properties.
    assert!(!body.contains("Privé") && !body.contains("a.md"), "{body}");
    // The user sees who answered, and nothing has changed yet.
    let host = address.trim_start_matches("http://");
    assert!(
        b.shows(host.trim_end_matches("/v1")) && b.shows("chat"),
        "{}",
        b.screen()
    );
    assert_eq!(b.text(), TWO);

    b.key(KeyCode::Enter);
    assert_eq!(b.text(), TWO.replace("chta", "chat"));
    assert!(!b.shows("Accept"));
    b.ctrl('z');
    assert_eq!(b.text(), TWO);
    assert!(seen.recv_timeout(QUIET).is_err(), "one request");
    Ok(())
}

#[test]
fn escape_rejects_an_answer_or_stops_waiting_for_it() -> Res {
    let (address, seen) = serve(Duration::from_millis(150))?;
    let mut b = with_server(&[("a.md", TWO)], &address)?;
    b.alt('g');
    seen.recv_timeout(LIMIT)?;
    assert!(b.shows("Waiting"), "{}", b.screen());
    // Enter does nothing here: the answer could come just before it.
    b.key(KeyCode::Enter);
    assert!(b.shows("Waiting"));
    b.key(KeyCode::Esc);
    std::thread::sleep(Duration::from_millis(250));
    b.wait(0.1);
    assert!(!b.shows("Accept") && !b.shows("Waiting"));

    b.alt('g');
    b.until(|b| b.shows("Accept"));
    b.key(KeyCode::Esc);
    assert_eq!(b.text(), TWO);
    b.type_text("Oh ");
    assert!(b.text().contains("Oh Le"), "{}", b.text());
    Ok(())
}

#[test]
fn an_answer_for_a_text_changed_meanwhile_can_only_be_copied() -> Res {
    let (address, seen) = serve(Duration::from_millis(300))?;
    let mut b = with_server(&[("a.md", TWO)], &address)?;
    b.alt('g');
    seen.recv_timeout(LIMIT)?;
    // Another program writes the file.
    b.wait(5.0);
    let other = TWO.replace("dort", "mange");
    std::fs::write(b.path("a.md"), &other)?;
    b.until(|b| b.text() == other);
    b.until(|b| b.shows("Copy the answer"));
    assert!(!b.shows("Accept"), "{}", b.screen());
    b.key(KeyCode::Enter);
    assert_eq!(b.app.clipboard.read(), "Le **chat** dort.");
    assert_eq!(b.text(), other);
    Ok(())
}

#[test]
fn a_whole_document_is_sent_after_asking_once() -> Res {
    let (address, seen) = serve(Duration::ZERO)?;
    let mut b = with_server(&[("a.md", TWO)], &address)?;
    b.ctrl('a');
    b.alt('g');
    assert!(b.shows("Send it"), "{}", b.screen());
    // Enter alone cancels: the command's key pressed twice sends nothing.
    b.key(KeyCode::Enter);
    assert!(!b.shows("Send it"));
    assert!(seen.recv_timeout(QUIET).is_err());

    b.alt('g');
    b.key(KeyCode::Left);
    b.key(KeyCode::Enter);
    b.until(|b| b.shows("Accept"));
    let (_, body) = seen.recv_timeout(LIMIT)?;
    assert_eq!(sent(&body), "Le **chta** dort.\\n\\nSuite.");
    b.key(KeyCode::Esc);
    b.alt('g');
    b.until(|b| b.shows("Accept"));
    assert!(prefs(&b).contains(address.trim_end_matches("/v1")));
    Ok(())
}

#[test]
fn feedback_is_read_again_without_asking_again_and_changes_nothing() -> Res {
    let (address, seen) = serve(Duration::ZERO)?;
    let text = format!("{TWO}\n1. Un.\n2. Deux.\n");
    let files = [("a.md", text.as_str()), ("b.md", "")];
    let mut b = with_server(&files, &address)?;
    b.command("Give feedback");
    // All the document is sent: asked first, with nothing selected too.
    assert!(b.shows("Send it") && seen.recv_timeout(QUIET).is_err());
    b.key(KeyCode::Left);
    b.key(KeyCode::Enter);
    b.until(|b| b.shows("Feedback of"));
    seen.recv_timeout(LIMIT)?;
    assert!(
        b.shows("Le chat dort.") && b.shows("2. Deux."),
        "{}",
        b.screen()
    );
    b.key(KeyCode::Right);
    b.key(KeyCode::Enter);
    assert!(b.app.clipboard.read().contains("Le **chat** dort."));
    b.key(KeyCode::Esc);
    assert_eq!(b.text(), text);
    b.type_text("Oh ");
    b.command("Give feedback");
    assert!(b.shows("Feedback of") && b.shows("Le chat dort."));
    assert!(seen.recv_timeout(QUIET).is_err(), "nothing sent again");
    b.key(KeyCode::Esc);
    // It goes with the document.
    let (first, other) = (b.path("a.md"), b.path("b.md"));
    b.app.open(&other, b.now);
    b.app.open(&first, b.now);
    b.command("Give feedback");
    assert!(!b.shows("Feedback of"), "{}", b.screen());
    Ok(())
}

#[test]
fn an_idea_is_developed_with_the_mouse() -> Res {
    let (address, _seen) = serve(Duration::ZERO)?;
    let mut b = with_server(&[("a.md", TWO)], &address)?;
    b.command("Develop this idea");
    b.until(|b| b.shows("Accept"));
    let (x, y) = b.find("Accept")?;
    b.click(x, y);
    assert!(
        b.text()
            .ends_with("Le **chat** dort.\n\nEt plus.\n\nSuite.\n"),
        "{}",
        b.text()
    );
    Ok(())
}

#[test]
fn without_a_server_the_command_opens_its_settings() -> Res {
    let (address, seen) = serve(Duration::ZERO)?;
    let mut b = Bench::sized(&[("a.md", TWO)], 100, 30)?;
    b.app
        .set_assistant_keys(KeyStore::Memory(Default::default()), None);
    b.alt('g');
    assert!(b.shows("Server address"), "{}", b.screen());
    // An address that is refused is explained, and not kept: it can hold a password.
    b.key(KeyCode::Enter);
    b.type_text("https://me:secret@example.org\n");
    assert!(b.shows("Leave the user name and password out"));
    assert!(!prefs(&b).contains("secret"));
    // One that isn't encrypted is accepted, with a warning.
    b.ctrl('u');
    b.type_text("http://192.0.2.1:11434\n");
    assert!(
        b.shows("Not encrypted: others on the network"),
        "{}",
        b.screen()
    );
    assert!(b.shows("API key (optional)"));
    b.key(KeyCode::Enter);
    b.ctrl('u');
    b.type_text(&address);
    b.key(KeyCode::Enter);
    b.key(KeyCode::Down);
    b.key(KeyCode::Enter);
    b.type_text("small\n");
    b.until(|b| b.shows("none"));
    b.key(KeyCode::Down);
    b.key(KeyCode::Enter);
    b.type_text("sk-test");
    assert!(b.shows("•••••••") && !b.shows("sk-test"), "{}", b.screen());
    assert!(!format!("{:?}", b.app).contains("sk-test"));
    b.key(KeyCode::Enter);
    b.until(|b| b.shows("in the system's keyring"));
    assert!(prefs(&b).contains("assistant-model=small") && !prefs(&b).contains("sk-test"));
    assert!(
        seen.recv_timeout(QUIET).is_err(),
        "nothing sent by the settings"
    );
    b.key(KeyCode::Esc);

    b.alt('g');
    b.until(|b| b.shows("Accept"));
    let (head, body) = seen.recv_timeout(LIMIT)?;
    assert!(head.contains("Bearer sk-test") && body.contains("reasoning_effort"));
    b.key(KeyCode::Esc);

    // How much the model reasons can be left to it.
    b.command("Settings…");
    b.key(KeyCode::End);
    b.key(KeyCode::Enter);
    b.key(KeyCode::End);
    b.key(KeyCode::Up);
    b.key(KeyCode::Enter);
    assert!(b.shows("the model's default"), "{}", b.screen());
    b.key(KeyCode::Esc);
    b.alt('g');
    b.until(|b| b.shows("Accept"));
    let (_, body) = seen.recv_timeout(LIMIT)?;
    assert!(!body.contains("reasoning_effort"), "{body}");
    b.key(KeyCode::Esc);

    // Forgetting the server turns the assistant off and deletes the key.
    b.command("Settings…");
    b.key(KeyCode::End);
    b.key(KeyCode::Enter);
    b.key(KeyCode::End);
    b.key(KeyCode::Enter);
    b.wait(0.1);
    assert!(!prefs(&b).contains("assistant"), "{}", prefs(&b));
    b.key(KeyCode::Home);
    b.key(KeyCode::Enter);
    b.type_text(&address);
    b.key(KeyCode::Enter);
    b.until(|b| b.shows("none"));
    Ok(())
}

#[test]
fn a_long_answer_is_read_to_its_end_in_any_window() -> Res {
    let (address, _seen) = serve(Duration::ZERO)?;
    let words: String = (0..400).map(|i| format!("mot{i} ")).collect();
    let text = format!("{words}chta fin.\n\nSuite.\n");
    for (w, h) in [(100, 30), (40, 12), (12, 6), (3, 2)] {
        let mut b = with_server(&[("a.md", &text)], &address)?;
        b.terminal = {
            let Ok(t) = Terminal::new(TestBackend::new(w, h));
            t
        };
        b.alt('g');
        let start = b.now;
        while b.now < start + 40.0 && !b.shows("Accept") && w > 12 {
            std::thread::sleep(Duration::from_millis(2));
            b.wait(0.01);
        }
        b.key(KeyCode::End);
        if w > 12 {
            assert!(b.shows("fin.") && b.shows("Accept"), "{}", b.screen());
        }
        b.key(KeyCode::Up);
        b.key(KeyCode::Esc);
        assert_eq!(b.text(), text);
    }
    Ok(())
}

#[test]
fn a_change_is_asked_in_the_users_words_then_differently() -> Res {
    let (address, seen) = serve(Duration::ZERO)?;
    let mut b = with_server(&[("a.md", TWO)], &address)?;
    b.alt('a');
    assert!(
        b.shows("What should be changed in this text?"),
        "{}",
        b.screen()
    );
    b.key(KeyCode::Enter);
    assert!(seen.recv_timeout(QUIET).is_err(), "nothing typed");
    b.type_text("Une liste\n");
    b.until(|b| b.shows("Accept"));
    let (_, body) = seen.recv_timeout(LIMIT)?;
    assert!(sent(&body).ends_with("</text>\\n\\nUne liste"), "{body}");
    assert!(!body.contains("Privé"));
    b.key(KeyCode::Right);
    b.key(KeyCode::Enter);
    b.type_text(" courte\n");
    b.until(|b| b.shows("Accept"));
    assert!(sent(&seen.recv_timeout(LIMIT)?.1).ends_with("Une liste courte"));
    b.key(KeyCode::Enter);
    assert!(
        b.text().ends_with("- Le **chta** dort.\n\nSuite.\n"),
        "{}",
        b.text()
    );
    b.ctrl('z');
    assert_eq!(b.text(), TWO);
    Ok(())
}

#[test]
fn questions_follow_each_other() -> Res {
    let (address, seen) = serve(Duration::ZERO)?;
    let mut b = with_server(&[("a.md", TWO)], &address)?;
    b.command("Ask a question");
    b.type_text("Qui dort ?\n");
    // The whole document is only sent once agreed.
    assert!(b.shows("Send it") && seen.recv_timeout(QUIET).is_err());
    b.key(KeyCode::Left);
    b.key(KeyCode::Enter);
    b.until(|b| b.shows("Vu : Qui dort ?"));
    seen.recv_timeout(LIMIT)?;
    assert!(b.shows("Answers of"), "{}", b.screen());
    b.key(KeyCode::Right);
    b.key(KeyCode::Right);
    b.key(KeyCode::Enter);
    b.type_text("Depuis quand ?\n");
    b.until(|b| b.shows("Vu : Depuis quand ?"));
    let (_, body) = seen.recv_timeout(LIMIT)?;
    assert_eq!(sent(&body), "Depuis quand ?");
    assert!(
        body.contains("Qui dort ?") && body.contains("\"assistant\""),
        "{body}"
    );
    b.key(KeyCode::Esc);
    assert_eq!(b.text(), TWO);
    Ok(())
}

#[test]
fn suggestions_are_taken_one_by_one_or_all_together() -> Res {
    let (address, _seen) = serve(Duration::ZERO)?;
    let md = "Le chta dort, un autre chta mange et le chta gris boit.\n\nFin.\n";
    let mut b = with_server(&[("a.md", md)], &address)?;
    b.alt('g');
    b.until(|b| b.shows("Accept all"));
    b.key(KeyCode::Down);
    b.key(KeyCode::Char(' '));
    assert!(
        b.shows("› [ ]") && b.shows("Accept 2 of 3"),
        "{}",
        b.screen()
    );
    b.key(KeyCode::Enter);
    let two = "Le chat dort, un autre chta mange et le chat gris boit.\n\nFin.\n";
    assert_eq!(b.text(), two);
    b.ctrl('z');
    assert_eq!(b.text(), md, "one undo step");

    // None, then the last one with the mouse.
    b.alt('g');
    b.until(|b| b.shows("Accept all"));
    b.key(KeyCode::Char('a'));
    b.key(KeyCode::Enter);
    assert!(b.shows("Accept 0 of 3"), "there is nothing to accept");
    assert_eq!(b.text(), md);
    let screen = b.screen();
    let rows = screen
        .lines()
        .enumerate()
        .filter(|(_, l)| l.contains("[ ]"));
    let (y, line) = rows.last().ok_or("a suggestion")?;
    let x = line.split("[ ]").next().map_or(0, |l| l.chars().count());
    b.click(u16::try_from(x)? + 1, u16::try_from(y)?);
    b.key(KeyCode::Enter);
    assert_eq!(b.text(), md.replace("chta gris", "chat gris"));
    b.ctrl('z');

    b.alt('g');
    b.until(|b| b.shows("Accept all"));
    b.key(KeyCode::Enter);
    assert_eq!(b.text(), md.replace("chta", "chat"));
    Ok(())
}

#[test]
fn the_suggestion_the_arrows_are_on_is_always_in_view() -> Res {
    let (address, _seen) = serve(Duration::ZERO)?;
    let md: String = (0..40).map(|i| format!("mot{i} chta, ")).collect();
    let mut b = with_server(&[("a.md", &format!("{md}fin.\n\nSuite.\n"))], &address)?;
    b.alt('g');
    b.until(|b| b.shows("Accept all"));
    for i in 0..39 {
        assert!(b.shows("› [x]"), "{i}: {}", b.screen());
        b.key(KeyCode::Down);
    }
    assert!(b.shows("› [x]") && b.shows("fin."), "{}", b.screen());
    b.key(KeyCode::Home);
    assert!(b.shows("› [x]") && b.shows("mot0 "), "{}", b.screen());
    Ok(())
}

#[test]
fn a_text_is_translated_to_the_language_typed() -> Res {
    let (address, seen) = serve(Duration::ZERO)?;
    let mut b = with_server(&[("a.md", TWO)], &address)?;
    b.command("Translate…");
    assert!(
        b.shows("Translate this text to which language?"),
        "{}",
        b.screen()
    );
    b.key(KeyCode::Enter);
    assert!(seen.recv_timeout(QUIET).is_err(), "nothing typed");
    b.type_text("Hongrois\n");
    b.until(|b| b.shows("Accept"));
    assert!(b.shows("Another language"), "{}", b.screen());
    let (_, body) = seen.recv_timeout(LIMIT)?;
    assert!(sent(&body).ends_with("</text>\\n\\nHongrois"), "{body}");
    assert_eq!(b.text(), TWO);
    b.key(KeyCode::Enter);
    assert_eq!(b.text(), TWO.replace("dort.", "dort. (Hongrois)"));
    b.ctrl('z');
    assert_eq!(b.text(), TWO);
    Ok(())
}
