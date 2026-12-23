//! `feuillet-cli`: reads and edits a Feuillet library from the shell, or serves it to an AI agent over MCP. See
//! [`USAGE`].

use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use feuillet_cli::library::{Library, PropertyValue, Range};
use feuillet_cli::mcp;
use feuillet_cli::write::Written;
use feuillet_core::find::FindOptions;
use feuillet_store::{History, Prefs};
use serde::Serialize;

const USAGE: &str = "\
usage: feuillet-cli [--library DIR] [--json] COMMAND

  list                       the library's documents
  read DOC                   a document's Markdown
       [--start N] [--limit N]   only some blocks, from block N (the first is 0)
       [--blocks]                block by block, as JSON
  outline DOC                its headings, with their block numbers
  props DOC                  its properties
  search TEXT                the blocks holding TEXT, in every document
       [--exact] [--word]        same case and accents; whole words
       [--limit N]               at most N blocks (default 50)

  export DOC FILE            writes it to FILE, as its extension says: .docx, .pdf, .odt, .html, .tex, .epub
       [--overwrite]             replaces FILE if it exists

  create DOC                 a new document, from Markdown on standard input
  append DOC --hash H        adds Markdown from standard input at the end
  insert-blocks DOC --hash H --at N
                             adds it before block N
  replace-blocks DOC --hash H --start N --limit N
                             puts it in place of these blocks; empty input deletes them
  set-prop DOC KEY VALUE --hash H
       [--list]                  several VALUEs, as a list
H is the version you are editing, as 'read DOC --json' gives it: if the file has changed since, nothing
is written. These print the new hash. The text before each edit is kept: in Feuillet, see Version history.

  mcp --library DIR          serve the library to an AI agent (MCP over stdio)
       [--allow-write]           let the agent create and edit documents

DOC is a path in the library; .md can be left out. Without --library, the library last opened in Feuillet.";

const COMMANDS: [&str; 12] = [
    "export",
    "list",
    "read",
    "outline",
    "props",
    "search",
    "create",
    "append",
    "insert-blocks",
    "replace-blocks",
    "set-prop",
    "mcp",
];

#[derive(Debug, Default)]
struct Args {
    library: Option<PathBuf>,
    json: bool,
    blocks: bool,
    exact: bool,
    word: bool,
    list: bool,
    overwrite: bool,
    allow_write: bool,
    hash: Option<String>,
    at: Option<usize>,
    start: Option<usize>,
    limit: Option<usize>,
    words: Vec<String>,
}

enum Failure {
    /// Wrong arguments: exit code 2, with the usage.
    Usage(String),
    Other(Box<dyn std::error::Error>),
}

impl<E: Into<Box<dyn std::error::Error>>> From<E> for Failure {
    fn from(e: E) -> Self {
        Failure::Other(e.into())
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Usage(e)) => {
            eprintln!("feuillet-cli: {e}\n{USAGE}");
            ExitCode::from(2)
        }
        // The reader closed the pipe (`feuillet-cli list | head`): nothing went wrong.
        Err(Failure::Other(e))
            if e.downcast_ref::<io::Error>()
                .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe) =>
        {
            ExitCode::SUCCESS
        }
        Err(Failure::Other(e)) => {
            eprintln!("feuillet-cli: {e}");
            ExitCode::FAILURE
        }
    }
}

fn parse() -> Result<Option<Args>, String> {
    let mut a = Args::default();
    let mut args = std::env::args_os().skip(1);
    let mut options = true;
    while let Some(arg) = args.next() {
        let text = arg
            .to_str()
            .ok_or_else(|| format!("not UTF-8: {}", arg.to_string_lossy()))?;
        let number = |v: Option<std::ffi::OsString>| {
            v.and_then(|n| n.to_str()?.parse().ok())
                .ok_or_else(|| format!("{text} needs a number"))
        };
        match text {
            _ if !options => a.words.push(text.to_owned()),
            "--" => options = false,
            "-h" | "--help" => return Ok(None),
            "--library" => {
                let dir = args.next().ok_or("--library needs a folder")?;
                a.library = Some(PathBuf::from(dir));
            }
            "--json" => a.json = true,
            "--blocks" => a.blocks = true,
            "--exact" => a.exact = true,
            "--word" => a.word = true,
            "--overwrite" => a.overwrite = true,
            "--list" => a.list = true,
            "--allow-write" => a.allow_write = true,
            "--hash" => {
                let hash = args.next().and_then(|h| h.into_string().ok());
                a.hash = Some(hash.ok_or("--hash needs a hash")?);
            }
            "--at" => a.at = Some(number(args.next())?),
            "--start" => a.start = Some(number(args.next())?),
            "--limit" => a.limit = Some(number(args.next())?),
            _ if text.starts_with('-') => return Err(format!("unknown option: {text}")),
            _ => a.words.push(text.to_owned()),
        }
    }
    Ok(Some(a))
}

fn run() -> Result<(), Failure> {
    let mut out = io::stdout().lock();
    let Some(args) = parse().map_err(Failure::Usage)? else {
        writeln!(out, "{USAGE}")?;
        return Ok(());
    };
    let words: Vec<&str> = args.words.iter().map(String::as_str).collect();
    if words == ["mcp"] {
        drop(out);
        // An agent gets the folder it was given, never one picked for it.
        let dir = args
            .library
            .ok_or_else(|| Failure::Usage("mcp needs --library DIR".to_owned()))?;
        return Ok(mcp::serve(open(dir)?, args.allow_write)?);
    }
    if args.allow_write {
        let message = "--allow-write is for mcp; the editing commands don't need it";
        return Err(Failure::Usage(message.to_owned()));
    }
    let needs = |what: &str| Failure::Usage(format!("{} needs {what}", words.join(" ")));
    let hash = || args.hash.as_deref().ok_or_else(|| needs("--hash"));
    let library = || {
        let dir = args.library.clone().or_else(|| {
            let prefs = Prefs::default_path()?;
            Prefs::load(&prefs).library
        });
        let missing = || Failure::Usage("no library: use --library DIR".to_owned());
        open(dir.ok_or_else(missing)?)
    };
    match words[..] {
        ["list"] => {
            let r = library()?.list();
            if args.json {
                return json(&mut out, &r);
            }
            for d in &r.documents {
                writeln!(out, "{d}")?;
            }
        }
        ["read", doc] => {
            let range = Range {
                start: args.start,
                limit: args.limit,
            };
            let r = library()?.read(doc, range, args.blocks)?;
            match &r.markdown {
                Some(text) if !args.json => out.write_all(text.as_bytes())?,
                _ => return json(&mut out, &r),
            }
        }
        ["outline", doc] => {
            let r = library()?.outline(doc)?;
            if args.json {
                return json(&mut out, &r);
            }
            for h in &r.headings {
                let marks = "#".repeat(h.level.into());
                writeln!(out, "{}: {marks} {}", h.block, one_line(&h.text))?;
            }
        }
        ["props", doc] => {
            let r = library()?.properties(doc)?;
            if args.json {
                return json(&mut out, &r);
            }
            for p in &r.properties {
                let value = match &p.value {
                    Some(PropertyValue::Text(t)) => t.clone(),
                    Some(PropertyValue::List(l)) => l.join(", "),
                    None => "(YAML, see the document)".to_owned(),
                };
                writeln!(out, "{}: {value}", p.key)?;
            }
        }
        ["search", query] => {
            let opts = FindOptions {
                exact: args.exact,
                whole_word: args.word,
            };
            let r = library()?.search(query, opts, args.limit.unwrap_or(50));
            for path in &r.unreadable {
                eprintln!("feuillet-cli: {path}: could not be read, not searched");
            }
            if args.json {
                return json(&mut out, &r);
            }
            for h in &r.hits {
                writeln!(out, "{}:{}: {}", h.path, h.block, h.text)?;
            }
            if r.truncated {
                eprintln!("feuillet-cli: more matches than shown; raise --limit to see them");
            }
        }
        ["export", doc, to] => {
            let r = library()?.export_to(doc, Path::new(to), args.overwrite)?;
            if args.json {
                return json(&mut out, &r);
            }
            for p in &r.problems {
                eprintln!("feuillet-cli: {p}");
            }
        }
        ["create", doc] => done(&mut out, args.json, &library()?.create(doc, &input()?)?)?,
        ["append", doc] => {
            let hash = hash()?;
            let r = library()?.append(doc, hash, &input()?)?;
            done(&mut out, args.json, &r)?;
        }
        ["insert-blocks", doc] => {
            let (hash, at) = (hash()?, args.at.ok_or_else(|| needs("--at"))?);
            let r = library()?.insert_blocks(doc, hash, at, &input()?)?;
            done(&mut out, args.json, &r)?;
        }
        ["replace-blocks", doc] => {
            let hash = hash()?;
            let start = args.start.ok_or_else(|| needs("--start"))?;
            let count = args.limit.ok_or_else(|| needs("--limit"))?;
            let r = library()?.replace_blocks(doc, hash, start, count, &input()?)?;
            done(&mut out, args.json, &r)?;
        }
        ["set-prop", doc, key, ref values @ ..] if args.list || values.len() == 1 => {
            let value = match values {
                [one] if !args.list => PropertyValue::Text((*one).to_owned()),
                _ => PropertyValue::List(values.iter().map(|v| (*v).to_owned()).collect()),
            };
            let r = library()?.set_property(doc, hash()?, key, value)?;
            done(&mut out, args.json, &r)?;
        }
        [] => return Err(Failure::Usage("no command".to_owned())),
        [cmd, ..] => {
            let known = COMMANDS.contains(&cmd);
            return Err(Failure::Usage(if known {
                format!("wrong number of arguments for {cmd}")
            } else {
                format!("unknown command: {cmd}")
            }));
        }
    }
    out.flush()?;
    Ok(())
}

fn open(dir: PathBuf) -> Result<Library, Failure> {
    let library = Library::open(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(match History::default_dir() {
        Some(d) => library.with_history(History::new(d)),
        None => library,
    })
}

fn json(out: &mut impl io::Write, value: &impl Serialize) -> Result<(), Failure> {
    let text = serde_json::to_string_pretty(value)?;
    writeln!(out, "{text}")?;
    Ok(())
}

/// The Markdown for an edit, from standard input.
fn input() -> Result<String, Failure> {
    let mut text = String::new();
    io::stdin().lock().read_to_string(&mut text)?;
    Ok(text)
}

fn done(out: &mut impl io::Write, as_json: bool, r: &Written) -> Result<(), Failure> {
    if as_json {
        return json(out, r);
    }
    writeln!(out, "{}", r.hash)?;
    Ok(())
}

fn one_line(text: &str) -> String {
    text.replace('\n', " ")
}
