//! `core::Document` ⇄ `craft_flow::Flow`.
//!
//! Out: each block becomes a paragraph of the matching kind; a `Raw` block (table, code, anything the
//! editor keeps as Markdown source) goes through craft-markdown, so a table is a real table in the file;
//! a checklist item starts with ☐ or ☒; title, author, tags, description and date of the front matter
//! become the file's properties. An image becomes the picture itself, at the width its attributes give;
//! a paragraph that is only an image is a centred figure with its alt text as the caption (as in Pandoc).
//! Cross-references, numbered captions, footnotes and callouts are worked out first (see [`crate::refs`]).
//! Citations come out in the document's style, and the bibliography where `::: {#refs}` stands or at the
//! end (see [`crate::cite`]).
//!
//! In: the reverse. Code paragraphs become one fenced code block and footnotes their Markdown (as `Raw`
//! blocks), equations LaTeX, and pictures files that [`Pictures`] keeps. A picture on its own, or a large
//! one anchored in a paragraph, is a block, and the caption under it becomes its caption. What has no place
//! in a Markdown document is counted in [`Losses`].

use std::sync::Arc;

use craft_flow::{FBlock, FTable, Flow, Fmt, Inline, Kind, ListInfo, Meta, Para};
use craft_wordmodel::{Align, Rgb};
use feuillet_core::props::{self, Value};
use feuillet_core::table_edit::table_of;
use feuillet_core::{Area, Attrs, BlockKind, Document, Mark, NewBlock, Span, spans, table};

use crate::cite::{self, Runs};
use crate::math::{self, Formula};
use crate::webpage::{Found, Source};
use crate::{Losses, Pictures, Problem, images, refs};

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
    (math::office(&built.flow, &built.formulas), built.problems)
}

/// A document's flow, what couldn't be done, and where each picture in it came from.
pub(crate) struct Built {
    pub flow: Flow,
    pub problems: Vec<Problem>,
    /// Each embedded picture's bytes (shared with its `Img`) and the path the document gives it.
    pub sources: Vec<(Arc<Vec<u8>>, String)>,
    /// The formulas: an equation in the flow holds the index of its own (see [`crate::math`]).
    pub formulas: Vec<Formula>,
}

pub(crate) fn build(doc: &Document, load: &dyn Fn(&str) -> Option<Vec<u8>>) -> Built {
    // Formulas out of the way of the Markdown readers; then references, captions, footnotes and callouts,
    // resolved on the whole document.
    let (doc, formulas) = math::extract(doc);
    let mut refs = refs::prepare(&doc, load);
    let doc = &refs.doc.clone();
    let mut sources = Vec::new();
    let mut blocks = Vec::new();
    let mut lists = Lists::default();
    let mut problems = Vec::new();
    let mut cited = cite::cite(doc, load, &mut problems);
    let cells = std::mem::take(&mut refs.cells);
    sources.extend(cells.sources());
    let mut missing = cells.missing;
    for (i, b) in doc.blocks().iter().enumerate() {
        let from = blocks.len();
        if cited.refs_at == Some(i) {
            lists.end();
            blocks.extend(cited.bibliography.iter().map(|r| FBlock::Para(para_of(r))));
            continue;
        }
        let list_id = match &b.kind {
            BlockKind::ListItem { ordered, .. } => lists.id(b.indent.min(8), *ordered),
            // A footnote's text doesn't end the list its reference is in.
            _ if refs.in_note(i) => 0,
            _ => {
                lists.end();
                0
            }
        };
        match &b.kind {
            BlockKind::Raw => blocks.extend(craft_markdown::parse(&b.text).blocks),
            BlockKind::Divider => blocks.push(FBlock::Para(Para {
                kind: Kind::Rule,
                ..Para::default()
            })),
            kind => {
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
                let pics = pictures(&b.text, &b.spans, load);
                missing += pics.iter().filter(|p| p.img.is_none()).count();
                let caption = match (&b.kind, pics.as_slice()) {
                    (BlockKind::Paragraph, [pic])
                        if pic.alone && !pic.alt.trim().is_empty() && !refs.is_figure(i) =>
                    {
                        Some(pic.alt.clone())
                    }
                    _ => None,
                };
                sources.extend(pics.iter().filter_map(|pic| {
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
                for c in cited.cites.remove(&i).unwrap_or_default() {
                    // In a footnote, a citation a note style would put in a note is written in place.
                    let (runs, note) = match c.note {
                        Some(note) if refs.in_note(i) => (note, None),
                        note => (c.runs, note),
                    };
                    subs.push(Sub {
                        start: c.start,
                        end: c.end,
                        content: Content::Cite { runs, note },
                    });
                }
                push_inlines(&mut p, &b.text, &b.spans, &subs);
                if let Some(caption) = caption {
                    p.align = Some(Align::Center);
                    p.keep_next = true;
                    blocks.push(FBlock::Para(p));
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
                    blocks.push(FBlock::Para(c));
                } else {
                    blocks.push(FBlock::Para(p));
                }
            }
        }
        refs.place(i, &mut blocks, from);
    }
    refs.finish(&mut blocks, &mut problems);
    if cited.refs_at.is_none() && !cited.bibliography.is_empty() {
        if let Some(title) = &cited.title {
            let mut h = Para {
                kind: Kind::Heading(1),
                ..Para::default()
            };
            h.push_text(title, &Fmt::default());
            blocks.push(FBlock::Para(h));
        }
        blocks.extend(cited.bibliography.iter().map(|r| FBlock::Para(para_of(r))));
    }
    if missing > 0 {
        problems.insert(0, Problem::MissingImages(missing));
    }
    let mut flow = Flow {
        blocks,
        meta: meta_of(doc.front_matter.as_deref()),
    };
    cells.place(&mut flow);
    math::place(&mut flow, &formulas);
    Built {
        flow,
        problems,
        sources,
        formulas,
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
        let mut p = Para::default();
        p.push_text(&format!("{}. ", n + 1), &Fmt::default());
        // The first paragraph goes on after the number; what follows it stays as it is.
        let mut rest = blocks.into_iter().peekable();
        if let Some(FBlock::Para(q)) = rest.next_if(|b| matches!(b, FBlock::Para(_))) {
            p.inlines.extend(q.inlines);
        }
        out.blocks.push(FBlock::Para(p));
        out.blocks.extend(rest);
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
pub(crate) struct Picture {
    pub start: usize,
    pub end: usize,
    pub alt: String,
    /// The path (or URL) the document gives.
    pub dest: String,
    /// The picture, or `None` when it couldn't be loaded.
    pub img: Option<craft_flow::Img>,
    /// The image (with blanks around it) is the whole text.
    alone: bool,
}

/// The images of a block's text: `Raw` spans that are exactly one image, with the attribute block
/// right after them.
pub(crate) fn pictures(
    text: &str,
    marks: &[Span],
    load: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Vec<Picture> {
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

/// Pictures shown larger than this, in points, are not part of a line of text.
const LINE_PICTURE: f32 = 36.0;

pub fn from_flow(flow: &Flow, pictures: &mut dyn Pictures) -> (Document, Losses) {
    read(flow, &Found::default(), pictures)
}

/// A flow, and what was set aside when it was read from a web page.
pub(crate) fn read(flow: &Flow, found: &Found, pictures: &mut dyn Pictures) -> (Document, Losses) {
    let mut r = Reader {
        blocks: Vec::new(),
        code: Vec::new(),
        losses: Losses::default(),
        notes: Vec::new(),
        figure: None,
        found,
        pictures,
    };
    for b in &flow.blocks {
        // A title paragraph that repeats the file's title: the title is in the properties already.
        if let FBlock::Para(p) = b
            && p.kind == Kind::Title
            && !flow.meta.title.trim().is_empty()
            && plain(&p.inlines).trim() == flow.meta.title.trim()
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

/// The text of inlines, without anything else they hold.
fn plain(inlines: &[Inline]) -> String {
    let text = |i: &Inline| match i {
        Inline::Text(t, _) => t.clone(),
        _ => String::new(),
    };
    inlines.iter().map(text).collect()
}

struct Reader<'a> {
    blocks: Vec<NewBlock>,
    /// Lines of the code block being read.
    code: Vec<String>,
    losses: Losses,
    /// Footnotes (and endnotes) read so far: the Markdown of each one's definition, after `[^n]: `.
    notes: Vec<String>,
    /// The block of a picture that the next paragraph may be the caption of.
    figure: Option<usize>,
    found: &'a Found,
    pictures: &'a mut dyn Pictures,
}

impl Reader<'_> {
    fn block(&mut self, b: &FBlock) {
        let figure = self.figure.take();
        match b {
            FBlock::Para(p) if figure.is_some_and(|at| self.caption(at, p)) => {}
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

    /// Reads a paragraph as the caption of the picture above it, if that is what it is: it repeats the
    /// picture's description, or starts like "Figure 2:". The number stays: the text may name it.
    fn caption(&mut self, at: usize, p: &Para) -> bool {
        let said = plain(&p.inlines);
        let said = said.trim();
        let described = self.blocks.get(at).map_or("", |b| b.text.trim());
        if p.kind != Kind::Normal
            || p.list.is_some()
            || !(numbered(said) || !described.is_empty() && said == described)
        {
            return false;
        }
        let (text, mut marks) = self.inlines(&p.inlines);
        let whole = text.trim_end().chars().count();
        // The look of the caption style, not a part of the text that stands out.
        marks.retain(|s| {
            !(matches!(s.mark, Mark::Bold | Mark::Italic) && s.start == 0 && s.end >= whole)
        });
        if let Some(b) = self.blocks.get_mut(at)
            && let BlockKind::Image { attrs, .. } = &mut b.kind
        {
            let alt = std::mem::replace(&mut b.text, text);
            b.spans = marks;
            // As Pandoc writes a description that is not the caption.
            let alt = alt.trim().replace('"', "'");
            if !alt.is_empty() && !b.text.contains(&alt) {
                attrs.set("alt", Some(&alt));
            }
        }
        true
    }

    /// A paragraph; its pictures and equations are blocks where they stand on their own.
    fn para(&mut self, p: &Para) {
        let blank = |i: &Inline| match i {
            Inline::Text(t, _) => t.trim().is_empty(),
            Inline::Anchor(_) | Inline::AnchorEnd(_) => true,
            _ => false,
        };
        let object =
            |i: &Inline| matches!(i, Inline::Image(_) | Inline::Equation { display: true, .. });
        let large = |i: &Inline| matches!(i, Inline::Image(i) if i.w.max(i.h) > LINE_PICTURE);
        if p.list.is_some() {
            return self.text(p, &p.inlines);
        }
        if p.inlines.iter().any(object) && p.inlines.iter().all(|i| object(i) || blank(i)) {
            for i in &p.inlines {
                self.object(i);
            }
            let one = p.inlines.iter().filter(|i| object(i)).count() == 1;
            let last = self.blocks.last().map(|b| &b.kind);
            if one && matches!(last, Some(BlockKind::Image { .. })) {
                self.figure = Some(self.blocks.len() - 1);
            }
            return;
        }
        if !p.inlines.iter().any(large) {
            return self.text(p, &p.inlines);
        }
        // Pictures anchored in the text stand before it or after it.
        let starts = p.inlines.iter().position(|i| !blank(i) && !large(i));
        let starts = starts.unwrap_or(p.inlines.len());
        for i in p.inlines[..starts].iter().filter(|i| large(i)) {
            self.object(i);
        }
        let text: Vec<Inline> = p.inlines.iter().filter(|i| !large(i)).cloned().collect();
        self.text(p, &text);
        for i in p.inlines[starts..].iter().filter(|i| large(i)) {
            self.object(i);
        }
    }

    /// A picture or an equation as a block of its own.
    fn object(&mut self, i: &Inline) {
        let block = match i {
            Inline::Image(img) => match self.picture(img) {
                Some(b) => b,
                None if img.alt.trim().is_empty() => return,
                None => NewBlock::new(BlockKind::Paragraph, one_line(&img.alt)),
            },
            Inline::Equation { linear, .. } => match self.formula(linear) {
                Ok(tex) => NewBlock::new(
                    BlockKind::Math {
                        attrs: Attrs::default(),
                    },
                    tex,
                ),
                Err(text) => NewBlock::new(BlockKind::Paragraph, text),
            },
            _ => return,
        };
        self.blocks.push(block);
    }

    /// An equation as LaTeX, or as the text to show when it has no form that Feuillet reads.
    fn formula(&mut self, linear: &str) -> Result<String, String> {
        let tex = self.found.equations.tex(linear);
        if !tex.is_empty() && feuillet_math::translate(&tex).is_ok() {
            return Ok(tex);
        }
        self.losses.equations += 1;
        Err(tex)
    }

    /// A picture as a block, its file kept; `None` when it can't be, or when there is nothing to see.
    fn picture(&mut self, img: &craft_flow::Img) -> Option<NewBlock> {
        let source = self.found.of(&img.data);
        if source.is_some() && img.w <= 1.5 && img.h <= 1.5 {
            // One dot from a web page only tells its site that the page was opened.
            return None;
        }
        let url = match source {
            Some(Source::Web(url)) => Some(url.clone()),
            Some(Source::File(ext, bytes)) => self.pictures.save(ext, bytes),
            None => self.pictures.save(&img.ext, &img.data),
        };
        let Some(url) = url else {
            self.losses.images += 1;
            return None;
        };
        let mut attrs = Attrs::default();
        if source.is_none()
            && let Some(width) = images::width_of(&img.data, img.w)
        {
            attrs.set("width", Some(&width));
        }
        Some(NewBlock::new(
            BlockKind::Image { url, attrs },
            one_line(&img.alt),
        ))
    }

    /// The text of a paragraph as a block.
    fn text(&mut self, p: &Para, inlines: &[Inline]) {
        let (mut text, mut marks) = self.inlines(inlines);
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
        // Markdown source in the text: notes, formulas and pictures.
        let mut sources = Vec::new();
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
        let mut source = |text: &mut String, s: &str| {
            let start = text.chars().count();
            text.push_str(s);
            let end = text.chars().count();
            let mark = Mark::Raw;
            sources.push(Span { start, end, mark });
        };
        for i in inlines {
            match i {
                Inline::Text(t, fmt) => push(&mut text, t, fmt),
                Inline::Ruby { base, fmt, .. } => push(&mut text, base, fmt),
                Inline::Control { text: t, fmt, .. } => push(&mut text, t, fmt),
                Inline::Field { result, .. } => push(&mut text, result, &Fmt::default()),
                Inline::Equation { linear, .. } => match self.formula(linear) {
                    Ok(tex) => source(&mut text, &format!("${tex}$")),
                    Err(linear) => push(&mut text, &linear, &Fmt::default()),
                },
                Inline::Image(img) => match self.picture(img) {
                    Some(mut b) => {
                        // Attributes are for pictures on their own.
                        if let BlockKind::Image { attrs, .. } = &mut b.kind {
                            *attrs = Attrs::default();
                        }
                        let md = feuillet_md::write_blocks(None, &[b]);
                        source(&mut text, md.trim_end());
                    }
                    None => push(&mut text, &one_line(&img.alt), &Fmt::default()),
                },
                Inline::Note { blocks, .. } => {
                    // A Markdown footnote: `[^n]` here, its definition at the end of the document.
                    self.notes.push(String::new());
                    let n = self.notes.len();
                    let body = self.note(blocks);
                    if let Some(slot) = self.notes.get_mut(n - 1) {
                        *slot = body;
                    }
                    source(&mut text, &format!("[^{n}]"));
                }
                Inline::Anchor(_) | Inline::AnchorEnd(_) => {}
                _ => self.losses.objects += 1,
            }
        }
        marks.extend(sources);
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

    /// A table. A cell of several paragraphs has them on one line.
    fn table(&mut self, t: &FTable) {
        let mut rows: Vec<Vec<(String, Vec<Span>)>> = vec![Vec::new(); t.rows.len()];
        let mut merged: Vec<Area> = Vec::new();
        // How each column is aligned, by the cells in it alone.
        let mut columns: Vec<Vec<Option<Align>>> = Vec::new();
        for (r, row) in t.rows.iter().enumerate() {
            for c in row {
                let col = rows[r].len();
                let cols = c.colspan.clamp(1, 63) as usize;
                if c.covered {
                    // The cell above goes on.
                    let above = merged
                        .iter_mut()
                        .find(|a| a.bottom() == r && (a.col, a.cols) == (col, cols));
                    if let Some(a) = above {
                        a.rows += 1;
                    }
                } else {
                    merged.push(Area {
                        row: r,
                        col,
                        rows: 1,
                        cols,
                    });
                    if cols == 1 {
                        columns.resize(columns.len().max(col + 1), Vec::new());
                        columns[col].push(alignment(c));
                    }
                }
                let cell = if c.covered {
                    Default::default()
                } else {
                    self.cell(&c.blocks)
                };
                rows[r].push(cell);
                rows[r].resize(col + cols, Default::default());
            }
        }
        if rows.iter().all(Vec::is_empty) {
            return;
        }
        // A column is centred or on the right when all its cells are.
        let aligns = columns
            .iter()
            .map(|column| match column.first() {
                Some(first) if !column.iter().all(|a| a == first) => table::Align::None,
                Some(Some(Align::Center)) => table::Align::Center,
                Some(Some(Align::Right)) => table::Align::Right,
                _ => table::Align::None,
            })
            .collect();
        merged.retain(Area::is_merged);
        let t = table::Table {
            aligns,
            merged,
            ..table::Table::default()
        };
        self.blocks.push(table_of(rows, t));
    }

    /// The text of a table cell and its marks.
    fn cell(&mut self, blocks: &[FBlock]) -> (String, Vec<Span>) {
        let (mut text, mut marks) = (String::new(), Vec::new());
        for b in blocks {
            let FBlock::Para(p) = b else {
                self.losses.objects += 1;
                continue;
            };
            let (part, spans) = self.inlines(&p.inlines);
            if part.trim().is_empty() {
                continue;
            }
            if !text.is_empty() {
                text.push(' ');
            }
            let at = text.chars().count();
            // One char for one, so the marks stay in place.
            text.extend(part.chars().map(|c| {
                if table::is_sep(c) || c == '\r' {
                    ' '
                } else {
                    c
                }
            }));
            marks.extend(
                spans
                    .into_iter()
                    .map(|s| Span::new(s.start + at, s.end + at, s.mark)),
            );
        }
        (text, marks)
    }
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether text starts as a numbered caption: "Figure 2: …", "Fig. 2 – …", "Figure 2 Title", and not as a
/// sentence about the figure.
fn numbered(text: &str) -> bool {
    let lower = text.to_lowercase();
    let word = [
        "figure",
        "fig.",
        "fig",
        "abbildung",
        "abb.",
        "figura",
        "image",
        "photo",
    ];
    let Some(rest) = word.iter().find_map(|w| lower.strip_prefix(w)) else {
        return false;
    };
    let rest = rest.trim_start();
    let after = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    if after.len() == rest.len() {
        return false;
    }
    let after = after.trim_start();
    // In its own case: a title starts with a capital, a verb doesn't.
    let title = text.chars().rev().take(after.chars().count()).last();
    after.is_empty()
        || after.starts_with([':', '.', '-', '–', '—', ')', '|'])
        || title.is_some_and(char::is_uppercase)
}

/// How the text of a table cell is aligned.
pub fn alignment(c: &craft_flow::Cell) -> Option<Align> {
    c.blocks.iter().find_map(|b| match b {
        FBlock::Para(p) => p.align,
        FBlock::Table(_) => None,
    })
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
