//! A document made of several: a paragraph that holds only `![[Chapter 1]]` stands for that document, which
//! takes its place in exports. The file itself never changes. The parts are documents of the library, found
//! by name as links are; they can have parts of their own.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use feuillet_core::inline::{self, Token};
use feuillet_core::{BlockKind, Document, NewBlock};

use crate::index::{Reader, is_attachment};
use crate::relink;

/// The most parts taken in: documents that hold each other twice would otherwise grow without end.
const MAX_PARTS: usize = 2000;
/// The largest part read.
const MAX_FILE: u64 = 64 * 1024 * 1024;

/// A document with its parts in it.
#[derive(Debug)]
pub struct Whole {
    pub doc: Document,
    /// The parts left as written, by the name the document gives: not found, not readable, or holding
    /// the document they are in.
    pub missing: Vec<String>,
}

/// Finds the document a name stands for, seen from another document: its path and its text.
pub type Find<'a> = dyn Fn(&str, &Path) -> Option<(PathBuf, String)> + 'a;

/// The document at `path` with its parts, found in the library, or in its own folder when it isn't in one.
pub fn whole(doc: &Document, path: &Path, library: Option<&Path>) -> Whole {
    if parts(doc).next().is_none() {
        return Whole {
            doc: doc.clone(),
            missing: Vec::new(),
        };
    }
    let own = path.parent().unwrap_or(path);
    let root = library.filter(|l| path.starts_with(l)).unwrap_or(own);
    let index = Reader::new(root.to_path_buf()).names();
    assemble(doc, path, &|name, from| {
        let found = index.resolve(name, Some(from))?.path.clone();
        if fs::metadata(&found).ok()?.len() > MAX_FILE {
            return None;
        }
        let text = fs::read_to_string(&found).ok()?;
        Some((found, text))
    })
}

/// The document at `path` with its parts, which `find` gives.
pub fn assemble(doc: &Document, path: &Path, find: &Find<'_>) -> Whole {
    let mut a = Assembly {
        dir: path.parent().unwrap_or(path),
        find,
        out: Vec::new(),
        open: vec![path.to_path_buf()],
        notes: HashSet::new(),
        count: 0,
        missing: Vec::new(),
    };
    a.add(doc);
    let mut whole = Document::from_blocks(a.out);
    whole.front_matter.clone_from(&doc.front_matter);
    Whole {
        doc: whole,
        missing: a.missing,
    }
}

/// The parts of a document: the number of the block, and the name of the document it stands for.
fn parts(doc: &Document) -> impl Iterator<Item = (usize, String)> + '_ {
    let blocks = doc.blocks().iter().enumerate();
    blocks.filter_map(|(i, b)| {
        if b.kind != BlockKind::Paragraph || b.depth > 0 || b.indent > 0 {
            return None;
        }
        let found = inline::tokens(b);
        let [one] = found.as_slice() else { return None };
        let Token::Wiki(w) = &one.token else {
            return None;
        };
        let around = b.text.chars().take(one.start);
        let alone = around.chain(b.text.chars().skip(one.end));
        let whole = w.embed && w.anchor.is_none() && !w.target.trim().is_empty();
        let is_part = whole && !is_attachment(&w.target) && { alone }.all(char::is_whitespace);
        is_part.then(|| (i, w.target.clone()))
    })
}

struct Assembly<'a> {
    /// The folder of the document exported: the parts' pictures and files are named from it.
    dir: &'a Path,
    find: &'a Find<'a>,
    out: Vec<NewBlock>,
    /// The documents being taken in, each in the one before.
    open: Vec<PathBuf>,
    /// The labels of the footnotes so far: two parts can both have a `[^1]`.
    notes: HashSet<String>,
    count: usize,
    missing: Vec<String>,
}

impl Assembly<'_> {
    fn add(&mut self, doc: &Document) {
        let mut parts = parts(doc).peekable();
        let renamed = self.new_labels(doc);
        for (i, b) in doc.blocks().iter().enumerate() {
            if let Some((_, name)) = parts.next_if(|(at, _)| *at == i) {
                if self.part(&name) {
                    continue;
                }
                self.missing.push(name);
            }
            let mut b = NewBlock::from(b);
            if !renamed.is_empty() {
                relabel(&mut b, &renamed);
            }
            self.out.push(b);
        }
    }

    /// Takes in the document `name`; false when that can't be done.
    fn part(&mut self, name: &str) -> bool {
        let from = self.open.last().cloned().unwrap_or_default();
        let Some((path, text)) = (self.find)(name, &from) else {
            return false;
        };
        if self.count >= MAX_PARTS || self.open.contains(&path) {
            return false;
        }
        self.count += 1;
        let own = path.parent().unwrap_or(&path);
        // Where the addresses can't be changed safely, the pictures that don't show are reported.
        let text = relink::carried(&text, own, self.dir).unwrap_or(text);
        self.open.push(path);
        self.add(&feuillet_md::read(&text));
        self.open.pop();
        true
    }

    /// New labels for the footnotes of `doc` whose own are taken.
    fn new_labels(&mut self, doc: &Document) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for b in doc.blocks() {
            let BlockKind::FootnoteDef { label } = &b.kind else {
                continue;
            };
            let mut new = label.clone();
            let mut n = 1;
            while !self.notes.insert(new.clone()) {
                n += 1;
                new = format!("{label}-{n}");
            }
            if new != *label {
                out.push((label.clone(), new));
            }
        }
        out
    }
}

/// Gives the footnotes of a block, and the references to them, their new labels.
fn relabel(b: &mut NewBlock, names: &[(String, String)]) {
    let new = |label: &str| names.iter().find(|(old, _)| old == label).map(|(_, n)| n);
    if let BlockKind::FootnoteDef { label } = &mut b.kind
        && let Some(n) = new(label)
    {
        label.clone_from(n);
    }
    // From the end, so the places before stay the same.
    for f in inline::tokens_in(&b.kind, &b.text, &b.spans).iter().rev() {
        let Token::Footnote { label } = &f.token else {
            continue;
        };
        let Some(n) = new(label) else { continue };
        let with = format!("[^{n}]");
        let mut chars: Vec<char> = b.text.chars().collect();
        chars.splice(f.start..f.end, with.chars());
        b.text = chars.into_iter().collect();
        let end = f.start + with.chars().count();
        for s in &mut b.spans {
            for p in [&mut s.start, &mut s.end] {
                if *p >= f.end {
                    *p = *p - f.end + end;
                }
            }
        }
    }
}
