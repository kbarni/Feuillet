//! Pictures in table cells: placed in the line of text, as formulas are, and never wider than an even share
//! of the page for their column. One that can't be shown, or whose source has the caret, is text.

use std::collections::HashSet;

use egui::text::{LayoutJob, TextFormat};
use egui::{Id, Painter, Pos2, Rect, Role, Sense, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2};
use feuillet_core::inline::{self, Token};
use feuillet_core::{Block, BlockKind, NewBlock, Pos};
use feuillet_store::attachments;

use super::EditorView;
use super::image::{alias_attrs, shown_size};
use super::layout::{BlockText, Placed};
use super::math::{Inline, PLACEHOLDER};
use super::parts::{self, Part};
use super::pictures::{Pictures, Source, Status};
use crate::i18n::tr;
use crate::theme::Tokens;

/// The room for a cell's pictures.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    /// The width of the page's text, which percentages are of.
    pub text: f32,
    /// The most a picture takes.
    pub cell: f32,
}

/// A picture placed in a part.
#[derive(Clone, Debug)]
pub struct Shown {
    /// Relative to the galley's corner.
    pub rect: Rect,
    pub source: Source,
    pub alt: String,
}

/// The pictures of a part, and what it was laid out with.
#[derive(Clone, Debug, Default)]
pub struct CellPictures {
    pub shown: Vec<Shown>,
    uses: Vec<(Source, Option<Vec2>)>,
}

impl CellPictures {
    pub fn new(uses: Vec<(Source, Option<Vec2>)>) -> Self {
        Self {
            shown: Vec::new(),
            uses,
        }
    }

    /// Whether the pictures have the sizes they had when it was laid out.
    pub fn is_current(&self, pictures: &Pictures) -> bool {
        self.uses
            .iter()
            .all(|(s, size)| natural(pictures, s) == *size)
    }
}

fn natural(pictures: &Pictures, source: &Source) -> Option<Vec2> {
    match pictures.status(source) {
        Status::Ready(size, _) => Some(size),
        _ => None,
    }
}

/// The picture an inline element shows.
fn source_of(token: &Token) -> Option<Source> {
    match token {
        Token::Image { url, .. } => Some(Source {
            url: url.clone(),
            embed: false,
        }),
        Token::Wiki(w) if w.embed && attachments::is_picture(w.target.as_ref()) => Some(Source {
            url: w.target.clone(),
            embed: true,
        }),
        _ => None,
    }
}

/// The pictures in the cells of a table; none for the other blocks.
pub fn sources(b: &Block) -> Vec<Source> {
    if !matches!(b.kind, BlockKind::Table(_)) {
        return Vec::new();
    }
    let found = inline::tokens(b);
    found.iter().filter_map(|f| source_of(&f.token)).collect()
}

impl BlockText<'_> {
    /// Adds the room of a picture to the job, when the text is a cell's and the picture can be shown.
    /// Returns how many chars it takes.
    pub fn push_picture(
        &self,
        job: &mut LayoutJob,
        at: usize,
        token: &Token,
        format: &TextFormat,
        width: f32,
        inline: &mut Inline,
    ) -> Option<usize> {
        let room = self.picture_room?;
        let source = source_of(token)?;
        let size = natural(self.pictures, &source);
        inline.picture_uses.push((source.clone(), size));
        let (attrs, alt) = match token {
            Token::Image { attrs, alt, .. } => (attrs.clone(), alt.clone()),
            Token::Wiki(w) => (alias_attrs(w.alias.as_deref()), w.shown()),
            _ => return None,
        };
        let size = shown_size(&attrs, None, size?, room.text, self.tokens.zoom);
        let most = room.cell.min(width - 1.0).max(8.0);
        let size = size * (most / size.x).min(1.0);
        let blank = self
            .ctx
            .fonts_mut(|f| f.glyph_width(&format.font_id, '\u{a0}'));
        let format = TextFormat {
            underline: Stroke::NONE,
            strikethrough: Stroke::NONE,
            ..format.clone()
        };
        let spread = TextFormat {
            extra_letter_spacing: size.x - 2.0 * blank,
            ..format.clone()
        };
        job.append("\u{a0}", 0.0, format);
        job.append("\u{a0}", 0.0, spread);
        let rect = Rect::from_min_size(Pos2::ZERO, size);
        inline.pictures.push((at, Shown { rect, source, alt }));
        Some(PLACEHOLDER.chars().count())
    }
}

impl EditorView {
    /// Puts pictures at the caret in a cell, in place of the selection: their Markdown, kept as it is.
    pub(super) fn insert_in_cell(&mut self, blocks: &[NewBlock], now: f64) {
        for (i, b) in blocks.iter().enumerate() {
            if i > 0 {
                self.editor.insert_text(" ", now);
            }
            let sel = self.editor.selection();
            let cell = |p| self.editor.cell_bounds(p);
            if sel.anchor.block != sel.head.block || cell(sel.anchor) != cell(sel.head) {
                // The cells stay, without their text.
                self.editor.delete_selection(now);
            }
            let sel = self.editor.selection();
            let from = sel.anchor.offset.min(sel.head.offset);
            let to = sel.anchor.offset.max(sel.head.offset);
            let at = |offset| Pos::new(sel.head.block, offset);
            let source = feuillet_md::write_blocks(None, std::slice::from_ref(b));
            self.editor
                .complete_typed(at(from), at(to), source.trim(), true, now);
            self.after_edit();
        }
    }

    /// The pictures near the visible part of the page: only these are decoded.
    pub(super) fn sources_in_view(&self, viewport: Rect) -> HashSet<Source> {
        let margin = viewport.height();
        let (top, bottom) = (viewport.top() - margin, viewport.bottom() + margin);
        let blocks = self.layout.blocks();
        let first = blocks.partition_point(|b| b.top + b.height < top);
        let mut out: HashSet<Source> = self
            .pictures_in_view(viewport)
            .into_iter()
            .filter_map(|id| Source::of(self.editor.doc().get(id)?))
            .collect();
        for b in blocks[first..].iter().take_while(|b| b.top < bottom) {
            if b.hidden || b.table.is_none() {
                continue;
            }
            let near = |p: &&Part| b.top + p.area.bottom() > top && b.top + p.area.top() < bottom;
            // Those not shown too: their file may arrive.
            let used = b.parts.iter().filter(near).flat_map(|p| &p.pictures.uses);
            out.extend(used.map(|(s, _)| s.clone()));
        }
        out
    }

    /// Draws the pictures of a part, whose block's corner is at `at`; those in `selected` are tinted.
    pub(super) fn paint_cell_pictures(
        &self,
        painter: &Painter,
        part: &Part,
        at: Pos2,
        selected: Option<(usize, usize)>,
        tokens: &Tokens,
    ) {
        if part.pictures.shown.is_empty() {
            return;
        }
        let tint = selected.map(|(a, z)| parts::selection_rects(part, a, z, None));
        for s in &part.pictures.shown {
            let place = s.rect.translate(part.at);
            let rect = place.translate(at.to_vec2());
            match self.pictures.status(&s.source) {
                Status::Ready(_, Some(texture)) => {
                    let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                    painter.image(texture.0.id(), rect, uv, tokens.picture_tint);
                }
                _ => {
                    painter.rect_filled(rect, 4.0, tokens.raw_bg);
                }
            }
            // It stands on the line whose selection covers it.
            let foot = place.center_bottom() - vec2(0.0, 1.0);
            if tint.iter().flatten().any(|r| r.contains(foot)) {
                painter.rect_filled(rect, 0.0, tokens.selection);
            }
        }
    }

    /// The pictures of a table's cells, for assistive technology.
    pub(super) fn expose_cell_pictures(&self, ui: &mut Ui, node: Id, b: &Placed, at: Pos2) {
        for (k, part) in b.parts.iter().enumerate() {
            for (i, s) in part.pictures.shown.iter().enumerate() {
                let child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(ui.max_rect())
                        .accessibility_parent(node),
                );
                let rect = s.rect.translate(at.to_vec2() + part.at);
                let r = child.interact(rect, node.with(("picture", k, i)), Sense::hover());
                let name = match s.alt.trim() {
                    "" => tr("Image"),
                    alt => alt,
                };
                r.widget_info(|| WidgetInfo::labeled(Role::Image, true, name));
            }
        }
    }
}
