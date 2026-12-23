//! One request, exactly what it holds, and every way it can go wrong.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use feuillet_ai::{Cancel, Error, Key, Server, Task, ask};

type Res = Result<(), Box<dyn std::error::Error>>;

/// Answers one request with `answer`, then keeps the connection open if `hang`. Gives the request's head
/// and body, then a message when the client has gone.
fn serve(answer: String, hang: bool) -> std::io::Result<(Server, Receiver<String>)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}", listener.local_addr()?);
    let (tx, rx) = channel();
    std::thread::spawn(move || -> std::io::Result<()> {
        let (stream, _) = listener.accept()?;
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
        let _ = tx.send(head);
        let _ = tx.send(String::from_utf8_lossy(&body).into_owned());
        let mut stream = stream;
        stream.write_all(answer.as_bytes())?;
        // One more word at a time, until nobody reads.
        if hang {
            while stream.write_all(chunk("x", None).as_bytes()).is_ok() {
                std::thread::sleep(Duration::from_millis(5));
            }
            let _ = tx.send("gone".to_owned());
        }
        Ok(())
    });
    let server = Server::new(&address, "small-model");
    Ok((server.ok_or(std::io::ErrorKind::InvalidInput)?, rx))
}

fn head(status: &str, kind: &str) -> String {
    format!("HTTP/1.1 {status}\r\ncontent-type: {kind}\r\nconnection: close\r\n\r\n")
}

fn chunk(text: &str, reason: Option<&str>) -> String {
    let c = serde_json::json!({"choices": [{"delta": {"content": text}, "finish_reason": reason}]});
    format!("data: {c}\n\n")
}

fn stream(chunks: &[String]) -> String {
    head("200 OK", "text/event-stream") + &chunks.concat()
}

fn correct(server: &Server, key: Option<&Key>) -> Result<String, Error> {
    ask(
        server,
        key,
        Task::Correct,
        "Les chat dort.",
        "fr",
        &Cancel::default(),
    )
}

#[test]
fn a_request_holds_the_text_its_language_and_nothing_else() -> Res {
    let answer = stream(&[
        ": a comment\n\n".to_owned(),
        chunk("Les chats ", None),
        chunk("dorment.", None),
        chunk("", Some("stop")),
        "data: [DONE]\n\n".to_owned(),
    ]);
    let (server, seen) = serve(answer, false)?;
    let key = Key::new("sk-test");
    assert_eq!(
        correct(&server, key.as_ref()).as_deref(),
        Ok("Les chats dorment.")
    );

    let head = seen.recv()?;
    assert!(head.starts_with("POST /v1/chat/completions "), "{head}");
    let mut names: Vec<String> = head
        .lines()
        .skip(1)
        .filter_map(|l| Some(l.split_once(':')?.0.to_lowercase()))
        .collect();
    names.sort();
    let expected = [
        "accept",
        "authorization",
        "content-length",
        "content-type",
        "host",
        "user-agent",
    ];
    // Compression is an offer of the client's, not information.
    names.retain(|n| n != "accept-encoding");
    assert_eq!(names, expected);
    assert!(head.contains("Bearer sk-test"));

    let body: serde_json::Value = serde_json::from_str(&seen.recv()?)?;
    let fields: Vec<&String> = body.as_object().ok_or("an object")?.keys().collect();
    assert_eq!(fields, ["messages", "model", "stream"], "no tools");
    assert_eq!(body["model"], "small-model");
    let messages = body["messages"].as_array().ok_or("a list")?;
    assert_eq!(messages.len(), 2);
    assert!(
        messages[0]["content"]
            .as_str()
            .is_some_and(|s| s.contains("\"fr\""))
    );
    assert_eq!(messages[1]["content"], "Les chat dort.");
    Ok(())
}

#[test]
fn an_answer_sent_whole_or_with_its_reasoning_is_read() -> Res {
    let whole = r#"{"choices":[{"message":{"content":"Bien."},"finish_reason":"stop"}]}"#;
    let (server, seen) = serve(head("200 OK", "application/json") + whole, false)?;
    assert_eq!(correct(&server, None).as_deref(), Ok("Bien."));
    assert!(!seen.recv()?.to_lowercase().contains("authorization"));

    let answer = stream(&[chunk("<think>Hm.</think>\n\nBien.", Some("stop"))]);
    let (server, _seen) = serve(answer, false)?;
    assert_eq!(correct(&server, None).as_deref(), Ok("Bien."));
    Ok(())
}

#[test]
fn an_answer_that_is_not_complete_is_never_used() -> Res {
    for (what, chunks) in [
        ("too long", vec![chunk("Les", Some("length"))]),
        ("filtered", vec![chunk("Les", Some("content_filter"))]),
        ("connection lost", vec![chunk("Les", None)]),
        ("still thinking", vec![chunk("<think>Les", Some("stop"))]),
    ] {
        let (server, _seen) = serve(stream(&chunks), false)?;
        assert_eq!(correct(&server, None), Err(Error::Cut), "{what}");
    }
    let (server, _seen) = serve(stream(&[chunk(" ", Some("stop"))]), false)?;
    assert_eq!(correct(&server, None), Err(Error::NoAnswer));
    let (server, _seen) = serve(head("200 OK", "text/html") + "<p>Hello</p>", false)?;
    assert!(correct(&server, None).is_err());
    Ok(())
}

#[test]
fn errors_say_what_the_server_said() -> Res {
    let error = r#"{"error":{"message":"No such\nmodel"}}"#;
    let said = || "No such model".to_owned();
    for (status, expected) in [
        ("401 Unauthorized", Error::Key),
        ("404 Not Found", Error::NotFound(said())),
        ("429 Too Many Requests", Error::Busy(said())),
        ("500 Oops", Error::Refused(500, said())),
    ] {
        let (server, _seen) = serve(head(status, "application/json") + error, false)?;
        assert_eq!(correct(&server, None), Err(expected), "{status}");
    }
    let (server, _seen) = serve(stream(&[format!("data: {error}\n\n")]), false)?;
    assert_eq!(correct(&server, None), Err(Error::Refused(200, said())));

    // Nobody there any more.
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}", listener.local_addr()?);
    drop(listener);
    let server = Server::new(&address, "m").ok_or("a server")?;
    assert!(matches!(correct(&server, None), Err(Error::Unreachable(_))));
    Ok(())
}

#[test]
fn a_redirection_is_not_followed() -> Res {
    let (other, seen) = serve(stream(&[chunk("Non.", Some("stop"))]), false)?;
    let to = format!("http://{}/v1/chat/completions", other.address.host());
    for status in ["302 Found", "307 Temporary Redirect"] {
        let answer = format!("HTTP/1.1 {status}\r\nlocation: {to}\r\ncontent-length: 0\r\n\r\n");
        let (server, _seen) = serve(answer, false)?;
        assert_eq!(correct(&server, None), Err(Error::Moved), "{status}");
    }
    assert!(seen.recv_timeout(Duration::from_millis(100)).is_err());
    Ok(())
}

#[test]
fn cancelling_closes_the_connection() -> Res {
    let (server, seen) = serve(stream(&[chunk("Les", None)]), true)?;
    let cancel = Cancel::default();
    let asked = {
        let cancel = cancel.clone();
        std::thread::spawn(move || ask(&server, None, Task::Correct, "Les", "fr", &cancel))
    };
    seen.recv()?;
    seen.recv()?;
    cancel.cancel();
    assert_eq!(asked.join().map_err(|_| "panicked")?, Err(Error::Cancelled));
    assert_eq!(seen.recv_timeout(Duration::from_secs(20))?, "gone");
    Ok(())
}
