use std::io::{BufRead as _, BufReader, Write as _};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

use crate::{NOTE, Res, cli, setup};

struct Client {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    id: u64,
}

type Got = Result<Value, Box<dyn std::error::Error>>;

impl Client {
    /// Starts the server and does the MCP handshake.
    fn start(dir: &Path, options: &[&str]) -> Result<Self, Box<dyn std::error::Error>> {
        let mut child = cli(dir)
            .arg("mcp")
            .args(options)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let stdin = child.stdin.take();
        let stdout = BufReader::new(child.stdout.take().ok_or("no stdout")?);
        let mut c = Self {
            child,
            stdin,
            stdout,
            id: 0,
        };
        let hello = c.request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "test", "version": "0"},
            }),
        )?;
        assert_eq!(hello["serverInfo"]["name"], "feuillet");
        c.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))?;
        Ok(c)
    }

    fn send(&mut self, message: &Value) -> Res {
        let stdin = self.stdin.as_mut().ok_or("closed")?;
        writeln!(stdin, "{message}")?;
        Ok(stdin.flush()?)
    }

    fn request(&mut self, method: &str, params: Value) -> Got {
        self.id += 1;
        let id = self.id;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        loop {
            let mut line = String::new();
            if self.stdout.read_line(&mut line)? == 0 {
                return Err("the server closed its output".into());
            }
            // Everything on stdout must be a protocol message.
            let v: Value = serde_json::from_str(&line)?;
            if v["id"] == json!(id) {
                return Ok(v["result"].clone());
            }
        }
    }

    fn call(&mut self, tool: &str, arguments: Value) -> Got {
        self.request("tools/call", json!({"name": tool, "arguments": arguments}))
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn an_agent_can_find_and_read_documents_but_only_in_the_library() -> Res {
    let dir = setup()?;
    let mut c = Client::start(dir.path(), &[])?;

    let tools = c.request("tools/list", json!({}))?;
    let tools = tools["tools"].as_array().ok_or("no tools")?.clone();
    assert!(!tools.is_empty());
    for t in &tools {
        assert_eq!(t["annotations"]["readOnlyHint"], true, "{}", t["name"]);
    }

    // Without --allow-write, asking for an edit anyway changes nothing.
    let hash =
        c.call("read_document", json!({"path": "note.md"}))?["structuredContent"]["hash"].clone();
    let edit = json!({"path": "note.md", "hash": hash, "markdown": "Non."});
    let refused = c.call("append", edit)?;
    assert!(refused.is_null() || refused["isError"] == true);
    let file = dir.path().join("lib/note.md");
    assert_eq!(std::fs::read_to_string(&file)?, NOTE);

    let list = c.call("list_documents", json!({}))?;
    assert_eq!(
        list["structuredContent"]["documents"],
        json!(["Projets/vigne.md", "note.md"])
    );
    let read = c.call("read_document", json!({"path": "note.md"}))?;
    assert_eq!(read["structuredContent"]["markdown"], NOTE);
    let props = c.call("properties", json!({"path": "note.md"}))?;
    assert_eq!(
        props["structuredContent"]["properties"][1]["value"],
        json!(["vigne", "eau"])
    );
    let found = c.call("search", json!({"query": "eleve"}))?;
    assert_eq!(found["structuredContent"]["hits"][0]["path"], "note.md");

    let refused = c.call("read_document", json!({"path": "../secret.md"}))?;
    assert_eq!(refused["isError"], true);
    // A refused call doesn't end the session.
    let outline = c.call("outline", json!({"path": "note.md"}))?;
    assert_eq!(outline["structuredContent"]["headings"][0]["text"], "Un");

    // The server ends when the client closes its input.
    c.stdin = None;
    assert!(c.child.wait()?.success());
    Ok(())
}

#[test]
fn with_allow_write_an_agent_edits_the_version_it_read() -> Res {
    let dir = setup()?;
    let mut c = Client::start(dir.path(), &["--allow-write"])?;
    let read = c.call("read_document", json!({"path": "note.md"}))?;
    let first = read["structuredContent"]["hash"].clone();
    let edit =
        json!({"path": "note.md", "hash": first, "start": 0, "count": 1, "markdown": "# Titre"});
    let done = c.call("replace_blocks", edit.clone())?;
    let file = dir.path().join("lib/note.md");
    let text = std::fs::read_to_string(&file)?;
    assert!(
        text.contains("# Titre\n") && !text.contains("# Un\n"),
        "{text}"
    );

    // The same edit again is for a version that is gone; the hash just returned is the current one.
    assert_eq!(c.call("replace_blocks", edit)?["isError"], true);
    assert_eq!(std::fs::read_to_string(&file)?, text);
    let hash = &done["structuredContent"]["hash"];
    let tags = json!({"path": "note.md", "hash": hash, "key": "tags", "value": ["sol"]});
    let done = c.call("set_property", tags)?;
    assert_ne!(done["isError"], true, "{done}");
    assert!(std::fs::read_to_string(&file)?.contains("tags: [sol]\n"));
    Ok(())
}

#[test]
fn the_server_needs_an_explicit_library() -> Res {
    let out = Command::new(env!("CARGO_BIN_EXE_feuillet-cli"))
        .arg("mcp")
        .stdin(Stdio::null())
        .output()?;
    assert_eq!(out.status.code(), Some(2));
    Ok(())
}
