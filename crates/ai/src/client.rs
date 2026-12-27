//! The request to an OpenAI-compatible chat API, and its answer. The answer is read as it is written, so
//! that cancelling closes the connection (when the server next sends something) and the server stops.

use std::io::{BufRead, BufReader, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use ureq::tls::{RootCerts, TlsConfig};

use crate::effort::{Effort, Refused};
use crate::key::Key;
use crate::server::Server;
use crate::task::Task;

/// What a request says it comes from.
const AGENT: &str = "Feuillet";
const CONNECT: Duration = Duration::from_secs(20);
/// The longest silence accepted: a server on this computer may have to load the model first.
const SILENCE: Duration = Duration::from_secs(300);
/// The longest answer read.
const MAX_ANSWER: u64 = 16 * 1024 * 1024;
const MAX_ERROR: u64 = 64 * 1024;

/// Stops a request from another thread. Clones stop the same one.
#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Cancelled,
    /// No connection, or it broke.
    Unreachable(String),
    TimedOut,
    /// The server wants a key, or another one.
    Key,
    /// No API at this address, or no such model.
    NotFound(String),
    /// Too many requests, or no credit left.
    Busy(String),
    /// The server sends to another address, which is not followed.
    Moved,
    /// Another error of the server's: its status, and what it says.
    Refused(u16, String),
    /// The answer stops before its end.
    Cut,
    /// Not the answer of a chat API, or an empty one.
    NoAnswer,
}

#[derive(Serialize)]
pub(crate) struct Message<'a> {
    role: &'static str,
    content: &'a str,
}

impl<'a> Message<'a> {
    pub(crate) fn system(content: &'a str) -> Self {
        Self {
            role: "system",
            content,
        }
    }

    pub(crate) fn user(content: &'a str) -> Self {
        Self {
            role: "user",
            content,
        }
    }

    pub(crate) fn assistant(content: &'a str) -> Self {
        Self {
            role: "assistant",
            content,
        }
    }
}

/// Everything a request holds.
#[derive(Serialize)]
struct Body<'a> {
    model: &'a str,
    messages: &'a [Message<'a>],
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning_effort: Option<&'static str>,
}

/// Why a request gave nothing.
struct Failure {
    error: Error,
    /// The server may not accept what the request says about reasoning.
    reasoning: bool,
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self {
            error,
            reasoning: false,
        }
    }
}

#[derive(Deserialize)]
struct Chunk {
    #[serde(default)]
    choices: Vec<Choice>,
    #[serde(default)]
    error: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct Choice {
    /// `delta` in a stream, `message` in an answer sent whole.
    #[serde(default, alias = "message")]
    delta: Delta,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Default, Deserialize)]
struct Delta {
    #[serde(default)]
    content: Option<String>,
}

/// Sends `text` to the server and waits for its whole answer. The model reasons as much as it does by default.
pub fn ask(
    server: &Server,
    key: Option<&Key>,
    task: Task,
    text: &str,
    language: &str,
    cancel: &Cancel,
) -> Result<String, Error> {
    let instructions = task.instructions(language, false);
    let messages = [Message::system(&instructions), Message::user(text)];
    send(server, key, &messages, None, cancel).map_err(|f| f.error)
}

/// Sends these messages and waits for the whole answer. The model is asked to reason as the task needs;
/// a server that refuses that is asked again with less of it said.
pub(crate) fn ask_for(
    task: Task,
    server: &Server,
    key: Option<&Key>,
    messages: &[Message<'_>],
    refused: Option<&Refused>,
    cancel: &Cancel,
) -> Result<String, Error> {
    let efforts = refused.map_or_else(|| vec![None], |r| r.to_try(task, server));
    let mut refusals = Vec::new();
    for effort in efforts {
        match (effort, send(server, key, messages, effort, cancel)) {
            (Some(e), Err(f)) if f.reasoning => refusals.push(e),
            (_, Ok(answer)) => {
                // Only now is it sure that this was what the server refused.
                if let Some(refused) = refused {
                    refusals.into_iter().for_each(|e| refused.add(server, e));
                }
                return Ok(answer);
            }
            (_, Err(f)) => return Err(f.error),
        }
    }
    Err(Error::NoAnswer)
}

/// One request with these messages; waits for the whole answer.
fn send(
    server: &Server,
    key: Option<&Key>,
    messages: &[Message<'_>],
    effort: Option<Effort>,
    cancel: &Cancel,
) -> Result<String, Failure> {
    let body = serde_json::to_string(&Body {
        model: &server.model,
        messages,
        stream: true,
        reasoning_effort: effort.map(Effort::value),
    })
    .map_err(|_| Error::NoAnswer)?;
    if cancel.is_cancelled() {
        return Err(Error::Cancelled.into());
    }
    let mut request = agent(server)
        .post(server.address.endpoint())
        .header("content-type", "application/json");
    if let Some(key) = key {
        request = request.header("authorization", key.bearer());
    }
    let response = request.send(body).map_err(network)?;
    if cancel.is_cancelled() {
        return Err(Error::Cancelled.into());
    }
    let status = response.status().as_u16();
    let whole = response.body().mime_type() == Some("application/json");
    let limit = if status == 200 { MAX_ANSWER } else { MAX_ERROR };
    let mut reader = BufReader::new(response.into_body().into_reader().take(limit));
    if status != 200 {
        return Err(refusal(status, reader));
    }
    let mut answer = Answer::default();
    if whole {
        let mut text = String::new();
        reader.read_to_string(&mut text).map_err(broken)?;
        answer.take(&text)?;
    } else {
        let mut line = String::new();
        while !answer.done {
            line.clear();
            let n = reader.read_line(&mut line).map_err(broken)?;
            if cancel.is_cancelled() {
                return Err(Error::Cancelled.into());
            }
            if n == 0 {
                break;
            }
            // Blank lines, comments and event names are nothing to us.
            match line.trim().strip_prefix("data:").map(str::trim) {
                Some("[DONE]") => answer.done = true,
                Some(data) if !data.is_empty() => answer.take(data)?,
                _ => {}
            }
        }
    }
    Ok(answer.finish()?)
}

fn agent(server: &Server) -> ureq::Agent {
    // The system's own certificates decide which servers are trusted.
    let tls = TlsConfig::builder()
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .build();
    let mut config = ureq::Agent::config_builder()
        .user_agent(AGENT)
        .timeout_connect(Some(CONNECT))
        .timeout_per_read(Some(SILENCE))
        // Only to the server the user chose: a redirection is an error.
        .max_redirects(0)
        .http_status_as_error(false)
        .tls_config(tls);
    if server.address.is_local() || server.address.is_exposed() {
        // A proxy would receive the text, unencrypted.
        config = config.proxy(None);
    }
    config.build().new_agent()
}

/// An answer being put together.
#[derive(Default)]
struct Answer {
    text: String,
    /// Why the model stopped.
    reason: Option<String>,
    done: bool,
}

impl Answer {
    fn take(&mut self, data: &str) -> Result<(), Error> {
        let chunk: Chunk = serde_json::from_str(data).map_err(|_| Error::NoAnswer)?;
        if let Some(e) = chunk.error {
            return Err(Error::Refused(200, said(&e)));
        }
        if let Some(choice) = chunk.choices.into_iter().next() {
            self.text
                .push_str(choice.delta.content.as_deref().unwrap_or_default());
            if choice.finish_reason.is_some() {
                self.reason = choice.finish_reason;
            }
        }
        Ok(())
    }

    /// The text, if the model wrote all of it.
    fn finish(self) -> Result<String, Error> {
        match self.reason.as_deref() {
            Some("stop") => {}
            None if self.done => {}
            _ => return Err(Error::Cut),
        }
        // Some servers leave the model's reasoning in its answer.
        let text = self.text.trim_start();
        let text = match text.strip_prefix("<think>") {
            Some(rest) => rest.split_once("</think>").ok_or(Error::Cut)?.1,
            None => text,
        };
        match text.trim() {
            "" => Err(Error::NoAnswer),
            text => Ok(text.to_owned()),
        }
    }
}

fn refusal(status: u16, mut reader: impl Read) -> Failure {
    let mut text = Vec::new();
    // What could be read of it is enough.
    let _ = reader.read_to_end(&mut text);
    let said = serde_json::from_slice::<serde_json::Value>(&text)
        .ok()
        .and_then(|v| v.get("error").map(said))
        .unwrap_or_default();
    // Each server has its own words for it: "does not support thinking", "reasoning_effort"…
    let words = String::from_utf8_lossy(&text).to_lowercase();
    let named = words.contains("reasoning") || words.contains("think");
    let reasoning = matches!(status, 400 | 422) && (named || said.is_empty());
    let error = match status {
        300..=399 => Error::Moved,
        401 | 403 => Error::Key,
        404 => Error::NotFound(said),
        402 | 429 => Error::Busy(said),
        _ => Error::Refused(status, said),
    };
    Failure { error, reasoning }
}

/// The message of an `error` field, on one short line.
fn said(error: &serde_json::Value) -> String {
    let message = error.get("message").unwrap_or(error);
    let text = message.as_str().unwrap_or_default();
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").chars().take(300).collect()
}

fn network(e: ureq::Error) -> Error {
    match e {
        ureq::Error::Timeout(_) => Error::TimedOut,
        ureq::Error::Io(e) => broken(e),
        e => Error::Unreachable(e.to_string()),
    }
}

fn broken(e: std::io::Error) -> Error {
    match e.kind() {
        std::io::ErrorKind::TimedOut => Error::TimedOut,
        // Bytes that aren't text.
        std::io::ErrorKind::InvalidData => Error::NoAnswer,
        _ => Error::Unreachable(e.to_string()),
    }
}
