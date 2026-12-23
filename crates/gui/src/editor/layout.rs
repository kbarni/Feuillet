//! Block layout: one galley per block, cached by block revision and width, stacked vertically. Only
//! blocks that changed are laid out again, and the whole pass is skipped when nothing changed.

use std::cell::RefCell;
use std::collections::HashMap;

use egui::text::LayoutJob;
use egui::{Context, Stroke, Vec2};
use feuillet_core::inline::{self, Token};
use feuillet_core::numbering::{Numbers, label_of};
use feuillet_core::{Block, BlockId, BlockKind, Document, Mark, Pos, containers, spans, table};

use super::callout::{Boxes, CalloutBox};
use super::code::code_parts;
use super::footnote::notes_gap;
use super::highlight;
use super::image::{self, Picture};
use super::links::{Links, Targets};
use super::math::{self, Formulas};
use super::parts::{Atom, Map, Part};
use super::pictures::Pictures;
use super::table::{TableLayout, table_parts};
use crate::fonts::Faces;
use crate::theme::{Colours, Tokens};

#[derive(Clone, Debug, PartialEq)]
pub enum Marker {
    None,
    /// A bullet; the level picks its shape.
    Bullet(u8),
    Number(usize),
    Check(bool),
    QuoteBar,
    Divider,
    /// Source (code, a formula, raw Markdown), drawn on a tinted background.
    Raw,
}

/// Which callouts are folded: what the reader folded or opened since the file was read, over the state
/// written in the file. UI state, never saved in the document.
#[derive(Clone, Debug, Default)]
pub struct Folds {
    changed: HashMap<BlockId, bool>,
    /// Counts changes, so the layout knows when to run again.
    rev: u64,
}

impl Folds {
    /// Whether the block is a folded callout.
    pub fn is_folded(&self, b: &Block) -> bool {
        match b.kind {
            BlockKind::Callout { folded: file, .. } => self
                .changed
                .get(&b.id)
                .copied()
                .unwrap_or(file == Some(true)),
            _ => false,
        }
    }

    pub fn set(&mut self, id: BlockId, folded: bool) {
        self.changed.insert(id, folded);
        self.rev += 1;
    }
}

/// What a layout pass reads besides the document.
#[derive(Debug)]
pub struct Env<'a> {
    pub tokens: &'a Tokens,
    pub folds: &'a Folds,
    pub pictures: &'a Pictures,
    /// Text being composed, and where.
    pub preedit: Option<(Pos, &'a str)>,
    /// The inline element the caret is on, by its start: it shows its source.
    pub active: Option<Pos>,
    /// Which links lead somewhere.
    pub links: &'a Links,
    pub formulas: &'a Formulas,
    /// The formula being edited isn't finished: its error isn't shown.
    pub quiet: bool,
}

/// A block placed in the document, in document coordinates (origin at the text column's top-left).
#[derive(Clone, Debug)]
pub struct Placed {
    pub id: BlockId,
    pub top: f32,
    pub height: f32,
    /// Left edge of the text, after nesting and the room for a marker.
    pub x: f32,
    /// The room for the marker (bullet, quote bar) left of the text.
    pub indent: f32,
    /// The text; never empty.
    pub parts: Vec<Part>,
    /// A table's grid and caption.
    pub table: Option<TableLayout>,
    pub marker: Marker,
    /// The picture above the text.
    pub picture: Option<Picture>,
    /// Inside a folded callout: takes no room and is not drawn.
    pub hidden: bool,
    /// The galley shows the input method's preedit text at the caret.
    pub has_preedit: bool,
    /// Block revision and text width the galley was laid out for.
    rev: u64,
    width_bits: u32,
    /// The inline element shown as source.
    active: Option<usize>,
    quiet: bool,
    /// What the references in the text were laid out with, to lay them out again when a number changes.
    refs: Vec<(Token, String)>,
    count: Count,
}

/// Words (separated by white space) and characters (spaces included, line ends not) of a text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub words: usize,
    pub chars: usize,
}

impl Count {
    fn of(text: &str) -> Self {
        Self {
            words: text.split_whitespace().count(),
            // A table's cells and rows, and the lines of a block, are separated by control characters.
            chars: text.chars().filter(|c| !c.is_control()).count(),
        }
    }
}

/// The count of chars `from..to` of a block as a reader sees them: a link counts as its text, the marks of
/// footnotes and the attributes of a block as nothing.
pub fn count_in(b: &Block, from: usize, to: usize) -> Count {
    let chars: Vec<char> = b.text.chars().collect();
    let to = to.min(chars.len());
    let mut seen = String::new();
    let mut at = from.min(to);
    for f in inline::tokens(b) {
        if f.start < at || f.end > to {
            continue;
        }
        let shown = match &f.token {
            Token::Wiki(w) if !w.embed => w.shown(),
            Token::Footnote { .. } | Token::Attrs(_) | Token::BlockId(_) => String::new(),
            _ => continue,
        };
        seen.extend(&chars[at..f.start]);
        seen.push_str(&shown);
        at = f.end;
    }
    seen.extend(&chars[at..to]);
    Count::of(&seen)
}

impl std::ops::Add for Count {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self {
            words: self.words + other.words,
            chars: self.chars + other.chars,
        }
    }
}

impl Placed {
    /// The height of the first row of text.
    pub fn first_row_height(&self, fallback: f32) -> f32 {
        self.parts
            .first()
            .and_then(|p| p.galley.rows.first())
            .map_or(fallback, |r| r.max_y() - r.min_y())
    }

    /// Whether the formulas in it are drawn as they were when it was laid out.
    fn formulas_current(&self, formulas: &Formulas) -> bool {
        let caption = self.table.iter().flat_map(TableLayout::caption);
        let mut parts = self.parts.iter().chain(caption);
        parts.all(|p| p.math.is_current(formulas))
    }

    /// The width the text was laid out for.
    pub fn width(&self) -> f32 {
        f32::from_bits(self.width_bits)
    }
}

/// What a layout was computed from: document revision, width bits, preedit, the style (see [`Style`]),
/// the element shown as source, the folds, the pictures, the library, and the formulas.
type Inputs = (
    u64,
    u32,
    Option<(Pos, String)>,
    Style,
    Option<Pos>,
    (u64, u64),
    u64,
    (u64, bool),
);

/// What every galley depends on: the theme's colours, font faces and pixels per point. Galleys refer to fonts by
/// index, so a galley laid out before the fonts changed draws the wrong glyphs: any change lays out all.
type Style = (Colours, Option<Faces>, u32);

/// Block layout. Galleys are kept per block and reused while the block's revision and width are unchanged.
/// When no block was inserted or removed, the pass updates entries in place; otherwise it rebuilds the
/// list, still reusing the galleys of unchanged blocks.
#[derive(Debug, Default)]
pub struct Layout {
    blocks: Vec<Placed>,
    height: f32,
    count: Count,
    check_side: f32,
    inputs: Option<Inputs>,
    numbers: Numbers,
    numbers_rev: Option<u64>,
    width: f32,
    callouts: Boxes,
    highlight: RefCell<highlight::Cache>,
}

impl Layout {
    pub fn blocks(&self) -> &[Placed] {
        &self.blocks
    }

    pub fn height(&self) -> f32 {
        self.height
    }

    /// The numbers of figures, tables, equations and footnotes, as of the last update.
    pub fn numbers(&self) -> &Numbers {
        &self.numbers
    }

    /// The width of the text column, as of the last update.
    pub fn width(&self) -> f32 {
        self.width
    }

    /// The boxes of the callouts, outer ones first.
    pub fn callouts(&self) -> &[CalloutBox] {
        self.callouts.all()
    }

    /// The side of a checklist box, as of the last update.
    pub fn check_side(&self) -> f32 {
        self.check_side
    }

    /// Words and characters in the document, as of the last update.
    pub fn count(&self) -> Count {
        self.count
    }

    /// Lays out what changed. Returns how many blocks were laid out (0 when nothing changed).
    pub fn update(&mut self, ctx: &Context, doc: &Document, width: f32, env: &Env<'_>) -> usize {
        let (tokens, preedit) = (env.tokens, env.preedit);
        let inputs: Inputs = (
            doc.revision(),
            width.to_bits(),
            preedit.map(|(p, s)| (p, s.to_owned())),
            (
                tokens.colours,
                tokens.faces,
                ctx.pixels_per_point().to_bits(),
            ),
            env.active,
            (env.folds.rev, env.pictures.rev()),
            env.links.rev(),
            (env.formulas.rev(), env.quiet),
        );
        let targets = Targets::new(env.links, doc);
        if self.inputs.as_ref() == Some(&inputs) {
            return 0;
        }
        // A colour change (theme switch) invalidates every galley.
        let restyle = self.inputs.as_ref().is_some_and(|old| old.3 != inputs.3);
        self.inputs = Some(inputs);
        if self.numbers_rev != Some(doc.revision()) {
            self.numbers = Numbers::of(doc);
            self.numbers_rev = Some(doc.revision());
        }

        let same_shape = !restyle
            && self.blocks.len() == doc.len()
            && self
                .blocks
                .iter()
                .zip(doc.blocks())
                .all(|(p, b)| p.id == b.id);
        let mut old: HashMap<BlockId, Placed> = if same_shape || restyle {
            HashMap::new()
        } else {
            self.blocks.drain(..).map(|p| (p.id, p)).collect()
        };
        if restyle {
            self.blocks.clear();
        }
        if !same_shape {
            let mut cache = self.highlight.borrow_mut();
            cache.retain(|id| doc.index_of(id).is_some());
        }
        self.width = width;
        self.callouts.clear();
        // Text in a footnote is smaller.
        let small = tokens.for_notes();
        let mut note: Option<u8> = None;
        let notes = containers::notes_start(doc);

        let mut laid_out = 0;
        let mut y = 0.0;
        let mut count = Count::default();
        // Numbering per nesting level: `Some(n)` while an ordered list runs at that level.
        let mut numbers: Vec<Option<usize>> = Vec::new();
        let mut prev_kind: Option<&BlockKind> = None;
        let mut prev_depth = 0;
        // Blocks deeper than this are inside a folded callout.
        let mut fold: Option<u8> = None;
        for (i, b) in doc.blocks().iter().enumerate() {
            if fold.is_some_and(|d| b.depth <= d) {
                fold = None;
            }
            let hidden = fold.is_some();
            if !hidden && env.folds.is_folded(b) {
                fold = Some(b.depth);
            }
            if note.is_some_and(|d| b.depth <= d) {
                note = None;
            }
            if note.is_none() && matches!(b.kind, BlockKind::FootnoteDef { .. }) {
                note = Some(b.depth);
            }
            let active = env.active.filter(|p| p.block == b.id).map(|p| p.offset);
            let quiet = active.is_some() && env.quiet;
            let x = tokens.indent(&b.kind, b.indent) + tokens.container_indent * f32::from(b.depth);
            let indent = tokens.indent(&b.kind, 0);
            let text_w = (width - x - tokens.right_inset(&b.kind, b.depth)).max(40.0);
            let pre = preedit.filter(|(p, _)| p.block == b.id);
            let picture = image::picture(b, text_w, env.pictures, &self.numbers);
            let fresh = |p: &Placed| {
                p.rev == b.rev
                    && p.width_bits == text_w.to_bits()
                    && !p.has_preedit
                    && pre.is_none()
                    && p.active == active
                    && p.quiet == quiet
                    && p.formulas_current(env.formulas)
                    && p.picture == picture
                    && p.refs
                        .iter()
                        .all(|(t, s)| *s == look(t, &self.numbers, &targets))
            };
            let reused = if same_shape {
                self.blocks.get(i).filter(|p| fresh(p)).is_some()
            } else {
                match old.remove(&b.id) {
                    Some(p) if fresh(&p) => {
                        self.blocks.push(p);
                        true
                    }
                    _ => false,
                }
            };
            if !reused {
                laid_out += 1;
                let line_h = tokens.body_size * tokens.line_height;
                let old_table = if same_shape {
                    self.blocks.get_mut(i).and_then(|p| p.table.take())
                } else {
                    None
                };
                let text = BlockText {
                    ctx,
                    block: b,
                    tokens: if note.is_some() { &small } else { tokens },
                    numbers: &self.numbers,
                    targets: &targets,
                    preedit: pre.map(|(p, s)| (p.offset, s)),
                    active,
                    highlight: &self.highlight,
                    formulas: env.formulas,
                    quiet,
                };
                let (parts, height, table) = match &picture {
                    Some(p) => {
                        let (parts, height) = image::parts(&text, text_w, p);
                        (parts, height, None)
                    }
                    None => block_parts(&text, text_w, old_table),
                };
                let mut refs: Vec<(Token, String)> = parts
                    .iter()
                    .flat_map(|p| p.map.atoms())
                    .filter(|a| {
                        use Token::{Footnote, Ref, Wiki};
                        matches!(a.token, Ref { .. } | Footnote { .. } | Wiki(_))
                    })
                    .map(|a| (a.token.clone(), look(&a.token, &self.numbers, &targets)))
                    .chain(table.iter().flat_map(|t| t.refs.iter().cloned()))
                    .collect();
                if let BlockKind::Math { .. } = b.kind
                    && let Some(label) = label_of(b)
                {
                    let number = Token::Ref { label };
                    let now = look(&number, &self.numbers, &targets);
                    refs.push((number, now));
                }
                let placed = Placed {
                    id: b.id,
                    top: 0.0,
                    height: height.max(line_h),
                    x,
                    indent,
                    parts,
                    table,
                    marker: Marker::None,
                    picture,
                    hidden: false,
                    has_preedit: pre.is_some(),
                    rev: b.rev,
                    width_bits: text_w.to_bits(),
                    active,
                    quiet,
                    refs,
                    count: count_in(b, 0, usize::MAX),
                };
                if same_shape {
                    self.blocks[i] = placed;
                } else {
                    self.blocks.push(placed);
                }
            }

            // A list doesn't go on across the edge of a callout.
            if std::mem::replace(&mut prev_depth, b.depth) != b.depth {
                numbers.clear();
            }
            let level = usize::from(b.indent);
            let marker = match &b.kind {
                BlockKind::ListItem { ordered, checked } => {
                    numbers.truncate(level + 1);
                    numbers.resize(level + 1, None);
                    let n = if *ordered && checked.is_none() {
                        Some(numbers[level].map_or(1, |n| n + 1))
                    } else {
                        None
                    };
                    numbers[level] = n;
                    match (checked, n) {
                        (Some(c), _) => Marker::Check(*c),
                        (None, Some(n)) => Marker::Number(n),
                        (None, None) => Marker::Bullet(b.indent),
                    }
                }
                other => {
                    numbers.clear();
                    match other {
                        BlockKind::Quote => Marker::QuoteBar,
                        BlockKind::Divider => Marker::Divider,
                        k if k.is_source() => Marker::Raw,
                        _ => Marker::None,
                    }
                }
            };
            let gap = match (prev_kind, &b.kind) {
                (None, _) => 0.0,
                (Some(_), BlockKind::Heading(level)) => tokens.heading_gap(*level),
                (Some(BlockKind::ListItem { .. }), BlockKind::ListItem { .. }) => {
                    tokens.block_gap * 0.5
                }
                _ => tokens.block_gap,
            };
            let p = &mut self.blocks[i];
            count = count + p.count;
            p.marker = if p.parts.iter().any(|p| p.math.drawn) {
                Marker::None
            } else {
                marker
            };
            p.hidden = hidden;
            if hidden {
                p.top = y;
                continue;
            }
            y = self.callouts.close(b.depth, y, tokens);
            y += gap + notes_gap(doc, notes, i, tokens);
            y = self.callouts.open(b, y, tokens);
            p.top = y;
            y += p.height;
            prev_kind = Some(&b.kind);
        }
        self.height = self.callouts.close(0, y, tokens);
        self.count = count;
        self.check_side = tokens.body_size * 0.85;
        laid_out
    }
}

/// A block to lay out, with what its text depends on.
#[derive(Debug)]
pub struct BlockText<'a> {
    pub ctx: &'a Context,
    pub block: &'a Block,
    pub tokens: &'a Tokens,
    pub numbers: &'a Numbers,
    pub targets: &'a Targets<'a>,
    /// Text being composed in this block, and at which offset.
    pub preedit: Option<(usize, &'a str)>,
    /// The start of the inline element shown as source.
    pub active: Option<usize>,
    /// Highlighted code, kept from one pass to the next.
    pub highlight: &'a RefCell<highlight::Cache>,
    pub formulas: &'a Formulas,
    /// The formula being edited isn't finished: its error isn't shown.
    pub quiet: bool,
}

/// Lays out a block's text in `width`: its parts, the height they take, and a table's grid. `old` is the
/// table's last layout.
fn block_parts(
    text: &BlockText<'_>,
    width: f32,
    old: Option<TableLayout>,
) -> (Vec<Part>, f32, Option<TableLayout>) {
    let len = text.block.char_len();
    match &text.block.kind {
        BlockKind::Table(t) => {
            let (parts, height, table) = table_parts(text, t, width, old);
            (parts, height, Some(table))
        }
        BlockKind::Code { .. } => {
            let (parts, height) = code_parts(text, width);
            (parts, height, None)
        }
        BlockKind::Math { .. } => {
            let (parts, height) = text.display_formula(width);
            (parts, height, None)
        }
        _ => {
            let part = text.part(0, len, width, Vec2::ZERO);
            let height = part.galley.size().y;
            (vec![part], height, None)
        }
    }
}

impl BlockText<'_> {
    /// Lays out chars `start..end` of the text in `width`, at `at` in the block.
    pub fn part(&self, start: usize, end: usize, width: f32, at: Vec2) -> Part {
        self.part_aligned(start, end, width, at, egui::Align::LEFT)
    }

    /// [`BlockText::part`] with its lines aligned on `at`: their left edge, their middle or their right edge.
    pub fn part_aligned(
        &self,
        start: usize,
        end: usize,
        width: f32,
        at: Vec2,
        align: egui::Align,
    ) -> Part {
        let (mut job, map, formulas) = self.job(start, end, width);
        job.wrap.max_width = width.max(20.0);
        job.halign = align;
        // So the caret moves when a space is typed at the end of a line that isn't left-aligned.
        job.keep_trailing_whitespace = align != egui::Align::LEFT;
        let galley = self.ctx.fonts_mut(|f| f.layout_job(job));
        let mut part = Part::new(start, end, at, galley, map);
        math::place(&mut part, formulas);
        part
    }

    /// The layout job for chars `start..end`: the text in sections by marks, inline elements in their
    /// final form (except the active one), and the input method's preedit text, underlined.
    /// Formulas take at most `width`.
    pub(super) fn job(
        &self,
        start: usize,
        end: usize,
        width: f32,
    ) -> (LayoutJob, Map, math::Inline) {
        let (b, tokens) = (self.block, self.tokens);
        let chars: Vec<char> = b.text.chars().collect();
        let end = end.min(chars.len());
        let found: Vec<inline::Found> = inline::tokens(b)
            .into_iter()
            .filter(|f| f.start >= start && f.end <= end && self.active != Some(f.start))
            .collect();
        let preedit = self.preedit.filter(|(p, _)| (start..=end).contains(p));
        let mut cuts: Vec<usize> = vec![start, end];
        for s in &b.spans {
            cuts.extend([s.start, s.end]);
        }
        for f in &found {
            cuts.extend([f.start, f.end]);
        }
        cuts.extend(preedit.map(|(p, _)| p));
        let fault = self.fault().filter(|_| preedit.is_none());
        cuts.extend(fault.iter().flat_map(|f| [f.start, f.end]));
        cuts.retain(|c| (start..=end).contains(c));
        cuts.sort_unstable();
        cuts.dedup();

        let mut job = LayoutJob::default();
        let mut atoms: Vec<Atom> = Vec::new();
        let mut formulas = math::Inline::default();
        // Chars in the job so far, without the preedit text.
        let mut n = 0;
        let push_preedit = |job: &mut LayoutJob, at: usize, marks: &[Mark]| {
            if let Some((p, s)) = preedit
                && p == at
            {
                let mut f = tokens.format(&b.kind, marks);
                f.underline = Stroke::new(1.0, tokens.preedit_underline);
                job.append(s, 0.0, f);
            }
        };
        for w in cuts.windows(2) {
            let (a, z) = (w[0], w[1]);
            let marks = spans::marks_at(&b.spans, a);
            push_preedit(&mut job, a, &marks);
            if let Some(f) = found.iter().find(|f| f.start <= a && z <= f.end) {
                if a == f.start {
                    let mut format = tokens.atom_format(&b.kind, &marks, &f.token);
                    if matches!(&f.token, Token::Wiki(w) if self.targets.missing(w)) {
                        tokens.missing_link(&mut format);
                    }
                    let count = if let Token::Math { tex, display } = &f.token {
                        let tex = (tex.as_str(), *display);
                        self.push_formula(&mut job, n, tex, format, width, &mut formulas)
                    } else {
                        let text = shown(&f.token, self.numbers);
                        job.append(&text, 0.0, format);
                        text.chars().count()
                    };
                    atoms.push(Atom {
                        start: f.start,
                        end: f.end,
                        at: n,
                        shown: count,
                        token: f.token.clone(),
                    });
                    n += count;
                }
                continue;
            }
            // A line break in a table cell is kept as a char of its own.
            let text: String = chars[a..z]
                .iter()
                .map(|c| if *c == table::CELL_BREAK { '\n' } else { *c })
                .collect();
            let mut format = tokens.format(&b.kind, &marks);
            if fault.as_ref().is_some_and(|f| f.start <= a && z <= f.end) {
                format.underline = Stroke::new(1.5, tokens.error);
            }
            job.append(&text, 0.0, format);
            n += z - a;
        }
        let end_marks = spans::marks_for_typing(&b.spans, end);
        push_preedit(&mut job, end, &end_marks);
        if job.sections.is_empty() {
            // An empty block still needs a row of the right height.
            job.append("", 0.0, tokens.format(&b.kind, &[]));
        }
        (job, Map::new(start, atoms), formulas)
    }
}

/// What an inline element's look depends on besides its source.
fn look(token: &Token, numbers: &Numbers, targets: &Targets<'_>) -> String {
    match token {
        Token::Wiki(w) => targets.missing(w).to_string(),
        _ => shown(token, numbers),
    }
}

/// The text an inline element is drawn as.
pub fn shown(token: &Token, numbers: &Numbers) -> String {
    match token {
        Token::Math { tex, .. } => tex.clone(),
        Token::Footnote { label } => numbers
            .footnote(label)
            .map_or_else(|| label.clone(), |n| n.to_string()),
        Token::Wiki(w) => w.shown(),
        Token::Image { alt, url, .. } => format!("[{}]", if alt.is_empty() { url } else { alt }),
        Token::Ref { label } => numbers.shown(label).unwrap_or_else(|| format!("@{label}")),
        Token::Attrs(_) | Token::BlockId(_) => String::new(),
    }
}
