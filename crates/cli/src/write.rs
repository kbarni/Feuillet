//! Changing a library's documents. Every edit names the version of the file it was made for (the hash that
//! reading gave) and is refused if the file has changed since. Before anything is saved, the result is
//! parsed back, and refused if blocks the edit wasn't about would come out different.

use std::ops::Range;
use std::path::{Path, PathBuf};

use feuillet_core::props::{self, Value};
use feuillet_core::{Block, BlockKind, Document, NewBlock};
use feuillet_store::{OpenFile, Saved, is_document};
use rmcp::schemars::{self, JsonSchema};
use serde::Serialize;

use crate::library::{Error, Library, PropertyValue, content_hash, new_block};

/// A document after a change.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Written {
    pub path: String,
    /// The new version of the file, for the next edit.
    pub hash: String,
    /// Number of blocks in the document now.
    pub block_count: usize,
}

/// What an edit does: the front matter afterwards, and the Markdown that replaces a range of blocks.
struct Edit<'a> {
    front_matter: Option<String>,
    replaced: Range<usize>,
    markdown: &'a str,
}

impl Library {
    /// Creates a document. Its folder must exist, and the name must not be taken.
    pub fn create(&self, name: &str, markdown: &str) -> Result<Written, Error> {
        let path = self.new_path(name)?;
        let name = self.name_of(&path);
        let doc = feuillet_md::read(markdown);
        if loses_footnote(markdown, doc.blocks()) {
            return Err(Error::Invalid(
                "the text has a footnote that nothing refers to; it would be lost".to_owned(),
            ));
        }
        let text = feuillet_md::write(&doc);
        let failed = |e| Error::Write(name.clone(), e);
        let mut file = OpenFile::create(&path).map_err(failed)?;
        match file.save(&text) {
            Ok(Saved::Written | Saved::Unchanged) => Ok(written(name, &text)),
            // Another program wrote to the new file in between: it is theirs now.
            Ok(Saved::Conflict) => Err(Error::Changed(name)),
            Err(e) => {
                // Only the empty file made above is removed, never someone else's text.
                if std::fs::metadata(&path).is_ok_and(|m| m.len() == 0) {
                    let _ = std::fs::remove_file(&path);
                }
                Err(Error::Write(name, e))
            }
        }
    }

    /// Adds blocks at the end.
    pub fn append(&self, name: &str, hash: &str, markdown: &str) -> Result<Written, Error> {
        some_text(markdown)?;
        self.edit(name, hash, |doc| {
            let end = doc.len();
            Ok(Edit {
                front_matter: doc.front_matter.clone(),
                replaced: end..end,
                markdown,
            })
        })
    }

    /// Inserts blocks before block `at` (the number of blocks: at the end).
    pub fn insert_blocks(
        &self,
        name: &str,
        hash: &str,
        at: usize,
        markdown: &str,
    ) -> Result<Written, Error> {
        some_text(markdown)?;
        self.edit(name, hash, |doc| {
            Ok(Edit {
                front_matter: doc.front_matter.clone(),
                replaced: range(doc, at, 0)?,
                markdown,
            })
        })
    }

    /// Replaces `count` blocks from block `start`; empty Markdown deletes them.
    pub fn replace_blocks(
        &self,
        name: &str,
        hash: &str,
        start: usize,
        count: usize,
        markdown: &str,
    ) -> Result<Written, Error> {
        if count == 0 {
            return Err(Error::Invalid(
                "no blocks to replace: count is 0".to_owned(),
            ));
        }
        self.edit(name, hash, |doc| {
            Ok(Edit {
                front_matter: doc.front_matter.clone(),
                replaced: range(doc, start, count)?,
                markdown,
            })
        })
    }

    /// Sets a property, adding it when it is new. YAML that is more than a text or a list is left alone.
    pub fn set_property(
        &self,
        name: &str,
        hash: &str,
        key: &str,
        value: PropertyValue,
    ) -> Result<Written, Error> {
        let value = match value {
            PropertyValue::Text(t) => Value::Text(t),
            PropertyValue::List(l) => Value::List(l),
        };
        let one_line = |s: &String| !s.contains(['\n', '\r']);
        let fits = match &value {
            Value::Text(t) => one_line(t),
            Value::List(l) => l.iter().all(one_line),
            Value::Complex => false,
        };
        if !fits {
            return Err(Error::Invalid(
                "a property value must be one line".to_owned(),
            ));
        }
        self.edit(name, hash, |doc| {
            let fm = doc.front_matter.as_deref();
            let complex = props::properties(fm)
                .iter()
                .any(|p| p.key == key && p.value == Value::Complex);
            if complex {
                return Err(Error::Invalid(format!(
                    "\"{key}\" holds YAML that is not a text or a list; it was left as it is"
                )));
            }
            Ok(Edit {
                front_matter: props::set(fm, key, &value)
                    .map_err(|e| Error::Invalid(e.to_string()))?,
                replaced: 0..0,
                markdown: "",
            })
        })
    }

    fn edit<'a>(
        &self,
        name: &str,
        hash: &str,
        change: impl FnOnce(&Document) -> Result<Edit<'a>, Error>,
    ) -> Result<Written, Error> {
        let mut loaded = self.load(name)?;
        let name = loaded.name;
        if content_hash(&loaded.text) != hash {
            return Err(Error::Changed(name));
        }
        let old = loaded.doc.blocks();
        if loses_footnote(&loaded.text, old) {
            return Err(Error::Invalid(format!(
                "{name} has a footnote that nothing refers to, which Feuillet can't keep when it saves; \
                 nothing was written"
            )));
        }
        let edit = change(&loaded.doc)?;
        let before = written_blocks(&old[..edit.replaced.start]);
        let after = written_blocks(&old[edit.replaced.end..]);
        let front_matter = edit.front_matter.as_deref();
        let text = splice(front_matter, &before, edit.markdown, &after).ok_or_else(|| {
            Error::Invalid(
                "this would change or lose text when the file is read again; nothing was written. Is a \
                 code block, comment or HTML tag left open, or a footnote without its reference? Add or \
                 remove both in one edit"
                    .to_owned(),
            )
        })?;
        match loaded.file.save(&text) {
            Ok(Saved::Written | Saved::Unchanged) => Ok(written(name, &text)),
            Ok(Saved::Conflict) => Err(Error::Changed(name)),
            Err(e) => Err(Error::Write(name, e)),
        }
    }

    /// Where a new document goes: a visible Markdown file name in an existing folder of the library.
    fn new_path(&self, name: &str) -> Result<PathBuf, Error> {
        let mut wanted = name.to_owned();
        if !is_document(Path::new(name)) {
            wanted.push_str(".md");
        }
        let wanted = Path::new(&wanted);
        let refused = || Error::NoFolder(name.to_owned());
        let file = wanted.file_name().ok_or_else(refused)?;
        let folder = wanted.parent().ok_or_else(refused)?;
        let folder = self.real_folder(folder).ok_or_else(refused)?;
        if file.to_string_lossy().starts_with('.') || !is_document(Path::new(file)) {
            return Err(Error::Invalid(format!("\"{name}\" is not a document name")));
        }
        Ok(folder.join(file))
    }
}

fn written(path: String, text: &str) -> Written {
    Written {
        path,
        hash: content_hash(text),
        block_count: feuillet_md::read(text).len(),
    }
}

fn some_text(markdown: &str) -> Result<(), Error> {
    if markdown.trim().is_empty() {
        return Err(Error::Invalid("there is no text to add".to_owned()));
    }
    Ok(())
}

/// The blocks that have a form in Markdown: the writer leaves out empty paragraphs, quotes and list items.
fn written_blocks(blocks: &[Block]) -> Vec<NewBlock> {
    let empty = |b: &Block| {
        matches!(
            b.kind,
            BlockKind::Paragraph | BlockKind::Quote | BlockKind::ListItem { checked: None, .. }
        ) && feuillet_md::collapse_breaks(&b.text, &b.spans).0.is_empty()
    };
    blocks.iter().filter(|b| !empty(b)).map(new_block).collect()
}

fn range(doc: &Document, start: usize, count: usize) -> Result<Range<usize>, Error> {
    match start.checked_add(count) {
        Some(end) if end <= doc.len() => Ok(start..end),
        _ => Err(Error::Invalid(format!(
            "the document has only {} blocks, numbered from 0",
            doc.len()
        ))),
    }
}

/// The file with `markdown` between the blocks `before` and `after`. `None` if those would not read back as
/// they were, or if part of `markdown` would be lost.
fn splice(
    front_matter: Option<&str>,
    before: &[NewBlock],
    markdown: &str,
    after: &[NewBlock],
) -> Option<String> {
    let mut all = before.to_vec();
    if !markdown.trim().is_empty() {
        // Read in its place, so that its footnote references find their notes. The blank line first
        // keeps a leading `---` a divider: front matter only exists at the start of a file.
        let head = feuillet_md::write_blocks(None, before);
        let tail = feuillet_md::write_blocks(None, after);
        let around = feuillet_md::read(&format!("\n{head}\n{markdown}\n\n{tail}"));
        let new = between(&written_blocks(around.blocks()), before, after)?.to_vec();
        if new.is_empty() {
            return None;
        }
        all.extend(new);
    }
    all.extend_from_slice(after);
    if all.is_empty() && front_matter.is_none() {
        return Some(String::new());
    }
    let text = feuillet_md::write_blocks(front_matter, &all);
    let doc = feuillet_md::read(&text);
    between(&written_blocks(doc.blocks()), before, after)?;
    let kept = doc.front_matter.as_deref() == front_matter
        && !loses_footnote(markdown, doc.blocks())
        && !loses_footnote(&text, doc.blocks());
    kept.then_some(text)
}

/// What is between `before` and `after` in `all`, if it starts and ends with them.
fn between<'a>(
    all: &'a [NewBlock],
    before: &[NewBlock],
    after: &[NewBlock],
) -> Option<&'a [NewBlock]> {
    // Nesting depends on the item above, so it may rightly change next to an edit.
    let same = |a: &[NewBlock], b: &[NewBlock]| {
        a.iter()
            .zip(b)
            .all(|(a, b)| a.kind == b.kind && a.text == b.text)
    };
    let end = all.len().checked_sub(after.len())?;
    let new = all.get(before.len()..end)?;
    (same(all, before) && same(&all[end..], after)).then_some(new)
}

/// Whether a footnote written in `text` is missing from the blocks read from it. The Markdown reader drops
/// a note that nothing refers to, so writing the blocks back would delete it.
fn loses_footnote(text: &str, blocks: &[Block]) -> bool {
    text.lines()
        .map(str::trim)
        .filter(|l| l.starts_with("[^") && l.contains("]:"))
        .any(|l| !blocks.iter().any(|b| b.text.contains(l)))
}
