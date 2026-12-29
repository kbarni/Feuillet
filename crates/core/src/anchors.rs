//! What a link can point to inside a document: headings (`[[Note#Heading]]`) and named blocks
//! (`[[Note#^id]]`, Obsidian's syntax), and the edits that make and use such links. A block gets an id
//! only when someone links to it, written at the end of its text (` ^id`).

use crate::attrs::Attrs;
use crate::comments;
use crate::editor::Editor;
use crate::history::EditKind;
use crate::id::BlockId;
use crate::inline::{self, Token};
use crate::model::{Block, BlockKind, Document, NewBlock};
use crate::selection::{Pos, Selection};
use crate::spans::{self, Mark};

/// A place in a document that a link can name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Anchor {
    /// The index of the block it stands for.
    pub block: usize,
    /// A heading's text, or a block's id.
    pub name: String,
    /// The heading's level; `None` for a block id.
    pub level: Option<u8>,
    /// A heading's own id (`{#sec:intro}`).
    pub id: Option<String>,
}

/// The headings and named blocks of a document, in order.
pub fn anchors(doc: &Document) -> Vec<Anchor> {
    let mut out = Vec::new();
    for (i, b) in doc.blocks().iter().enumerate() {
        match b.kind {
            BlockKind::Heading(level) => {
                let text = comments::without(b);
                let (name, attrs) =
                    Attrs::split_trailing(&text).unwrap_or_else(|| (&*text, Attrs::default()));
                out.push(Anchor {
                    block: i,
                    name: name.to_owned(),
                    level: Some(level),
                    id: attrs.id,
                });
            }
            BlockKind::Paragraph | BlockKind::ListItem { .. } if b.text.contains('^') => {
                let chars: Vec<char> = b.text.chars().collect();
                let named = |block, name| Anchor {
                    block,
                    name,
                    level: None,
                    id: None,
                };
                if let Some((_, id)) = inline::trailing_block_id(&chars) {
                    out.push(named(i, id));
                } else if i > 0
                    && let Some((_, id)) =
                        inline::trailing_block_id(&[&['x', ' '], &chars[..]].concat())
                    && chars.first() == Some(&'^')
                {
                    // An id alone in a paragraph names the block before it (a table, a quote…).
                    out.push(named(i - 1, id));
                }
            }
            _ => {}
        }
    }
    out
}

/// `name` as it can be written after `#` in a link: without the chars that mean something there.
pub fn link_text(name: &str) -> String {
    let plain: String = name
        .chars()
        .map(|c| if "#|^[]\n\t".contains(c) { ' ' } else { c })
        .collect();
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A form of an anchor under which equal ones compare equal, whatever their case and spacing; ids and
/// headings never share a key.
pub fn key(anchor: &str) -> String {
    match anchor.trim().strip_prefix('^') {
        Some(id) => format!("^{}", id.trim().to_lowercase()),
        None => link_text(anchor).to_lowercase(),
    }
}

impl Anchor {
    /// Every key ([`key`]) a link can use for it.
    pub fn keys(&self) -> impl Iterator<Item = String> {
        let name = match self.level {
            Some(_) => key(&self.name),
            None => format!("^{}", self.name.to_lowercase()),
        };
        std::iter::once(name).chain(self.id.as_deref().map(key))
    }
}

/// The block a link's anchor points to: the first heading or named block with that name. In
/// `Chapter#Section` the last heading counts.
pub fn find(anchors: &[Anchor], anchor: &str) -> Option<usize> {
    let by_key = |k: String| {
        anchors
            .iter()
            .find(|a| a.keys().any(|x| x == k))
            .map(|a| a.block)
    };
    by_key(key(anchor)).or_else(|| by_key(key(anchor.rsplit_once('#')?.1)))
}

/// The document without block ids, for export: they mean something only in the Markdown file.
pub fn without_block_ids(doc: &Document) -> Document {
    let strip = |b: &Block| {
        let mut new = NewBlock::from(b);
        if let Some(f) = inline::tokens(b)
            .into_iter()
            .find(|f| matches!(f.token, Token::BlockId(_)))
        {
            new.text = b.text.chars().take(f.start).collect();
            new.spans = spans::extract(&b.spans, 0, f.start);
        }
        new
    };
    let mut out = Document::from_blocks(doc.blocks().iter().map(strip));
    out.front_matter.clone_from(&doc.front_matter);
    out
}

impl Editor {
    /// What to write after `#` in a link to `block`: a heading's text, or `^id` for a paragraph or list
    /// item, which gets an id if it has none. `None` for blocks the syntax can't name.
    pub fn link_anchor(&mut self, block: BlockId, now: f64) -> Option<String> {
        let index = self.doc().index_of(block)?;
        let known = anchors(self.doc());
        let b = &self.doc().blocks()[index];
        match b.kind {
            BlockKind::Heading(_) => {
                let a = known.iter().find(|a| a.block == index)?;
                return Some(link_text(&a.name)).filter(|t| !t.is_empty());
            }
            BlockKind::Paragraph | BlockKind::ListItem { .. } if !b.text.trim().is_empty() => {}
            _ => return None,
        }
        if let Some(a) = known.iter().find(|a| a.block == index) {
            return Some(format!("^{}", a.name));
        }
        let id = new_id(&b.text, now, &known);
        let end = b.char_len();
        let sel = self.selection();
        self.edit(EditKind::Other, now, |ed| {
            ed.insert_plain(block, end, &format!(" ^{id}"), &[])?;
            Ok(sel)
        })
        .then(|| format!("^{id}"))
    }

    /// Replaces the typed text `from..to` with `source`, as one undo step: what choosing an entry of a
    /// completion list does. `raw` marks it as an inline element kept as its source.
    pub fn complete_typed(&mut self, from: Pos, to: Pos, source: &str, raw: bool, now: f64) {
        self.edit(EditKind::Other, now, |ed| {
            let b = ed.block(from.block)?;
            let mut marks = spans::marks_for_typing(&b.spans, from.offset);
            marks.retain(|m| !matches!(m, Mark::Raw | Mark::Code | Mark::Link(_)));
            if raw {
                marks.push(Mark::Raw);
            }
            let end = to.offset.min(b.char_len());
            ed.delete_text(from.block, from.offset, end)?;
            let len = ed.insert_plain(from.block, from.offset, source, &marks)?;
            Ok(Selection::caret(Pos::new(from.block, from.offset + len)))
        });
    }
}

/// Six letters and digits not used in the document yet, made from the block's text and the time.
fn new_id(text: &str, now: f64, known: &[Anchor]) -> String {
    const DIGITS: &[u8; 36] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    // FNV-1a.
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for byte in text.bytes().chain(now.to_bits().to_le_bytes()) {
        h = (h ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    loop {
        let mut n = h;
        // It starts with a letter, so it never looks like a power (`^2`).
        let mut id = String::from(char::from(DIGITS[(n % 26) as usize]));
        for _ in 0..5 {
            n /= 36;
            id.push(char::from(DIGITS[(n % 36) as usize]));
        }
        if !known.iter().any(|a| a.name.eq_ignore_ascii_case(&id)) {
            return id;
        }
        h = h.wrapping_add(0x9e37_79b9_7f4a_7c15);
    }
}
