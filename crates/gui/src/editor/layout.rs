//! Block layout: one galley per block, cached by block revision and width, stacked vertically. Only
//! blocks that changed are laid out again, and the whole pass is skipped when nothing changed.

use std::collections::HashMap;
use std::sync::Arc;

use egui::text::{Galley, LayoutJob};
use egui::{Color32, Context, Stroke};
use feuillet_core::{Block, BlockId, BlockKind, Document, Mark, Pos, spans};

use crate::fonts::Faces;
use crate::theme::Tokens;

#[derive(Clone, Debug, PartialEq)]
pub enum Marker {
    None,
    /// A bullet; the level picks its shape.
    Bullet(u8),
    Number(usize),
    Check(bool),
    QuoteBar,
    Divider,
    /// Raw Markdown source, drawn on a tinted background.
    Raw,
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
    pub galley: Arc<Galley>,
    pub marker: Marker,
    /// The galley shows the input method's preedit text at the caret.
    pub has_preedit: bool,
    /// Block revision and text width the galley was laid out for.
    rev: u64,
    width_bits: u32,
    words: usize,
}

/// What a layout was computed from: document revision, width bits, preedit, and the style (see [`Style`]).
type Inputs = (u64, u32, Option<(Pos, String)>, Style);

/// What every galley depends on: text colour, font faces and pixels per point. Galleys refer to fonts by
/// index, so a galley laid out before the fonts changed draws the wrong glyphs: any change lays out all.
type Style = (Color32, Option<Faces>, u32);

/// Block layout. Galleys are kept per block and reused while the block's revision and width are unchanged.
/// When no block was inserted or removed, the pass updates entries in place; otherwise it rebuilds the
/// list, still reusing the galleys of unchanged blocks.
#[derive(Debug, Default)]
pub struct Layout {
    blocks: Vec<Placed>,
    height: f32,
    words: usize,
    check_side: f32,
    inputs: Option<Inputs>,
}

impl Layout {
    pub fn blocks(&self) -> &[Placed] {
        &self.blocks
    }

    pub fn height(&self) -> f32 {
        self.height
    }

    /// The side of a checklist box, as of the last update.
    pub fn check_side(&self) -> f32 {
        self.check_side
    }

    /// Words in the document (whitespace-separated), as of the last update.
    pub fn words(&self) -> usize {
        self.words
    }

    /// Lays out what changed. Returns how many blocks were laid out (0 when nothing changed).
    pub fn update(
        &mut self,
        ctx: &Context,
        doc: &Document,
        width: f32,
        tokens: &Tokens,
        preedit: Option<(Pos, &str)>,
    ) -> usize {
        let inputs: Inputs = (
            doc.revision(),
            width.to_bits(),
            preedit.map(|(p, s)| (p, s.to_owned())),
            (tokens.text, tokens.faces, ctx.pixels_per_point().to_bits()),
        );
        if self.inputs.as_ref() == Some(&inputs) {
            return 0;
        }
        // A colour change (theme switch) invalidates every galley.
        let restyle = self.inputs.as_ref().is_some_and(|old| old.3 != inputs.3);
        self.inputs = Some(inputs);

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

        let mut laid_out = 0;
        let mut y = 0.0;
        let mut words = 0;
        // Numbering per nesting level: `Some(n)` while an ordered list runs at that level.
        let mut numbers: Vec<Option<usize>> = Vec::new();
        let mut prev_kind: Option<&BlockKind> = None;
        for (i, b) in doc.blocks().iter().enumerate() {
            let x = tokens.indent(&b.kind, b.indent);
            let indent = tokens.indent(&b.kind, 0);
            let text_w = (width - x).max(40.0);
            let pre = preedit.filter(|(p, _)| p.block == b.id);
            let fresh = |p: &Placed| {
                p.rev == b.rev
                    && p.width_bits == text_w.to_bits()
                    && !p.has_preedit
                    && pre.is_none()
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
                let mut job = block_job(b, tokens, pre.map(|(p, s)| (p.offset, s)));
                job.wrap.max_width = text_w;
                let galley = ctx.fonts_mut(|f| f.layout_job(job));
                let placed = Placed {
                    id: b.id,
                    top: 0.0,
                    height: galley.size().y.max(line_h),
                    x,
                    indent,
                    galley,
                    marker: Marker::None,
                    has_preedit: pre.is_some(),
                    rev: b.rev,
                    width_bits: text_w.to_bits(),
                    words: b.text.split_whitespace().count(),
                };
                if same_shape {
                    self.blocks[i] = placed;
                } else {
                    self.blocks.push(placed);
                }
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
                        BlockKind::Raw => Marker::Raw,
                        _ => Marker::None,
                    }
                }
            };
            let gap = match (prev_kind, &b.kind) {
                (None, _) => 0.0,
                (Some(_), BlockKind::Heading(_)) => tokens.heading_gap,
                (Some(BlockKind::ListItem { .. }), BlockKind::ListItem { .. }) => {
                    tokens.block_gap * 0.5
                }
                _ => tokens.block_gap,
            };
            y += gap;
            let p = &mut self.blocks[i];
            p.top = y;
            p.marker = marker;
            y += p.height;
            words += p.words;
            prev_kind = Some(&b.kind);
        }
        self.height = y;
        self.words = words;
        self.check_side = tokens.body_size * 0.85;
        laid_out
    }
}

/// The layout job for a block: its text in sections by marks, with the input method's preedit text (if
/// any) inserted at its offset and underlined.
fn block_job(b: &Block, tokens: &Tokens, preedit: Option<(usize, &str)>) -> LayoutJob {
    let mut job = LayoutJob::default();
    let chars: Vec<char> = b.text.chars().collect();
    let mut cuts: Vec<usize> = vec![0, chars.len()];
    for s in &b.spans {
        cuts.push(s.start.min(chars.len()));
        cuts.push(s.end.min(chars.len()));
    }
    if let Some((at, _)) = preedit {
        cuts.push(at.min(chars.len()));
    }
    cuts.sort_unstable();
    cuts.dedup();
    let pre_at = preedit.map(|(at, s)| (at.min(chars.len()), s));
    let push_preedit = |job: &mut LayoutJob, at: usize, marks: &[Mark]| {
        if let Some((p, s)) = pre_at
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
        if a < z {
            let text: String = chars[a..z].iter().collect();
            job.append(&text, 0.0, tokens.format(&b.kind, &marks));
        }
    }
    let end_marks = spans::marks_for_typing(&b.spans, chars.len());
    push_preedit(&mut job, chars.len(), &end_marks);
    if job.sections.is_empty() {
        // An empty block still needs a row of the right height.
        job.append("", 0.0, tokens.format(&b.kind, &[]));
    }
    job
}
