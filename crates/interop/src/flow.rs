//! `core::Document` ⇄ `craft_flow::Flow`.
//!
//! Out: each block becomes a paragraph of the matching kind; a `Raw` block (table, code, anything the
//! editor keeps as Markdown source) goes through craft-markdown, so a table is a real table in the file;
//! a checklist item starts with ☐ or ☒; title, author, tags, description and date of the front matter
//! become the file's properties. An image becomes the picture itself, at the width its attributes give;
//! a paragraph that is only an image is a centred figure with its alt text as the caption (as in Pandoc).
//! Citations come out in the document's style, and the bibliography where `::: {#refs}` stands or at the
//! end (see [`crate::cite`]).
//!
//! In: the reverse. Code paragraphs become one fenced code block, tables become Markdown tables (as `Raw`
//! blocks), and what has no place in a Markdown document is counted in [`Losses`].

use std::collections::HashMap;
use std::sync::Arc;

use craft_flow::{FBlock, FTable, Flow, Fmt, Inline, Kind, ListInfo, Meta, Para};
use craft_wordmodel::{Align, Rgb};
use feuillet_core::props::{self, Value};
use feuillet_core::{BlockKind, Document, Mark, NewBlock, Span, spans};

use crate::cite::{self, Runs};
use crate::{Losses, Problem, images};

/// The background a highlight is written with (and any background read back as a highlight).
const HIGHLIGHT: Rgb = Rgb(255, 240, 120);
/// The colour links are written in (Word's own link colour).
const LINK: Rgb = Rgb(0x05, 0x63, 0xC1);
const UNCHECKED: char = '☐';
const CHECKED: char = '☒';

// ---- out -------------------------------------------------------------------------------------------

/// The flow of a document, with the files `load` gives for its images, bibliography and citation
/// style, and what couldn't be done as the document asks.
pub fn to_flow(doc: &Document, load: &dyn Fn(&str) -> Option<Vec<u8>>) -> (Flow, Vec<Problem>) {
    let built = build(doc, load);
    (built.flow, built.problems)
}

/// A document's flow, what couldn't be done, and where each picture in it came from.
pub(crate) struct Built {
    pub flow: Flow,
    pub problems: Vec<Problem>,
    /// Each embedded picture's bytes (shared with its `Img`) and the path the document gives it.
    pub sources: Vec<(Arc<Vec<u8>>, String)>,
}

pub(crate) fn build(doc: &Document, load: &dyn Fn(&str) -> Option<Vec<u8>>) -> Built {
    // Footnote definitions are read into blocks of their own (see `footnotes`), so what they hold
    // (formatting, citations, pictures) is exported like the rest.
    let (work, owners) = footnotes(doc);
    let mut problems = Vec::new();
    let cited = cite::cite(&work, load, &mut problems);
    let mut c = Converter {
        load,
        cited,
        sources: Vec::new(),
        missing: 0,
        notes: HashMap::new(),
    };
    // The notes first: the references in the text need them.
    let mut notes: HashMap<String, Vec<FBlock>> = HashMap::new();
    let mut lists = Lists::default();
    let mut last = None;
    for (i, b) in work.blocks().iter().enumerate() {
        let Some(label) = &owners[i] else {
            continue;
        };
        if last != Some(label) {
            lists = Lists::default();
            last = Some(label);
        }
        let out = c.block(i, b, &mut lists, true);
        notes.entry(label.clone()).or_default().extend(out);
    }
    c.notes = notes;
    let mut blocks = Vec::new();
    let mut lists = Lists::default();
    for (i, b) in work.blocks().iter().enumerate() {
        if owners[i].is_some() {
            continue;
        }
        if c.cited.refs_at == Some(i) {
            lists.end();
            blocks.extend(
                c.cited
                    .bibliography
                    .iter()
                    .map(|r| FBlock::Para(para_of(r))),
            );
            continue;
        }
        blocks.extend(c.block(i, b, &mut lists, false));
    }
    if c.cited.refs_at.is_none() && !c.cited.bibliography.is_empty() {
        if let Some(title) = &c.cited.title {
            let mut h = Para {
                kind: Kind::Heading(1),
                ..Para::default()
            };
            h.push_text(title, &Fmt::default());
            blocks.push(FBlock::Para(h));
        }
        blocks.extend(
            c.cited
                .bibliography
                .iter()
                .map(|r| FBlock::Para(para_of(r))),
        );
    }
    if c.missing > 0 {
        problems.insert(0, Problem::MissingImages(c.missing));
    }
    let flow = Flow {
        blocks,
        meta: meta_of(doc.front_matter.as_deref()),
    };
    Built {
        flow,
        problems,
        sources: c.sources,
    }
}

/// The document with each footnote definition (`[^label]: …`, a `Raw` block) read into the blocks it
/// holds, and for each block the label of the definition it belongs to.
fn footnotes(doc: &Document) -> (Document, Vec<Option<String>>) {
    let copy = |b: &feuillet_core::Block| NewBlock {
        kind: b.kind.clone(),
        text: b.text.clone(),
        spans: b.spans.clone(),
        indent: b.indent,
    };
    let mut blocks = Vec::new();
    let mut owners = Vec::new();
    for b in doc.blocks() {
        if b.kind == BlockKind::Raw
            && let Some((label, body)) = definition(&b.text)
        {
            for inner in feuillet_md::read(&body).blocks() {
                if inner.kind == BlockKind::Paragraph && inner.text.trim().is_empty() {
                    continue;
                }
                blocks.push(copy(inner));
                owners.push(Some(label.clone()));
            }
        } else {
            blocks.push(copy(b));
            owners.push(None);
        }
    }
    let mut work = Document::from_blocks(blocks);
    work.front_matter.clone_from(&doc.front_matter);
    (work, owners)
}

/// A footnote definition's label and its Markdown (continuation lines without their indentation).
fn definition(text: &str) -> Option<(String, String)> {
    let rest = text.strip_prefix("[^")?;
    let (label, rest) = rest.split_once("]:")?;
    if label.is_empty() || label.contains(char::is_whitespace) || label.contains(['[', ']']) {
        return None;
    }
    let mut lines = rest.split('\n');
    let mut body = lines.next().unwrap_or("").trim_start().to_owned();
    for line in lines {
        body.push('\n');
        let line = line
            .strip_prefix("    ")
            .or_else(|| line.strip_prefix('\t'))
            .unwrap_or(line.trim_start());
        body.push_str(line);
    }
    Some((label.to_owned(), body))
}

/// A footnote reference: `[^label]`.
fn reference(raw: &str) -> Option<&str> {
    raw.strip_prefix("[^")?.strip_suffix(']')
}

/// Turns the document's blocks into flow blocks.
struct Converter<'a> {
    load: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    cited: cite::Cited,
    /// Each embedded picture's bytes and path.
    sources: Vec<(Arc<Vec<u8>>, String)>,
    /// Images that couldn't be loaded.
    missing: usize,
    /// The footnotes, by label, for the references in the text.
    notes: HashMap<String, Vec<FBlock>>,
}

impl Converter<'_> {
    /// The flow blocks of block `i`. In a footnote (`in_note`), a citation that a note style would put in
    /// a note of its own is written in place.
    fn block(
        &mut self,
        i: usize,
        b: &feuillet_core::Block,
        lists: &mut Lists,
        in_note: bool,
    ) -> Vec<FBlock> {
        let list_id = match &b.kind {
            BlockKind::ListItem { ordered, .. } => lists.id(b.indent.min(8), *ordered),
            _ => {
                lists.end();
                0
            }
        };
        let kind = match &b.kind {
            BlockKind::Raw => return craft_markdown::parse(&b.text).blocks,
            BlockKind::Divider => {
                return vec![FBlock::Para(Para {
                    kind: Kind::Rule,
                    ..Para::default()
                })];
            }
            kind => kind,
        };
        let mut p = Para {
            kind: match kind {
                BlockKind::Heading(n) => Kind::Heading((*n).clamp(1, 6)),
                BlockKind::Quote => Kind::Quote,
                _ => Kind::Normal,
            },
            ..Para::default()
        };
        if let BlockKind::ListItem { ordered, checked } = kind {
            p.list = Some(ListInfo {
                ordered: *ordered,
                level: b.indent.min(8),
                list: list_id,
                ..ListInfo::default()
            });
            if let Some(done) = checked {
                let mark = if *done { CHECKED } else { UNCHECKED };
                p.push_text(&format!("{mark} "), &Fmt::default());
            }
        }
        let pics = pictures(&b.text, &b.spans, self.load);
        self.missing += pics.iter().filter(|p| p.img.is_none()).count();
        let caption = match (&b.kind, pics.as_slice()) {
            (BlockKind::Paragraph, [pic]) if pic.alone && !pic.alt.trim().is_empty() => {
                Some(pic.alt.clone())
            }
            _ => None,
        };
        self.sources.extend(pics.iter().filter_map(|pic| {
            let img = pic.img.as_ref()?;
            Some((img.data.clone(), pic.dest.clone()))
        }));
        let mut subs: Vec<Sub> = pics
            .into_iter()
            .map(|pic| Sub {
                start: pic.start,
                end: pic.end,
                content: Content::Picture {
                    img: pic.img,
                    alt: pic.alt,
                },
            })
            .collect();
        for c in self.cited.cites.remove(&i).unwrap_or_default() {
            let (runs, note) = match (in_note, c.note) {
                (true, Some(note)) => (note, None),
                (_, note) => (c.runs, note),
            };
            subs.push(Sub {
                start: c.start,
                end: c.end,
                content: Content::Cite { runs, note },
            });
        }
        // Footnote references, outside notes.
        if !in_note {
            let chars: Vec<char> = b.text.chars().collect();
            for s in b.spans.iter().filter(|s| s.mark == Mark::Raw) {
                let raw: String = chars[s.start.min(chars.len())..s.end.min(chars.len())]
                    .iter()
                    .collect();
                if let Some(blocks) = reference(&raw).and_then(|l| self.notes.get(l)) {
                    subs.push(Sub {
                        start: s.start,
                        end: s.end,
                        content: Content::Note(blocks.clone()),
                    });
                }
            }
        }
        push_inlines(&mut p, &b.text, &b.spans, &subs);
        let Some(caption) = caption else {
            return vec![FBlock::Para(p)];
        };
        p.align = Some(Align::Center);
        p.keep_next = true;
        let mut c = Para {
            align: Some(Align::Center),
            ..Para::default()
        };
        c.push_text(
            caption.trim(),
            &Fmt {
                italic: true,
                ..Fmt::default()
            },
        );
        vec![FBlock::Para(p), FBlock::Para(c)]
    }
}

/// The flow with its footnotes as numbered notes after a rule at the end, for writers that drop
/// footnotes (HTML, LaTeX).
pub fn endnotes(flow: &Flow) -> Flow {
    fn walk(blocks: &mut [FBlock], notes: &mut Vec<Vec<FBlock>>) {
        for b in blocks {
            match b {
                FBlock::Para(p) => {
                    for i in &mut p.inlines {
                        if let Inline::Note { blocks, .. } = i {
                            notes.push(std::mem::take(blocks));
                            let mark = Fmt {
                                sup: true,
                                ..Fmt::default()
                            };
                            *i = Inline::Text(notes.len().to_string(), mark);
                        }
                    }
                }
                FBlock::Table(t) => {
                    for row in &mut t.rows {
                        for cell in row {
                            walk(&mut cell.blocks, notes);
                        }
                    }
                }
            }
        }
    }
    let mut out = flow.clone();
    let mut notes = Vec::new();
    walk(&mut out.blocks, &mut notes);
    if notes.is_empty() {
        return out;
    }
    out.blocks.push(FBlock::Para(Para {
        kind: Kind::Rule,
        ..Para::default()
    }));
    for (n, blocks) in notes.into_iter().enumerate() {
        // The number before the note's first paragraph; its other blocks follow as they are.
        let mut number = Some(format!("{}. ", n + 1));
        for b in blocks {
            match b {
                FBlock::Para(mut q) => {
                    if let Some(number) = number.take() {
                        q.inlines.insert(0, Inline::Text(number, Fmt::default()));
                    }
                    out.blocks.push(FBlock::Para(q));
                }
                table => out.blocks.push(table),
            }
        }
        if let Some(number) = number {
            let mut p = Para::default();
            p.push_text(&number, &Fmt::default());
            out.blocks.push(FBlock::Para(p));
        }
    }
    out
}

/// What replaces chars `start..end` of a block's text in the flow.
struct Sub {
    start: usize,
    end: usize,
    content: Content,
}

enum Content {
    /// An image: the picture, or its alt text when it couldn't be loaded.
    Picture {
        img: Option<craft_flow::Img>,
        alt: String,
    },
    /// A citation: text, then a footnote in a note style.
    Cite { runs: Runs, note: Option<Runs> },
    /// A footnote reference: the note.
    Note(Vec<FBlock>),
}

/// A paragraph of formatted runs.
fn para_of(runs: &Runs) -> Para {
    let mut p = Para::default();
    for (t, f) in runs {
        p.push_text(t, f);
    }
    p
}

/// `base` with what `add` sets on top.
fn merge(base: &Fmt, add: &Fmt) -> Fmt {
    let mut f = base.clone();
    f.bold |= add.bold;
    f.italic |= add.italic;
    f.underline |= add.underline;
    f.sup |= add.sup;
    f.sub |= add.sub;
    if add.link.is_some() {
        f.link.clone_from(&add.link);
    }
    f
}

/// An image of a block's text: chars `start..end` hold its source and its attributes.
struct Picture {
    start: usize,
    end: usize,
    alt: String,
    /// The path (or URL) the document gives.
    dest: String,
    /// The picture, or `None` when it couldn't be loaded.
    img: Option<craft_flow::Img>,
    /// The image (with blanks around it) is the whole text.
    alone: bool,
}

/// The images of a block's text: `Raw` spans that are exactly one image, with the attribute block
/// right after them.
fn pictures(text: &str, marks: &[Span], load: &dyn Fn(&str) -> Option<Vec<u8>>) -> Vec<Picture> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    for s in marks.iter().filter(|s| s.mark == Mark::Raw) {
        let (start, end) = (s.start.min(chars.len()), s.end.min(chars.len()));
        let src: String = chars[start..end].iter().collect();
        let Some(image) = images::parse(&src) else {
            continue;
        };
        let after: String = chars[end..].iter().collect();
        let (attr_len, w, h) = images::attributes(&after).unwrap_or((0, None, None));
        let end = end + attr_len;
        let data = match craft_flow::data_uri(&image.dest) {
            Some(d) => Some(d),
            None if images::is_remote(&image.dest) => None,
            None => load(&image.dest),
        };
        let img = data.and_then(|d| craft_flow::make_img(d, w, h, &image.alt));
        let blank = |r: &[char]| r.iter().all(|c| c.is_whitespace());
        out.push(Picture {
            start,
            end,
            alone: blank(&chars[..start]) && blank(&chars[end..]),
            alt: image.alt,
            dest: image.dest,
            img,
        });
    }
    out
}

/// List ids for Word. A Word list gives each level one style (numbered or bulleted), fixed the first time
/// the level is used, and a list that shows up again goes on with its numbering. Markdown instead starts
/// a new list when the marker changes. So an item takes its parent's list (or, at the top, the run's),
/// unless that list already uses the other style at its level: then it starts a list of its own.
#[derive(Default)]
struct Lists {
    /// Per level, the list the current items at that level belong to.
    stack: Vec<u32>,
    /// Per list, the style each level uses.
    kinds: std::collections::HashMap<u32, [Option<bool>; 9]>,
    next: u32,
}

impl Lists {
    fn id(&mut self, level: u8, ordered: bool) -> u32 {
        let l = usize::from(level);
        // Going back up ends the deeper sub-lists; a sibling continues its level's list.
        let candidate = match (
            self.stack.get(l),
            l.checked_sub(1).and_then(|p| self.stack.get(p)),
        ) {
            (Some(&same), _) => Some(same),
            (None, Some(&parent)) => Some(parent),
            (None, None) => None,
        };
        self.stack.truncate(l);
        let fits = |id: &u32, kinds: &std::collections::HashMap<u32, [Option<bool>; 9]>| {
            kinds
                .get(id)
                .and_then(|k| k[l])
                .is_none_or(|k| k == ordered)
        };
        let id = match candidate {
            Some(id) if fits(&id, &self.kinds) => id,
            _ => {
                self.next += 1;
                self.next
            }
        };
        self.kinds.entry(id).or_default()[l] = Some(ordered);
        // Levels skipped (deeper than the item above allows) can't happen: the model nests one at a time.
        self.stack.resize(l, id);
        self.stack.push(id);
        id
    }

    fn end(&mut self) {
        self.stack.clear();
    }
}

/// The text with its marks as formatted runs, with `subs` (images, citations) in place of their source;
/// other raw inline source (a footnote…) goes through craft-markdown in the formatting around it.
fn push_inlines(p: &mut Para, text: &str, marks: &[Span], subs: &[Sub]) {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let byte = |c: usize| chars.get(c).map_or(text.len(), |(b, _)| *b);
    let mut cuts: Vec<usize> = vec![0, chars.len()];
    for s in marks {
        cuts.extend([s.start.min(chars.len()), s.end.min(chars.len())]);
    }
    for sub in subs {
        cuts.extend([sub.start.min(chars.len()), sub.end.min(chars.len())]);
    }
    cuts.sort_unstable();
    cuts.dedup();
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if a == b {
            continue;
        }
        let seg = &text[byte(a)..byte(b)];
        let mut fmt = Fmt::default();
        let mut raw = false;
        for s in marks.iter().filter(|s| s.start <= a && b <= s.end) {
            match &s.mark {
                Mark::Bold => fmt.bold = true,
                Mark::Italic => fmt.italic = true,
                Mark::Underline => fmt.underline = true,
                Mark::Strike => fmt.strike = true,
                Mark::Code => fmt.code = true,
                Mark::Highlight => fmt.background = Some(HIGHLIGHT),
                Mark::Link(url) => {
                    // Shown as links usually are on paper, as Word's own links are.
                    fmt.link = Some(Arc::from(url.as_str()));
                    fmt.underline = true;
                    fmt.color = Some(LINK);
                }
                Mark::Raw => raw = true,
            }
        }
        if let Some(sub) = subs.iter().find(|s| s.start <= a && b <= s.end) {
            if a != sub.start {
                continue;
            }
            match &sub.content {
                Content::Picture { img: Some(img), .. } => {
                    p.inlines.push(Inline::Image(img.clone()));
                }
                Content::Picture { img: None, alt } => p.push_text(alt, &fmt),
                Content::Note(blocks) => {
                    p.inlines.push(Inline::Note {
                        endnote: false,
                        custom: String::new(),
                        blocks: blocks.clone(),
                        fmt: Fmt::default(),
                    });
                }
                Content::Cite { runs, note } => {
                    for (t, f) in runs {
                        p.push_text(t, &merge(&fmt, f));
                    }
                    if let Some(note) = note {
                        // A note mark sits right after the word: `text [@a]` loses its space.
                        if runs.is_empty()
                            && let Some(Inline::Text(t, _)) = p.inlines.last_mut()
                        {
                            t.truncate(t.trim_end().len());
                        }
                        p.inlines.push(Inline::Note {
                            endnote: false,
                            custom: String::new(),
                            blocks: vec![FBlock::Para(para_of(note))],
                            fmt: Fmt::default(),
                        });
                    }
                }
            }
        } else if raw {
            let refs = craft_markdown::Refs::default();
            p.inlines
                .extend(craft_markdown::parse_inlines(seg, &fmt, 0, &refs));
        } else {
            p.push_text(seg, &fmt);
        }
    }
}

fn text_prop(props: &[props::Property], key: &str) -> String {
    match props.iter().find(|p| p.key == key).map(|p| &p.value) {
        Some(Value::Text(t)) => t.clone(),
        Some(Value::List(items)) => items.join(", "),
        _ => String::new(),
    }
}

fn meta_of(front_matter: Option<&str>) -> Meta {
    let p = props::properties(front_matter);
    let keywords = match text_prop(&p, "keywords") {
        k if k.is_empty() => text_prop(&p, "tags"),
        k => k,
    };
    Meta {
        title: text_prop(&p, "title"),
        author: text_prop(&p, "author"),
        subject: text_prop(&p, "subject"),
        keywords,
        description: text_prop(&p, "description"),
        created: text_prop(&p, "date"),
    }
}

// ---- in --------------------------------------------------------------------------------------------

pub fn from_flow(flow: &Flow) -> (Document, Losses) {
    let mut r = Reader::default();
    for b in &flow.blocks {
        // A title paragraph that repeats the file's title: the title is in the properties already.
        // (Read apart, so a note in it isn't counted.)
        if let FBlock::Para(p) = b
            && p.kind == Kind::Title
            && !flow.meta.title.trim().is_empty()
            && Reader::default().inlines(&p.inlines).0.trim() == flow.meta.title.trim()
        {
            continue;
        }
        r.block(b);
    }
    r.flush_code();
    for (i, body) in std::mem::take(&mut r.notes).into_iter().enumerate() {
        r.blocks.push(NewBlock::new(
            BlockKind::Raw,
            format!("[^{}]: {body}", i + 1),
        ));
    }
    let mut blocks = r.blocks;
    if blocks.is_empty() {
        blocks.push(NewBlock::new(BlockKind::Paragraph, ""));
    }
    let mut doc = Document::from_blocks(blocks);
    doc.front_matter = front_matter_of(&flow.meta);
    (doc, r.losses)
}

#[derive(Default)]
struct Reader {
    blocks: Vec<NewBlock>,
    /// Lines of the code block being read.
    code: Vec<String>,
    losses: Losses,
    /// Footnotes (and endnotes) read so far: the Markdown of each one's definition, after `[^n]: `.
    notes: Vec<String>,
}

impl Reader {
    fn block(&mut self, b: &FBlock) {
        match b {
            FBlock::Para(p) if p.kind == Kind::Code => {
                let (text, _) = self.inlines(&p.inlines);
                self.code.push(text);
            }
            FBlock::Para(p) => {
                self.flush_code();
                self.para(p);
            }
            FBlock::Table(t) => {
                self.flush_code();
                self.table(t);
            }
        }
    }

    fn flush_code(&mut self) {
        if self.code.is_empty() {
            return;
        }
        let body = std::mem::take(&mut self.code).join("\n");
        // A fence longer than any run of backticks inside.
        let longest = body.split(|c| c != '`').map(str::len).max().unwrap_or(0);
        let fence = "`".repeat((longest + 1).max(3));
        self.blocks.push(NewBlock::new(
            BlockKind::Raw,
            format!("{fence}\n{body}\n{fence}"),
        ));
    }

    fn para(&mut self, p: &Para) {
        let (mut text, mut marks) = self.inlines(&p.inlines);
        let mut kind = match p.kind {
            Kind::Heading(n) => BlockKind::Heading(n.clamp(1, 6)),
            Kind::Title => BlockKind::Heading(1),
            Kind::Quote => BlockKind::Quote,
            Kind::Rule => {
                self.blocks.push(NewBlock::new(BlockKind::Divider, ""));
                return;
            }
            Kind::Normal | Kind::Code => BlockKind::Paragraph,
        };
        let mut indent = 0;
        if let Some(list) = &p.list {
            let mut checked = None;
            let mut it = text.chars();
            let first = it.next();
            if let (Some(c @ (UNCHECKED | CHECKED | '☑')), Some(' ')) = (first, it.next()) {
                checked = Some(c != UNCHECKED);
                text = text.chars().skip(2).collect();
                marks = shift(marks, 2);
            }
            kind = BlockKind::ListItem {
                ordered: list.ordered,
                checked,
            };
            // One level deeper than the item above at most.
            let max = match self.blocks.last() {
                Some(prev) if matches!(prev.kind, BlockKind::ListItem { .. }) => prev.indent + 1,
                _ => 0,
            };
            indent = list.level.min(max);
        }
        if text.trim().is_empty() && kind == BlockKind::Paragraph {
            return;
        }
        let mut b = NewBlock::new(kind, text).spans(marks);
        b.indent = indent;
        self.blocks.push(b);
    }

    /// The text of inlines and its marks.
    fn inlines(&mut self, inlines: &[Inline]) -> (String, Vec<Span>) {
        let mut text = String::new();
        let mut marks = Vec::new();
        let mut note_refs = Vec::new();
        let mut push = |text: &mut String, s: &str, fmt: &Fmt| {
            let start = text.chars().count();
            text.push_str(s);
            let end = text.chars().count();
            if start == end {
                return;
            }
            let mut add = |mark| marks.push(Span { start, end, mark });
            if fmt.bold {
                add(Mark::Bold);
            }
            if fmt.italic {
                add(Mark::Italic);
            }
            if fmt.underline {
                add(Mark::Underline);
            }
            if fmt.strike {
                add(Mark::Strike);
            }
            // Inline code in Word or OpenDocument is text in a monospace font.
            if fmt.code || fmt.font.as_deref().is_some_and(monospace) {
                add(Mark::Code);
            }
            if fmt.background.is_some() {
                add(Mark::Highlight);
            }
            if let Some(url) = &fmt.link {
                add(Mark::Link(url.to_string()));
            }
        };
        for i in inlines {
            match i {
                Inline::Text(t, fmt) => push(&mut text, t, fmt),
                Inline::Ruby { base, fmt, .. } => push(&mut text, base, fmt),
                Inline::Control { text: t, fmt, .. } => push(&mut text, t, fmt),
                Inline::Field { result, .. } => push(&mut text, result, &Fmt::default()),
                Inline::Equation { linear, .. } => {
                    self.losses.equations += 1;
                    push(&mut text, linear, &Fmt::default());
                }
                Inline::Image(_) => self.losses.images += 1,
                Inline::Note { blocks, .. } => {
                    // A Markdown footnote: `[^n]` here, its definition at the end of the document.
                    self.notes.push(String::new());
                    let n = self.notes.len();
                    let body = self.note(blocks);
                    if let Some(slot) = self.notes.get_mut(n - 1) {
                        *slot = body;
                    }
                    let start = text.chars().count();
                    text.push_str(&format!("[^{n}]"));
                    let end = text.chars().count();
                    note_refs.push(Span {
                        start,
                        end,
                        mark: Mark::Raw,
                    });
                }
                Inline::Anchor(_) | Inline::AnchorEnd(_) => {}
                _ => self.losses.objects += 1,
            }
        }
        marks.extend(note_refs);
        spans::normalize(&mut marks);
        (text, marks)
    }

    /// A note's paragraphs as the Markdown of a footnote definition: the paragraphs after the first
    /// indented by four spaces, as Markdown continues a footnote.
    fn note(&mut self, blocks: &[FBlock]) -> String {
        let mut paras = Vec::new();
        for b in blocks {
            match b {
                FBlock::Para(p) => {
                    let (text, marks) = self.inlines(&p.inlines);
                    if text.trim().is_empty() {
                        continue;
                    }
                    let one = Document::from_blocks(vec![
                        NewBlock::new(BlockKind::Paragraph, text).spans(marks),
                    ]);
                    paras.push(feuillet_md::write(&one).trim_end().to_owned());
                }
                FBlock::Table(_) => self.losses.objects += 1,
            }
        }
        paras
            .iter()
            .map(|p| p.replace('\n', "\n    "))
            .collect::<Vec<_>>()
            .join("\n\n    ")
    }

    /// A table as a Markdown table, cells as plain text.
    fn table(&mut self, t: &FTable) {
        let rows: Vec<Vec<String>> = t
            .rows
            .iter()
            .map(|row| {
                row.iter()
                    .filter(|c| !c.covered)
                    .map(|c| {
                        let parts: Vec<String> = c
                            .blocks
                            .iter()
                            .filter_map(|b| match b {
                                FBlock::Para(p) => Some(self.inlines(&p.inlines).0),
                                FBlock::Table(_) => {
                                    self.losses.objects += 1;
                                    None
                                }
                            })
                            .collect();
                        parts
                            .join(" ")
                            .replace(['\n', '\r'], " ")
                            .replace('|', "\\|")
                            .trim()
                            .to_owned()
                    })
                    .collect()
            })
            .collect();
        let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
        if cols == 0 {
            return;
        }
        let line = |cells: &[String]| {
            let mut l = String::from("|");
            for i in 0..cols {
                l.push(' ');
                l.push_str(cells.get(i).map_or("", String::as_str));
                l.push_str(" |");
            }
            l
        };
        let mut out = vec![line(&rows[0]), format!("|{}", " --- |".repeat(cols))];
        out.extend(rows[1..].iter().map(|r| line(r)));
        self.blocks
            .push(NewBlock::new(BlockKind::Raw, out.join("\n")));
    }
}

/// Whether a font is a monospace one, by its name.
fn monospace(font: &str) -> bool {
    let f = font.to_lowercase();
    [
        "mono",
        "courier",
        "consolas",
        "menlo",
        "monaco",
        "code",
        "typewriter",
        "fixed",
        "lucida console",
    ]
    .iter()
    .any(|m| f.contains(m))
}

fn shift(marks: Vec<Span>, by: usize) -> Vec<Span> {
    marks
        .into_iter()
        .filter(|s| s.end > by)
        .map(|s| Span {
            start: s.start.saturating_sub(by),
            end: s.end - by,
            mark: s.mark,
        })
        .collect()
}

fn front_matter_of(meta: &Meta) -> Option<String> {
    let mut fm = None;
    let list = |s: &str| {
        Value::List(
            s.split([',', ';'])
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_owned)
                .collect(),
        )
    };
    let date = meta.created.get(..10).unwrap_or(&meta.created);
    let fields = [
        ("title", Value::Text(meta.title.clone())),
        ("author", Value::Text(meta.author.clone())),
        ("subject", Value::Text(meta.subject.clone())),
        ("tags", list(&meta.keywords)),
        ("description", Value::Text(meta.description.clone())),
        ("date", Value::Text(date.to_owned())),
    ];
    for (key, value) in fields {
        let empty = match &value {
            Value::Text(t) => t.trim().is_empty(),
            Value::List(l) => l.is_empty(),
            Value::Complex => true,
        };
        if !empty && let Ok(next) = props::set(fm.as_deref(), key, &value) {
            fm = next;
        }
    }
    fm
}
