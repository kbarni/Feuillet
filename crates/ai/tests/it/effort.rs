//! How much reasoning is asked for, and what happens with a server that doesn't accept it.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};

use feuillet_ai::{Cancel, Error, Job, KeyStore, Outcome, Passage, Refused, Server, Task, Trouble};
use feuillet_core::{Pos, Selection};
use serde_json::Value;

type Res = Result<(), Box<dyn std::error::Error>>;
/// The `reasoning_effort` of each request received.
type Efforts = Receiver<Option<String>>;

/// Answers every request with what `answer` gives for its `reasoning_effort`: a refusal's status and body, or
/// nothing to accept it. Tells each effort received.
fn serve(
    answer: impl Fn(Option<&str>) -> Option<(u16, &'static str)> + Send + 'static,
) -> Result<(Server, Efforts), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}", listener.local_addr()?);
    let (tx, rx) = channel();
    std::thread::spawn(move || -> std::io::Result<()> {
        for stream in listener.incoming() {
            let mut stream = stream?;
            let mut reader = BufReader::new(stream.try_clone()?);
            let mut len = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line)?;
                if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                    len = n.trim().parse().unwrap_or(0);
                }
                if line.trim().is_empty() {
                    break;
                }
            }
            let mut body = vec![0; len];
            reader.read_exact(&mut body)?;
            let body: Value = serde_json::from_slice(&body)?;
            let effort = body.get("reasoning_effort").and_then(Value::as_str);
            let ok =
                r#"{"choices":[{"message":{"content":"Le chat dort."},"finish_reason":"stop"}]}"#;
            let (status, text) = answer(effort).unwrap_or((200, ok));
            let _ = tx.send(effort.map(str::to_owned));
            write!(
                stream,
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\nconnection: close\r\n\r\n{text}"
            )?;
        }
        Ok(())
    });
    Ok((Server::new(&address, "m").ok_or("a server")?, rx))
}

fn run(task: Task, server: &Server, reasoning: Option<&Refused>) -> Result<Outcome, Trouble> {
    let doc = feuillet_md::read("Le chta dort.\n");
    let sel = Selection::caret(Pos::new(doc.first().id, 0));
    let passage = match task {
        Task::Feedback | Task::Question => Passage::document(&doc),
        Task::Change => Passage::to_change(&doc, sel),
        _ => Passage::new(&doc, sel),
    };
    Job {
        task,
        passage: passage.ok_or(Trouble::Unusable)?,
        request: "Quoi ?".to_owned(),
        earlier: Vec::new(),
        language: "fr".to_owned(),
        server: server.clone(),
        keys: KeyStore::Memory(Default::default()),
        environment: None,
        reasoning: reasoning.cloned(),
        cancel: Cancel::default(),
    }
    .run()
}

fn efforts(seen: &Efforts) -> Vec<String> {
    let all = seen.try_iter();
    all.map(|e| e.unwrap_or_else(|| "default".to_owned()))
        .collect()
}

#[test]
fn quick_tasks_reason_less_than_those_about_the_whole_text() -> Res {
    let (server, seen) = serve(|_| None)?;
    let refused = Refused::default();
    for (task, effort) in [
        (Task::Correct, "none"),
        (Task::Reformulate, "none"),
        (Task::Translate, "none"),
        (Task::Develop, "low"),
        (Task::Change, "low"),
        (Task::Question, "default"),
        (Task::Feedback, "default"),
    ] {
        assert!(run(task, &server, Some(&refused)).is_ok(), "{task:?}");
        assert_eq!(efforts(&seen), [effort], "{task:?}");
        // The user can leave it to the model.
        assert!(run(task, &server, None).is_ok(), "{task:?}");
        assert_eq!(efforts(&seen), ["default"], "{task:?}");
    }
    Ok(())
}

#[test]
fn what_a_server_refuses_is_asked_once() -> Res {
    let refused = Refused::default();
    let (server, seen) = serve(|e| {
        (e == Some("none")).then_some((
            400,
            r#"{"error":{"message":"Unsupported value: 'none'","param":"reasoning_effort"}}"#,
        ))
    })?;
    assert!(run(Task::Correct, &server, Some(&refused)).is_ok());
    assert_eq!(efforts(&seen), ["none", "low"]);
    assert!(run(Task::Correct, &server, Some(&refused)).is_ok());
    assert_eq!(efforts(&seen), ["low"]);

    // Nothing about reasoning is accepted, and the error has another form.
    let (server, seen) = serve(|e| {
        e.map(|_| {
            (
                422,
                r#"{"detail":[{"loc":["body","reasoning_effort"],"msg":"Extra inputs"}]}"#,
            )
        })
    })?;
    assert!(run(Task::Correct, &server, Some(&refused)).is_ok());
    assert_eq!(efforts(&seen), ["none", "low", "default"]);
    assert!(run(Task::Develop, &server, Some(&refused)).is_ok());
    assert_eq!(efforts(&seen), ["default"]);
    Ok(())
}

#[test]
fn another_error_is_told_without_sending_the_text_again() -> Res {
    for (status, body) in [
        (400, r#"{"error":{"message":"The text is too long"}}"#),
        (429, r#"{"error":{"message":"No credit for reasoning"}}"#),
        (500, ""),
    ] {
        let (server, seen) = serve(move |_| Some((status, body)))?;
        let out = run(Task::Correct, &server, Some(&Refused::default()));
        let Err(Trouble::Server(Error::Refused(..) | Error::Busy(_))) = out else {
            return Err(format!("{status}: {out:?}").into());
        };
        assert_eq!(efforts(&seen), ["none"], "{status}");
    }
    Ok(())
}
