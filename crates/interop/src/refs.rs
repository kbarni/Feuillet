//! What an export needs from the whole document before its blocks can be written one by one:
//! cross-references as text ("Fig. 2", "Tableau 1", in the document's language), numbered captions,
//! footnotes as notes at their reference, callouts as quotes, and no attributes left in the text.
//!
//! [`prepare`] turns the document into the simpler blocks [`crate::flow`] reads (tables, code and formulas
//! as Markdown source) and remembers what each one is for; [`Prepared::place`]
//! then finishes the paragraphs made from a block, and [`Prepared::finish`] puts the notes in the text.

use std::collections::HashMap;
use std::ops::Range;

use craft_flow::{FBlock, Fmt, Inline, Para};
use craft_wordmodel::Align;
use feuillet_core::comments;
use feuillet_core::inline::{self, Token};
use feuillet_core::numbering::Numbers;
use feuillet_core::{BlockKind, Document, Mark, NewBlock, Span, spans};
use feuillet_md::write_blocks;

use crate::Problem;
use crate::cells::Cells;

/// Footnote `n` stands in the text as this char plus `n` (private use, plane 15) until the paragraphs are
/// built: a char goes through every Markdown reader and mark untouched.
const NOTE: u32 = 0xF_0000;
const MAX_NOTES: usize = 0xFFFD;

/// File types an embed (`![[plot.png]]`) shows as a picture.
const PICTURES: [&str; 8] = ["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "tiff"];

/// What a prepared block is for.
#[derive(Clone, Debug, PartialEq)]
enum Role {
    Text,
    Figure { align: Align, captioned: bool },
    Caption { align: Align, before: bool },
}

#[derive(Clone, Debug)]
struct Place {
    role: Role,
    /// The footnote the block is part of.
    note: Option<usize>,
}

/// The document ready to be written, block by block.
pub struct Prepared {
    pub doc: Document,
    places: Vec<Place>,
    notes: Vec<Vec<FBlock>>,
    unknown: Vec<String>,
    /// The pictures in tables.
    pub cells: Cells,
}

pub fn prepare(doc: &Document, load: &dyn Fn(&str) -> Option<Vec<u8>>) -> Prepared {
    let numbers = Numbers::of(doc);
    let mut defs = HashMap::new();
    for (i, b) in doc.blocks().iter().enumerate() {
        if let BlockKind::FootnoteDef { label } = &b.kind {
            defs.entry(label.clone()).or_insert_with(|| doc.group(i));
        }
    }
    let blocks: Vec<NewBlock> = doc.blocks().iter().map(NewBlock::from).collect();
    let mut w = Writer {
        blocks: &blocks,
        numbers,
        defs,
        load,
        used: Vec::new(),
        written: 0,
        out: Vec::new(),
        places: Vec::new(),
        unknown: Vec::new(),
        cells: Cells::default(),
    };
    w.run(0..blocks.len(), &Ctx::default());
    w.write_notes();
    let notes = vec![Vec::new(); w.used.len()];
    let mut out = Document::from_blocks(w.out);
    out.front_matter.clone_from(&doc.front_matter);
    Prepared {
        doc: out,
        places: w.places,
        notes,
        unknown: w.unknown,
        cells: w.cells,
    }
}

impl Prepared {
    /// Whether block `i` is a figure whose caption is a block of its own.
    pub fn is_figure(&self, i: usize) -> bool {
        matches!(self.places.get(i), Some(p) if matches!(p.role, Role::Figure { .. }))
    }

    /// Whether block `i` is in a footnote: it doesn't end the list around the reference.
    pub fn in_note(&self, i: usize) -> bool {
        self.places.get(i).is_some_and(|p| p.note.is_some())
    }

    /// Finishes what block `i` was written as, `out[from..]`.
    pub fn place(&mut self, i: usize, out: &mut Vec<FBlock>, from: usize) {
        let Some(place) = self.places.get(i).cloned() else {
            return;
        };
        match place.role {
            Role::Text => {}
            Role::Figure { align, captioned } => {
                let picture = |i: &Inline| matches!(i, Inline::Image(_));
                let missing =
                    |b: &FBlock| matches!(b, FBlock::Para(p) if !p.inlines.iter().any(picture));
                if captioned && out[from..].iter().all(missing) {
                    // The caption says what the missing picture was.
                    out.truncate(from);
                }
                for p in paras(&mut out[from..]) {
                    p.align = Some(align);
                    p.keep_next = captioned;
                }
            }
            Role::Caption { align, before } => {
                for p in paras(&mut out[from..]) {
                    p.align = Some(align);
                    p.keep_next = before;
                    for i in &mut p.inlines {
                        if let Inline::Text(_, f) = i {
                            f.italic = true;
                        }
                    }
                }
            }
        }
        if let Some(slot) = place.note.and_then(|n| self.notes.get_mut(n)) {
            slot.extend(out.drain(from..));
        }
    }

    /// Puts the footnotes at their references, and reports references to nothing.
    pub fn finish(self, blocks: &mut [FBlock], problems: &mut Vec<Problem>) {
        if !self.notes.is_empty() {
            insert_notes(blocks, &self.notes);
        }
        let mut unknown = self.unknown;
        unknown.sort();
        unknown.dedup();
        if !unknown.is_empty() {
            problems.push(Problem::UnknownReferences(unknown));
        }
    }
}

fn paras(blocks: &mut [FBlock]) -> impl Iterator<Item = &mut Para> {
    blocks.iter_mut().filter_map(|b| match b {
        FBlock::Para(p) => Some(p),
        FBlock::Table(_) => None,
    })
}

fn insert_notes(blocks: &mut [FBlock], notes: &[Vec<FBlock>]) {
    let note_of = |c: char| {
        let n = (c as u32).checked_sub(NOTE)?;
        notes.get(usize::try_from(n).ok()?)
    };
    for b in blocks {
        match b {
            FBlock::Para(p) => {
                let has = |i: &Inline| matches!(i, Inline::Text(t, _) if t.chars().any(|c| note_of(c).is_some()));
                if !p.inlines.iter().any(has) {
                    continue;
                }
                for i in std::mem::take(&mut p.inlines) {
                    let Inline::Text(text, fmt) = i else {
                        p.inlines.push(i);
                        continue;
                    };
                    let mut run = String::new();
                    for c in text.chars() {
                        let Some(content) = note_of(c) else {
                            run.push(c);
                            continue;
                        };
                        p.push_text(&std::mem::take(&mut run), &fmt);
                        p.inlines.push(Inline::Note {
                            endnote: false,
                            custom: String::new(),
                            blocks: content.clone(),
                            fmt: Fmt::default(),
                        });
                    }
                    p.push_text(&run, &fmt);
                }
            }
            FBlock::Table(t) => {
                for cell in t.rows.iter_mut().flatten() {
                    insert_notes(&mut cell.blocks, notes);
                }
            }
        }
    }
}

/// Where the blocks being written are.
#[derive(Clone, Debug, Default)]
struct Ctx {
    /// In a callout: its paragraphs are quotes.
    quoted: bool,
    /// In this footnote.
    note: Option<usize>,
}

struct Writer<'a> {
    blocks: &'a [NewBlock],
    numbers: Numbers,
    /// Footnote definitions by label.
    defs: HashMap<String, Range<usize>>,
    load: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    /// Labels of the notes, in the order of their references (a note referred to twice is there twice).
    used: Vec<String>,
    /// How many of them have been written.
    written: usize,
    out: Vec<NewBlock>,
    places: Vec<Place>,
    unknown: Vec<String>,
    cells: Cells,
}

impl Writer<'_> {
    fn push(&mut self, mut b: NewBlock, role: Role, ctx: &Ctx) {
        b.depth = 0;
        self.out.push(b);
        self.places.push(Place {
            role,
            note: ctx.note,
        });
    }

    /// Writes a range of blocks. Notes are written right after the block that refers to them (after the
    /// list, when it is in one), so citations in them are numbered in reading order.
    fn run(&mut self, range: Range<usize>, ctx: &Ctx) {
        let blocks = self.blocks;
        let mut i = range.start;
        while i < range.end {
            let inside = blocks[i + 1..range.end]
                .iter()
                .take_while(|b| b.depth > blocks[i].depth)
                .count();
            let next = i + 1 + inside;
            self.block(i..next, ctx);
            i = next;
            let in_list = i < range.end && matches!(blocks[i].kind, BlockKind::ListItem { .. });
            if ctx.note.is_none() && !in_list {
                self.write_notes();
            }
        }
    }

    fn write_notes(&mut self) {
        while let Some(label) = self.used.get(self.written) {
            let ctx = Ctx {
                quoted: false,
                note: Some(self.written),
            };
            self.written += 1;
            if let Some(range) = self.defs.get(label).cloned() {
                self.note(range, &ctx);
            }
        }
    }

    /// The content of a footnote definition: its own text, then the blocks in it.
    fn note(&mut self, range: Range<usize>, ctx: &Ctx) {
        let def = &self.blocks[range.start];
        if !def.text.is_empty() {
            let mut first = def.clone();
            first.kind = BlockKind::Paragraph;
            self.resolve(&mut first, ctx);
            self.push(first, Role::Text, ctx);
        }
        self.run(range.start + 1..range.end, ctx);
    }

    fn block(&mut self, range: Range<usize>, ctx: &Ctx) {
        let b = &self.blocks[range.start];
        match &b.kind {
            // Written at its reference; a note nothing refers to is left out, as Pandoc does.
            BlockKind::FootnoteDef { .. } => {}
            BlockKind::Callout { kind, .. } => {
                let mut title = b.clone();
                title.kind = BlockKind::Quote;
                self.resolve(&mut title, ctx);
                if title.text.trim().is_empty() {
                    title = NewBlock::new(BlockKind::Quote, capitalized(kind));
                }
                let len = title.text.chars().count();
                title.spans = spans::with_mark(&title.spans, 0, len, &Mark::Bold, true);
                self.push(title, Role::Text, ctx);
                let inside = Ctx {
                    quoted: true,
                    ..ctx.clone()
                };
                self.run(range.start + 1..range.end, &inside);
            }
            BlockKind::Image { .. } => self.image(b, ctx),
            BlockKind::Table(_) => self.table(b, ctx),
            BlockKind::Math { .. } => {
                // Its text stands for the formula, number included (see [`crate::math`]).
                let text = NewBlock::new(BlockKind::Paragraph, b.text.clone());
                self.push(text, Role::Text, ctx);
            }
            BlockKind::Code { .. } => {
                let raw = NewBlock::new(BlockKind::Raw, source(b));
                self.push(raw, Role::Text, ctx);
            }
            BlockKind::Raw if comments::only_comments(&b.text) => {}
            _ => {
                let original = b;
                let mut b = b.clone();
                self.resolve(&mut b, ctx);
                // Only notes to self: nothing is left, unless ideas are under it.
                let above = matches!(b.kind, BlockKind::ListItem { .. })
                    && (self.blocks.get(range.end)).is_some_and(|n| {
                        matches!(n.kind, BlockKind::ListItem { .. }) && n.indent > b.indent
                    });
                if b.text.trim().is_empty() && !original.text.trim().is_empty() && !above {
                    return;
                }
                if ctx.quoted && b.kind == BlockKind::Paragraph {
                    b.kind = BlockKind::Quote;
                }
                self.push(b, Role::Text, ctx);
            }
        }
    }

    fn image(&mut self, b: &NewBlock, ctx: &Ctx) {
        let BlockKind::Image { url, attrs } = &b.kind else {
            return;
        };
        let align = match attrs.get("align") {
            Some("left") => Align::Left,
            Some("right") => Align::Right,
            _ => Align::Center,
        };
        let mut caption = b.clone();
        self.resolve(&mut caption, ctx);
        // The picture's description for screen readers: the caption, without its notes.
        let alt: String = caption.text.chars().filter(|c| !is_note(*c)).collect();
        let mut attrs = attrs.clone();
        let label = attrs.id.take();
        let kind = BlockKind::Image {
            url: url.clone(),
            attrs: attrs.clone(),
        };
        let text = source(&NewBlock::new(kind, alt));
        let raw = text.chars().count() - attrs.to_string().chars().count();
        let picture =
            NewBlock::new(BlockKind::Paragraph, text).spans(vec![Span::new(0, raw, Mark::Raw)]);
        let caption = self.caption(label, caption);
        let role = Role::Figure {
            align,
            captioned: caption.is_some(),
        };
        self.push(picture, role, ctx);
        if let Some(c) = caption {
            let role = Role::Caption {
                align,
                before: false,
            };
            self.push(c, role, ctx);
        }
    }

    fn table(&mut self, b: &NewBlock, ctx: &Ctx) {
        let mut b = b.clone();
        self.resolve(&mut b, ctx);
        if let BlockKind::Table(t) = &mut b.kind {
            let read = feuillet_md::read(&t.caption);
            let mut text = match read.blocks() {
                [p] if p.kind == BlockKind::Paragraph => NewBlock::from(p),
                _ => NewBlock::new(BlockKind::Paragraph, t.caption.clone()),
            };
            let label = std::mem::take(&mut t.attrs).id;
            t.caption = String::new();
            self.resolve(&mut text, ctx);
            if let Some(c) = self.caption(label, text) {
                // Tables start at the left margin: so does what is above them.
                let role = Role::Caption {
                    align: Align::Left,
                    before: true,
                };
                self.push(c, role, ctx);
            }
        }
        self.cells.split(&mut b);
        self.cells.extract(&mut b, self.load);
        let raw = NewBlock::new(BlockKind::Raw, source(&b));
        self.push(raw, Role::Text, ctx);
    }

    /// A caption as a paragraph, with its number; `None` when there is nothing to say.
    fn caption(&self, label: Option<String>, text: NewBlock) -> Option<NewBlock> {
        let mut c = text;
        c.kind = BlockKind::Paragraph;
        let has_text = !c.text.trim().is_empty();
        let label = label.filter(|l| l.starts_with("fig:") || l.starts_with("tbl:"));
        if let Some(mut number) = label.and_then(|l| self.numbers.shown(&l)) {
            if has_text {
                number.push_str(" — ");
            }
            replace(&mut c, 0, 0, &number);
        }
        (!c.text.trim().is_empty()).then_some(c)
    }

    /// Puts what a reader sees in place of the references, footnotes, embedded pictures and heading
    /// attributes of a block's text.
    fn resolve(&mut self, b: &mut NewBlock, ctx: &Ctx) {
        let found = inline::tokens_in(&b.kind, &b.text, &b.spans);
        // In order, so notes are numbered as they are read; then from the end, so the offsets hold.
        let mut changes = Vec::new();
        for f in found {
            let with = match &f.token {
                Token::Ref { label } => match self.numbers.shown(label) {
                    Some(s) => s,
                    None => {
                        self.unknown.push(format!("@{label}"));
                        continue;
                    }
                },
                Token::Footnote { label } => match self.defs.get(label).cloned() {
                    Some(def) if ctx.note.is_some() => self.note_in_note(def),
                    Some(_) if self.used.len() < MAX_NOTES => {
                        self.used.push(label.clone());
                        marker(self.used.len() - 1)
                    }
                    _ => {
                        self.unknown.push(format!("[^{label}]"));
                        continue;
                    }
                },
                Token::Comment { .. } => continue,
                Token::Attrs(_) => String::new(),
                Token::Wiki(w) if w.embed => {
                    let Some((image, attrs)) = self.embedded(w) else {
                        continue;
                    };
                    changes.push((f.end, f.end, attrs, false));
                    changes.push((f.start, f.end, image, true));
                    continue;
                }
                // Other documents don't go with the file: the text a reader sees stays.
                Token::Wiki(w) => w.shown(),
                _ => continue,
            };
            changes.push((f.start, f.end, with, false));
        }
        let notes = comments::ranges(&b.kind, &b.text, &b.spans);
        changes.extend(notes.into_iter().map(|(a, z)| (a, z, String::new(), false)));
        changes.sort_by_key(|(start, end, _, _)| (*start, *end));
        for (start, end, with, raw) in changes.into_iter().rev() {
            replace(b, start, end, &with);
            if !raw {
                let to = start + with.chars().count();
                b.spans = spans::with_mark(&b.spans, start, to, &Mark::Raw, false);
            }
        }
    }

    /// A note referred to in another note: its text, in brackets (notes don't nest).
    fn note_in_note(&self, def: Range<usize>) -> String {
        let text: Vec<String> = self.blocks[def]
            .iter()
            .map(|b| {
                let mut b = b.clone();
                let notes: Vec<_> = inline::tokens_in(&b.kind, &b.text, &b.spans)
                    .into_iter()
                    .filter(|f| matches!(f.token, Token::Footnote { .. }))
                    .collect();
                for f in notes.iter().rev() {
                    replace(&mut b, f.start, f.end, "");
                }
                b.text
            })
            .collect();
        format!(" ({})", text.join(" ").trim())
    }

    /// `![[plot.png|300]]` as a Markdown image and its attributes, when the file is one of the
    /// document's (in its folder or its `attachments/`).
    fn embedded(&self, w: &inline::Wiki) -> Option<(String, String)> {
        let ext = w.target.rsplit_once('.')?.1.to_ascii_lowercase();
        if !PICTURES.contains(&ext.as_str()) {
            return None;
        }
        let path = [w.target.clone(), format!("attachments/{}", w.target)]
            .into_iter()
            .find(|p| !p.contains(['<', '>', '\\']) && (self.load)(p).is_some())?;
        // Percent signs would be read as escapes.
        let path = path.replace('%', "%25");
        let alias = w.alias.clone().unwrap_or_default();
        let width = alias.split('x').next().and_then(|n| n.parse::<u32>().ok());
        Some(match width {
            Some(n) => (format!("![](<{path}>)"), format!("{{width={n}px}}")),
            None => {
                let alt = alias.replace(['[', ']', '\\'], "");
                (format!("![{alt}](<{path}>)"), String::new())
            }
        })
    }
}

fn marker(n: usize) -> String {
    u32::try_from(n)
        .ok()
        .and_then(|n| char::from_u32(NOTE + n))
        .map(String::from)
        .unwrap_or_default()
}

fn is_note(c: char) -> bool {
    (NOTE..=NOTE + 0xFFFD).contains(&(c as u32))
}

fn source(b: &NewBlock) -> String {
    let mut b = b.clone();
    b.depth = 0;
    write_blocks(None, &[b]).trim_end().to_owned()
}

/// Replaces chars `start..end` of a block's text. Marks over all of it cover the new text; text put
/// between two marks, or at the start of one, is outside them.
pub(crate) fn replace(b: &mut NewBlock, start: usize, end: usize, with: &str) {
    let chars: Vec<char> = b.text.chars().collect();
    let (start, end) = (start.min(chars.len()), end.min(chars.len()));
    let new = start + with.chars().count();
    b.text = chars[..start]
        .iter()
        .copied()
        .chain(with.chars())
        .chain(chars[end..].iter().copied())
        .collect();
    let insert = start == end;
    let moved = |p: usize, is_end: bool| {
        if p < start || (p == start && (is_end || !insert)) {
            p
        } else if p >= end {
            p - end + new
        } else if is_end {
            new
        } else {
            start
        }
    };
    for s in &mut b.spans {
        s.start = moved(s.start, false);
        s.end = moved(s.end, true);
    }
    b.spans.retain(|s| s.start < s.end);
}

/// `warning` → `Warning`: the title of a callout without one, as Obsidian shows it.
fn capitalized(kind: &str) -> String {
    let kind = kind.to_lowercase();
    let mut chars = kind.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_follow_the_text_around_a_replacement() {
        let mut b = NewBlock::new(BlockKind::Paragraph, "abcdef").spans(vec![
            Span::new(0, 2, Mark::Bold),
            Span::new(1, 5, Mark::Italic),
            Span::new(4, 6, Mark::Strike),
        ]);
        replace(&mut b, 2, 4, "xyz");
        assert_eq!(b.text, "abxyzef");
        let at: Vec<(usize, usize)> = b.spans.iter().map(|s| (s.start, s.end)).collect();
        assert_eq!(at, [(0, 2), (1, 6), (5, 7)]);
        replace(&mut b, 0, 0, "--");
        assert_eq!(b.spans[0].start, 2, "text put before a mark is outside it");
    }
}
