//! Block layout: one galley per block, cached by block revision and width, stacked vertically. Only
//! blocks that changed are laid out again, and the whole pass is skipped when nothing changed.

use std::collections::HashMap;
use std::sync::Arc;

use egui::text::{Galley, LayoutJob, TextFormat};
use egui::{Color32, Context, Stroke};
use feuillet_core::{BlockId, BlockKind, Document, Pos, text};

use crate::theme::Tokens;

#[derive(Clone, Debug, PartialEq)]
pub enum Marker {
    None,
    Bullet,
    Number(usize),
    Check(bool),
    QuoteBar,
}

/// A block placed in the document, in document coordinates (origin at the text column's top-left).
#[derive(Clone, Debug)]
pub struct Placed {
    pub id: BlockId,
    pub top: f32,
    pub height: f32,
    /// Left edge of the text, after the indent.
    pub x: f32,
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

/// What a layout was computed from: document revision, width bits, preedit, text colour.
type Inputs = (u64, u32, Option<(Pos, String)>, Color32);

/// Block layout. Galleys are kept per block and reused while the block's revision and width are unchanged.
/// When no block was inserted or removed, the pass updates entries in place; otherwise it rebuilds the
/// list, still reusing the galleys of unchanged blocks.
#[derive(Debug, Default)]
pub struct Layout {
    blocks: Vec<Placed>,
    height: f32,
    words: usize,
    inputs: Option<Inputs>,
}

impl Layout {
    pub fn blocks(&self) -> &[Placed] {
        &self.blocks
    }

    pub fn height(&self) -> f32 {
        self.height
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
            tokens.text,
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
        let mut number = 0;
        let mut prev_kind: Option<&BlockKind> = None;
        for (i, b) in doc.blocks().iter().enumerate() {
            let indent = tokens.indent(&b.kind);
            let text_w = (width - indent).max(40.0);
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
                let format = text_format(&b.kind, tokens);
                let line_h = format.line_height.unwrap_or(tokens.body_size);
                let galley = match pre {
                    Some((p, s)) => {
                        layout_with_preedit(ctx, &b.text, p.offset, s, format, text_w, tokens)
                    }
                    None => {
                        let mut job = LayoutJob::single_section(b.text.clone(), format);
                        job.wrap.max_width = text_w;
                        ctx.fonts_mut(|f| f.layout_job(job))
                    }
                };
                let placed = Placed {
                    id: b.id,
                    top: 0.0,
                    height: galley.size().y.max(line_h),
                    x: indent,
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

            let marker = match &b.kind {
                BlockKind::ListItem {
                    checked: Some(c), ..
                } => Marker::Check(*c),
                BlockKind::ListItem { ordered: true, .. } => {
                    let continues = matches!(
                        prev_kind,
                        Some(BlockKind::ListItem {
                            ordered: true,
                            checked: None
                        })
                    );
                    number = if continues { number + 1 } else { 1 };
                    Marker::Number(number)
                }
                BlockKind::ListItem { .. } => Marker::Bullet,
                BlockKind::Quote => Marker::QuoteBar,
                _ => Marker::None,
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
        laid_out
    }
}

fn text_format(kind: &BlockKind, tokens: &Tokens) -> TextFormat {
    let font_id = tokens.font(kind);
    let color = tokens.text_color(kind);
    let strikethrough = match kind {
        BlockKind::ListItem {
            checked: Some(true),
            ..
        } => Stroke::new(1.0, color),
        _ => Stroke::NONE,
    };
    TextFormat {
        line_height: Some(font_id.size * tokens.line_height),
        font_id,
        color,
        strikethrough,
        ..TextFormat::default()
    }
}

fn layout_with_preedit(
    ctx: &Context,
    s: &str,
    offset: usize,
    preedit: &str,
    format: TextFormat,
    width: f32,
    tokens: &Tokens,
) -> Arc<Galley> {
    let split = text::byte_of(s, offset);
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    job.append(&s[..split], 0.0, format.clone());
    let underlined = TextFormat {
        underline: Stroke::new(1.0, tokens.preedit_underline),
        ..format.clone()
    };
    job.append(preedit, 0.0, underlined);
    job.append(&s[split..], 0.0, format);
    ctx.fonts_mut(|f| f.layout_job(job))
}
