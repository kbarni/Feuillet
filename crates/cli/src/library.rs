//! Reading a library folder. Every document is named by its path relative to the library, and [`Library`]
//! is the only place that turns such a name into a file: a path that leaves the library, through `..`, an
//! absolute path or a symbolic link, is refused.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Component, Path, PathBuf};

use feuillet_core::find::{FindOptions, find_all};
use feuillet_core::props::{self, Value};
use feuillet_core::{Block, BlockKind, Document, NewBlock};
use feuillet_store::{History, OpenFile, ReadError, is_document, scan};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

/// Chars shown on each side of a search match.
const CONTEXT: usize = 60;

#[derive(Debug)]
pub enum Error {
    /// No such document in the library. The same error for a path outside it, so an agent can't use the
    /// difference to find out which files exist elsewhere.
    NotFound(String),
    Read(String, ReadError),
    /// The folder of a new document doesn't exist in the library (or is outside it).
    NoFolder(String),
    /// The file is not the version the edit was made for.
    Changed(String),
    Write(String, io::Error),
    /// The text before the edit couldn't be put in the version history: why.
    History(String, String),
    /// The edit makes no sense for this document: the message.
    Invalid(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotFound(name) => write!(f, "no document \"{name}\" in the library"),
            Error::Read(name, e) => write!(f, "{name}: {e}"),
            Error::NoFolder(name) => {
                write!(
                    f,
                    "can't create \"{name}\": its folder is not in the library"
                )
            }
            Error::Changed(name) => write!(
                f,
                "{name} has changed since it was read; nothing was written. Read it again first"
            ),
            Error::Write(name, e) => write!(f, "{name}: {e}"),
            Error::History(name, e) => write!(
                f,
                "can't keep the present version of {name} in its history ({e}); nothing was written"
            ),
            Error::Invalid(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Error {}

/// The documents of a library.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Listing {
    /// Paths relative to the library folder, with `/` between folders.
    pub documents: Vec<String>,
}

/// A document, or a range of its blocks.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Content {
    pub path: String,
    /// Identifies this version of the file: it changes whenever the file does.
    pub hash: String,
    /// Number of blocks in the whole document.
    pub block_count: usize,
    /// The Markdown source: the file as it is, or only the blocks asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub markdown: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocks: Option<Vec<BlockInfo>>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct BlockInfo {
    /// Position in the document, from 0.
    pub index: usize,
    /// paragraph, heading, list_item, quote, divider, callout, code, math, table, image, footnote or raw
    /// (source Feuillet keeps as is).
    pub kind: &'static str,
    /// Nesting level of a list item, 0 at the top.
    pub indent: u8,
    /// How many callouts and footnotes the block is in: those are followed by their content, one deeper.
    pub depth: u8,
    pub markdown: String,
}

/// Which part of a document to read.
#[derive(Clone, Copy, Debug, Default)]
pub struct Range {
    /// First block, from 0.
    pub start: Option<usize>,
    /// How many blocks at most.
    pub limit: Option<usize>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Outline {
    pub path: String,
    pub headings: Vec<Heading>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Heading {
    /// Index of the heading's block.
    pub block: usize,
    pub level: u8,
    pub text: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Properties {
    pub path: String,
    pub properties: Vec<Property>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Property {
    pub key: String,
    /// A text or a list of texts; null for YAML that is neither (read the document's source to see it).
    pub value: Option<PropertyValue>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum PropertyValue {
    Text(String),
    List(Vec<String>),
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Found {
    /// Blocks holding a match, in library order.
    pub hits: Vec<Hit>,
    /// More blocks match than the limit allowed to list.
    pub truncated: bool,
    /// Documents that could not be read, and so were not searched.
    pub unreadable: Vec<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Hit {
    pub path: String,
    /// Index of the block.
    pub block: usize,
    /// The text around the block's first match, on one line.
    pub text: String,
}

/// A document read from its file.
pub(crate) struct Loaded {
    pub file: OpenFile,
    pub name: String,
    pub text: String,
    pub doc: Document,
}

#[derive(Debug)]
pub struct Library {
    /// Canonical, so that checking a resolved path against it is reliable.
    pub(crate) root: PathBuf,
    /// Where the text a document had before an edit is kept. Without it, documents can't be edited.
    pub(crate) history: Option<History>,
}

impl Library {
    pub fn open(root: &Path) -> io::Result<Self> {
        let root = root.canonicalize()?;
        if !root.is_dir() {
            return Err(io::Error::new(io::ErrorKind::NotADirectory, "not a folder"));
        }
        Ok(Self {
            root,
            history: None,
        })
    }

    /// Keeps the text of a document in `history` before each edit.
    pub fn with_history(mut self, history: History) -> Self {
        self.history = Some(history);
        self
    }

    /// The file `name` stands for: a visible Markdown document inside the library. `.md` can be left out.
    fn resolve(&self, name: &str) -> Result<PathBuf, Error> {
        let mut wanted = name.to_owned();
        if !is_document(Path::new(name)) {
            wanted.push_str(".md");
        }
        self.real_document(&self.root.join(wanted))
            .ok_or_else(|| Error::NotFound(name.to_owned()))
    }

    /// The real path of a document, links followed, if that is still a visible document of the library.
    pub(crate) fn real_document(&self, path: &Path) -> Option<PathBuf> {
        let real = path.canonicalize().ok()?;
        (self.is_visible(&real) && is_document(&real) && real.is_file()).then_some(real)
    }

    /// The real path of a visible folder of the library, named relative to it.
    pub(crate) fn real_folder(&self, folder: &Path) -> Option<PathBuf> {
        let real = self.root.join(folder).canonicalize().ok()?;
        (self.is_visible(&real) && real.is_dir()).then_some(real)
    }

    /// Whether a real path is inside the library, and neither hidden nor in a hidden folder.
    pub(crate) fn is_visible(&self, real: &Path) -> bool {
        real.strip_prefix(&self.root).is_ok_and(|inside| {
            !inside
                .components()
                .any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
        })
    }

    /// A path as documents are named: relative to the library, with `/` on every system.
    pub(crate) fn name_of(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .components()
            .filter_map(|c| match c {
                Component::Normal(s) => Some(s.to_string_lossy()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("/")
    }

    pub(crate) fn load(&self, name: &str) -> Result<Loaded, Error> {
        let path = self.resolve(name)?;
        let name = self.name_of(&path);
        let (file, text) = OpenFile::open(&path).map_err(|e| Error::Read(name.clone(), e))?;
        let doc = feuillet_md::read(&text);
        Ok(Loaded {
            file,
            name,
            text,
            doc,
        })
    }

    pub fn list(&self) -> Listing {
        let documents = scan(&self.root)
            .iter()
            .filter(|e| !e.is_dir && self.real_document(&e.path).is_some())
            .map(|e| self.name_of(&e.path))
            .collect();
        Listing { documents }
    }

    /// Reads a document, or some of its blocks: as Markdown, or block by block for `as_blocks`.
    pub fn read(&self, name: &str, range: Range, as_blocks: bool) -> Result<Content, Error> {
        let Loaded {
            name: path,
            text,
            doc,
            ..
        } = self.load(name)?;
        let hash = content_hash(&text);
        let block_count = doc.len();
        let start = range.start.unwrap_or(0).min(block_count);
        let end = range
            .limit
            .map_or(block_count, |n| start.saturating_add(n).min(block_count));
        let chosen = &doc.blocks()[start..end];
        let (markdown, blocks) = if as_blocks {
            let info = |(i, b): (usize, &Block)| BlockInfo {
                index: start + i,
                kind: kind_name(&b.kind),
                indent: b.indent,
                depth: b.depth,
                markdown: markdown_of(std::slice::from_ref(b)),
            };
            (None, Some(chosen.iter().enumerate().map(info).collect()))
        } else if range.start.is_none() && range.limit.is_none() {
            (Some(text), None)
        } else {
            (Some(markdown_of(chosen)), None)
        };
        Ok(Content {
            path,
            hash,
            block_count,
            markdown,
            blocks,
        })
    }

    pub fn outline(&self, name: &str) -> Result<Outline, Error> {
        let Loaded {
            name: path, doc, ..
        } = self.load(name)?;
        let headings = doc
            .blocks()
            .iter()
            .enumerate()
            .filter_map(|(block, b)| match b.kind {
                BlockKind::Heading(level) => Some(Heading {
                    block,
                    level,
                    text: b.text.clone(),
                }),
                _ => None,
            })
            .collect();
        Ok(Outline { path, headings })
    }

    pub fn properties(&self, name: &str) -> Result<Properties, Error> {
        let Loaded {
            name: path, doc, ..
        } = self.load(name)?;
        let properties = props::properties(doc.front_matter.as_deref())
            .into_iter()
            .map(|p| Property {
                key: p.key,
                value: match p.value {
                    Value::Text(t) => Some(PropertyValue::Text(t)),
                    Value::List(l) => Some(PropertyValue::List(l)),
                    Value::Complex => None,
                },
            })
            .collect();
        Ok(Properties { path, properties })
    }

    /// Finds `query` in every document's text, one hit per block, at most `limit` hits.
    pub fn search(&self, query: &str, opts: FindOptions, limit: usize) -> Found {
        let mut found = Found {
            hits: Vec::new(),
            truncated: false,
            unreadable: Vec::new(),
        };
        for path in self.list().documents {
            let Ok(Loaded { doc, .. }) = self.load(&path) else {
                found.unreadable.push(path);
                continue;
            };
            let mut last = None;
            for m in find_all(&doc, query, opts) {
                if last == Some(m.block) {
                    continue;
                }
                last = Some(m.block);
                let (Some(block), Some(b)) = (doc.index_of(m.block), doc.get(m.block)) else {
                    continue;
                };
                if found.hits.len() >= limit {
                    found.truncated = true;
                    return found;
                }
                found.hits.push(Hit {
                    path: path.clone(),
                    block,
                    text: excerpt(&b.text, m.start, m.end),
                });
            }
        }
        found
    }
}

/// A short fingerprint of a file's text. It tells versions of a file apart; it is not a security feature.
pub(crate) fn content_hash(text: &str) -> String {
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    format!("{:016x}", h.finish())
}

fn kind_name(kind: &BlockKind) -> &'static str {
    match kind {
        BlockKind::Paragraph => "paragraph",
        BlockKind::Heading(_) => "heading",
        BlockKind::ListItem { .. } => "list_item",
        BlockKind::Quote => "quote",
        BlockKind::Divider => "divider",
        BlockKind::Callout { .. } => "callout",
        BlockKind::Code { .. } => "code",
        BlockKind::Math { .. } => "math",
        BlockKind::Table(_) => "table",
        BlockKind::Image { .. } => "image",
        BlockKind::FootnoteDef { .. } => "footnote",
        BlockKind::Raw => "raw",
    }
}

fn markdown_of(blocks: &[Block]) -> String {
    if blocks.is_empty() {
        return String::new();
    }
    let blocks: Vec<NewBlock> = blocks.iter().map(NewBlock::from).collect();
    feuillet_md::write_blocks(None, &blocks)
}

/// The text around chars `start..end`, on one line, with `…` where it was cut.
fn excerpt(text: &str, start: usize, end: usize) -> String {
    let from = start.saturating_sub(CONTEXT);
    let to = end + CONTEXT;
    let mut out = String::new();
    if from > 0 {
        out.push('…');
    }
    let shown = text.chars().skip(from).take(to - from);
    out.extend(shown.map(|c| if c.is_control() { ' ' } else { c }));
    if text.chars().count() > to {
        out.push('…');
    }
    out
}
