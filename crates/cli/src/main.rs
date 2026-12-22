//! `feuillet-cli`: reads a Feuillet library from the shell, or serves it to an AI agent over MCP. See
//! [`USAGE`].

use std::io::{self, Write as _};
use std::path::PathBuf;
use std::process::ExitCode;

use feuillet_cli::library::{Library, PropertyValue, Range};
use feuillet_cli::mcp;
use feuillet_core::find::FindOptions;
use feuillet_store::Prefs;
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
  mcp --library DIR          serve the library to an AI agent (MCP over stdio, read-only)

DOC is a path in the library; .md can be left out. Without --library, the library last opened in Feuillet.";

#[derive(Debug, Default)]
struct Args {
    library: Option<PathBuf>,
    json: bool,
    blocks: bool,
    exact: bool,
    word: bool,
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
        return Ok(mcp::serve(open(dir)?)?);
    }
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
        [] => return Err(Failure::Usage("no command".to_owned())),
        [cmd, ..] => {
            let known = ["list", "read", "outline", "props", "search", "mcp"].contains(&cmd);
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
    Library::open(&dir).map_err(|e| format!("{}: {e}", dir.display()).into())
}

fn json(out: &mut impl io::Write, value: &impl Serialize) -> Result<(), Failure> {
    let text = serde_json::to_string_pretty(value)?;
    writeln!(out, "{text}")?;
    Ok(())
}

fn one_line(text: &str) -> String {
    text.replace('\n', " ")
}
