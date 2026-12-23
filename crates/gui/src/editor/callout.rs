//! Callouts and toggles: one tinted box around the title and everything in it, an icon and an accent colour
//! per family, folding, and the list to change the kind.

use egui::{
    Context, CursorIcon, Id, Painter, Pos2, Rect, Role, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo,
    pos2, vec2,
};
use feuillet_core::{Block, BlockId, BlockKind, Family, Pos, Selection, model};

use super::EditorView;
use super::picker::{Entry, Picked, Picker};
use super::widgets::{Choice, is_toggle};
use crate::commands::{Command, EguiCommand as _};
use crate::i18n::tr;
use crate::theme::Tokens;

/// The box of a callout, in document coordinates.
#[derive(Clone, Debug)]
pub struct CalloutBox {
    pub depth: u8,
    pub family: Family,
    pub top: f32,
    pub bottom: f32,
}

/// The boxes of a document's callouts, made while its blocks are stacked. A box encloses its callout's
/// title and content, with room above and below.
#[derive(Debug, Default)]
pub struct Boxes {
    all: Vec<CalloutBox>,
    /// The callouts the current block is in.
    open: Vec<usize>,
}

impl Boxes {
    pub fn clear(&mut self) {
        self.all.clear();
        self.open.clear();
    }

    pub fn all(&self) -> &[CalloutBox] {
        &self.all
    }

    /// Ends the boxes a block at `depth` is not in. Returns the y after them.
    pub fn close(&mut self, depth: u8, mut y: f32, tokens: &Tokens) -> f32 {
        while let Some(&i) = self.open.last()
            && self.all[i].depth >= depth
        {
            self.open.pop();
            y += tokens.callout_pad;
            self.all[i].bottom = y;
            y += tokens.callout_margin;
        }
        y
    }

    /// Starts the box of a callout whose title is `b`, at `y`. Returns the y of the title.
    pub fn open(&mut self, b: &Block, y: f32, tokens: &Tokens) -> f32 {
        let BlockKind::Callout { kind, .. } = &b.kind else {
            return y;
        };
        let y = if y > 0.0 {
            y + tokens.callout_margin
        } else {
            y
        };
        self.open.push(self.all.len());
        self.all.push(CalloutBox {
            depth: b.depth,
            family: Family::of(kind),
            top: y,
            bottom: y,
        });
        y + tokens.callout_pad
    }
}

/// The name of a family.
pub fn family_name(f: Family) -> &'static str {
    match f {
        Family::Note => tr("Note"),
        Family::Info => tr("Info"),
        Family::Tip => tr("Tip"),
        Family::Warning => tr("Warning"),
        Family::Danger => tr("Danger"),
        Family::Success => tr("Success"),
        Family::Question => tr("Question"),
        Family::Quote => tr("Quote"),
        Family::Example => tr("Example"),
        Family::Abstract => tr("Abstract"),
    }
}

/// The name of a kind as written in the file: its family's, or its own when it is another word.
pub fn kind_name(kind: &str) -> String {
    let family = Family::of(kind);
    if kind.eq_ignore_ascii_case(family.key()) {
        return family_name(family).to_owned();
    }
    let mut chars = kind.chars();
    let first = chars.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(chars).collect()
}

/// The accessible name of a callout: what the colour and icon say.
pub fn label(b: &Block) -> String {
    match &b.kind {
        BlockKind::Callout { kind, .. } if is_toggle(&b.kind) => {
            format!("{}: {}", tr("Toggle"), kind_name(kind))
        }
        BlockKind::Callout { kind, .. } => format!("{}: {}", tr("Callout"), kind_name(kind)),
        _ => String::new(),
    }
}

impl EditorView {
    /// The box in screen coordinates.
    fn box_rect(&self, b: &CalloutBox, tokens: &Tokens) -> Rect {
        let depth = f32::from(b.depth);
        let left = tokens.container_indent * depth;
        let right = self.layout.width() - tokens.container_right * depth;
        Rect::from_min_max(pos2(left, b.top), pos2(right, b.bottom))
            .translate(self.origin.to_vec2())
    }

    /// Paints the boxes, under the text; one inside another is drawn over it.
    pub(super) fn paint_callouts(&self, painter: &Painter, tokens: &Tokens) {
        let clip = painter.clip_rect();
        for b in self.layout.callouts() {
            let r = self.box_rect(b, tokens);
            if !r.intersects(clip) {
                continue;
            }
            let accent = tokens.accent(b.family);
            if b.depth > 0 {
                // Its own colour, not mixed with the one around it.
                painter.rect_filled(r, 5.0, tokens.page_bg);
            }
            painter.rect_filled(r, 5.0, tokens.tint(b.family));
            let edge = Rect::from_min_max(r.min, pos2(r.left() + 3.0, r.bottom()));
            painter.rect_filled(edge, 1.5, accent);
        }
    }

    /// The icon, chevron and placeholder title of the callouts on screen.
    pub(super) fn callout_widgets(&mut self, ui: &mut Ui, id: Id, tokens: &Tokens) {
        let mut pick = None;
        let mut fold = None;
        for i in self.on_screen(ui) {
            let b = &self.editor.doc().blocks()[i];
            let BlockKind::Callout { kind, .. } = &b.kind else {
                continue;
            };
            let p = &self.layout.blocks()[i];
            let family = Family::of(kind);
            let accent = tokens.accent(family);
            let at = pos2(p.x, p.top) + self.origin.to_vec2();
            let row = p.first_row_height(tokens.body_size * tokens.line_height);
            if b.text.is_empty() && !p.has_preedit {
                ui.painter().text(
                    pos2(at.x, at.y + row / 2.0),
                    egui::Align2::LEFT_CENTER,
                    kind_name(kind),
                    tokens.format(&b.kind, &[]).font_id,
                    accent,
                );
            }
            let side = tokens.callout_icon;
            let center = pos2(
                at.x - tokens.callout_icon_room + side / 2.0,
                at.y + row / 2.0,
            );
            let rect = Rect::from_center_size(center, Vec2::splat(side));
            let hit = rect.expand(3.0);
            let r = ui.interact(hit, id.with(("callout-icon", b.id.0)), Sense::click());
            r.widget_info(|| WidgetInfo::labeled(Role::Button, true, Command::CalloutKind.name()));
            self.widgets.controls.push(hit);
            control_background(ui, &r, tokens);
            paint_icon(ui.painter(), rect, family, accent);
            let r = r.on_hover_cursor(CursorIcon::PointingHand);
            if r.on_hover_text(kind_name(kind)).clicked() {
                pick = Some((b.id, i));
            }
            if is_toggle(&b.kind) {
                let folded = self.folds.is_folded(b);
                let c = pos2(at.x + p.width() + 12.0, at.y + row / 2.0);
                let hit = Rect::from_center_size(c, Vec2::splat(22.0));
                let r = ui.interact(hit, id.with(("callout-fold", b.id.0)), Sense::click());
                let name = if folded { tr("Unfold") } else { tr("Fold") };
                r.widget_info(|| WidgetInfo::labeled(Role::DisclosureTriangle, true, name));
                ui.ctx()
                    .accesskit_node_builder(r.id, |n| n.set_expanded(!folded));
                self.widgets.controls.push(hit);
                control_background(ui, &r, tokens);
                paint_chevron(ui.painter(), c, folded, accent);
                let tip = match Command::ToggleFold.shortcut_text(ui.ctx()) {
                    Some(s) => format!("{name} ({s})"),
                    None => name.to_owned(),
                };
                let r = r.on_hover_cursor(CursorIcon::PointingHand);
                if r.on_hover_text(tip).clicked() {
                    fold = Some((b.id, !folded));
                }
            }
        }
        if let Some((b, _)) = pick {
            self.pick_kind(ui.ctx(), b);
        }
        if let Some((b, folded)) = fold {
            self.fold_callout(b, folded);
            self.refocus = true;
        }
    }

    // ---- folding --------------------------------------------------------------------------------------

    /// Folds or opens a callout. A selection reaching inside it goes to the end of its title, so the caret
    /// is never hidden.
    pub fn fold_callout(&mut self, block: BlockId, folded: bool) {
        let doc = self.editor.doc();
        let Some(i) = doc.index_of(block) else { return };
        if folded {
            let inside = i + 1..doc.group(i).end;
            let sel = self.editor.selection();
            let hides = |p: Pos| doc.index_of(p.block).is_some_and(|k| inside.contains(&k));
            if hides(sel.head) || hides(sel.anchor) {
                let end = Pos::new(block, doc.blocks()[i].char_len());
                self.editor.set_selection(Selection::caret(end));
                self.h_pos = None;
            }
        }
        self.folds.set(block, folded);
    }

    /// `Ctrl+Shift+T`: folds or opens the nearest toggle around the caret.
    pub(super) fn toggle_fold(&mut self) {
        let doc = self.editor.doc();
        let mut at = doc.index_of(self.editor.selection().head.block);
        while let Some(i) = at {
            let b = &doc.blocks()[i];
            if is_toggle(&b.kind) {
                let (id, folded) = (b.id, self.folds.is_folded(b));
                self.fold_callout(id, !folded);
                self.scroll_to_caret = true;
                return;
            }
            at = doc.container_of(i);
        }
        self.notice = Some(match self.caret_callout() {
            Some(_) => format!(
                "{} “{}”.",
                tr("This callout doesn't fold. To change that, use the command"),
                Command::ToggleCollapsible.name()
            ),
            None => tr("The caret isn't in a callout.").to_owned(),
        });
    }

    fn caret_callout(&self) -> Option<BlockId> {
        self.editor.callout_of(self.editor.selection().head.block)
    }

    pub(super) fn toggle_collapsible(&mut self, now: f64) {
        let Some(id) = self.caret_callout() else {
            self.notice = Some(tr("The caret isn't in a callout.").to_owned());
            return;
        };
        let on = self
            .editor
            .doc()
            .get(id)
            .is_some_and(|b| !is_toggle(&b.kind));
        self.editor.set_collapsible(id, on, now);
        self.folds.set(id, false);
        self.after_edit();
    }

    // ---- the kind -------------------------------------------------------------------------------------

    pub(super) fn open_kind_picker(&mut self, ctx: &Context) {
        match self.caret_callout() {
            Some(b) => self.pick_kind(ctx, b),
            None => self.notice = Some(tr("The caret isn't in a callout.").to_owned()),
        }
    }

    fn pick_kind(&mut self, ctx: &Context, block: BlockId) {
        let family = match self.editor.doc().get(block).map(|b| &b.kind) {
            Some(BlockKind::Callout { kind, .. }) => Family::of(kind),
            _ => return,
        };
        let entries = Family::ALL
            .iter()
            .map(|f| Entry {
                label: family_name(*f).to_owned(),
                keywords: vec![f.key().to_owned()],
            })
            .collect();
        let current = Family::ALL.iter().position(|f| *f == family);
        let picker = Picker::new(
            ctx,
            tr("Kind of callout"),
            entries,
            current.unwrap_or_default(),
        );
        self.widgets.picker = Some((Choice::CalloutKind(block), picker));
        self.refocus = false;
    }

    pub(super) fn show_kind_picker(
        &mut self,
        ui: &Ui,
        id: Id,
        block: BlockId,
        mut picker: Picker,
        tokens: &Tokens,
    ) -> Option<(Choice, Picker)> {
        let i = self.editor.doc().index_of(block)?;
        let b = self.layout.blocks().get(i)?;
        let at = pos2(b.x - tokens.callout_icon_room, b.top + 28.0) + self.origin.to_vec2();
        let picked = picker.show(ui.ctx(), id.with("callout-kind"), at, |ui, i| {
            let side = tokens.callout_icon;
            let (r, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
            if let Some(f) = Family::ALL.get(i) {
                paint_icon(ui.painter(), r, *f, tokens.accent(*f));
            }
        });
        let Some(picked) = picked else {
            return Some((Choice::CalloutKind(block), picker));
        };
        if let Picked::Entry(i) = picked
            && let Some(f) = Family::ALL.get(i)
        {
            let now = ui.input(|i| i.time);
            self.editor.set_callout_kind(block, f.key(), now);
        }
        self.refocus = true;
        None
    }

    // ---- dropping blocks ------------------------------------------------------------------------------

    /// Which of the callouts around the gap before block `gap` takes blocks dropped at `y`: those whose box
    /// `y` is in. The depth the blocks get.
    pub(super) fn drop_depth(&self, gap: usize, y: f32) -> u8 {
        let doc = self.editor.doc();
        let blocks = self.layout.blocks();
        let min = doc.blocks().get(gap).map_or(0, |b| b.depth);
        let Some(above) = gap.checked_sub(1) else {
            return min;
        };
        // Not in a folded callout, where the blocks would disappear.
        let max = match blocks[..=above].iter().rposition(|b| !b.hidden) {
            Some(i) if i == above && !self.folds.is_folded(&doc.blocks()[i]) => {
                model::max_depth_after(&doc.blocks()[i])
            }
            Some(i) => doc.blocks()[i].depth,
            None => 0,
        };
        let inside = self.layout.callouts().iter();
        inside
            .filter(|b| b.top < y && y < b.bottom)
            .map(|b| b.depth + 1)
            .fold(min, u8::max)
            .clamp(min.min(max), max)
    }

    /// The line showing where a drop goes, in screen coordinates: its left end and right x.
    pub(super) fn drop_line(&self, gap: usize, depth: u8, tokens: &Tokens) -> (Pos2, f32) {
        let doc = self.editor.doc();
        let blocks = self.layout.blocks();
        let above = blocks[..gap].iter().rev().find(|b| !b.hidden);
        let below = blocks.get(gap);
        let same_depth = doc.blocks().get(gap).is_some_and(|b| b.depth == depth);
        let y = match (above, below) {
            (_, Some(b)) if same_depth => {
                // Above the whole box, for a callout.
                let boxes = self.layout.callouts().iter();
                let top = boxes
                    .map(|c| c.top)
                    .find(|t| (0.0..=tokens.callout_pad).contains(&(b.top - t)));
                let title = matches!(doc.blocks()[gap].kind, BlockKind::Callout { .. });
                top.filter(|_| title).unwrap_or(b.top) - tokens.block_gap / 2.0
            }
            (Some(b), _) => b.top + b.height + tokens.block_gap / 2.0,
            (None, _) => 0.0,
        };
        let depth = f32::from(depth);
        let left = tokens.container_indent * depth;
        let right = self.layout.width() - tokens.container_right * depth;
        (pos2(left, y) + self.origin.to_vec2(), self.origin.x + right)
    }
}

/// A light background under the pointer, and a ring for keyboard focus.
pub(super) fn control_background(ui: &Ui, r: &egui::Response, tokens: &Tokens) {
    if r.hovered() {
        ui.painter().rect_filled(r.rect, 4.0, tokens.code_bg);
    }
    if r.has_focus() {
        ui.painter().rect_stroke(
            r.rect,
            4.0,
            Stroke::new(1.5, tokens.text),
            egui::StrokeKind::Inside,
        );
    }
}

fn paint_chevron(painter: &Painter, c: Pos2, folded: bool, color: egui::Color32) {
    let pts = if folded {
        vec![
            c + vec2(-2.0, -4.0),
            c + vec2(2.0, 0.0),
            c + vec2(-2.0, 4.0),
        ]
    } else {
        vec![
            c + vec2(-4.0, -2.0),
            c + vec2(0.0, 2.0),
            c + vec2(4.0, -2.0),
        ]
    };
    painter.add(Shape::line(pts, Stroke::new(1.8, color)));
}

/// Draws a family's icon with plain shapes, on a grid of 16.
fn paint_icon(painter: &Painter, r: Rect, family: Family, color: egui::Color32) {
    let u = r.width() / 16.0;
    let at = |x: f32, y: f32| r.min + vec2(x, y) * u;
    let stroke = Stroke::new(1.5 * u, color);
    let line = |pts: &[(f32, f32)]| {
        let pts = pts.iter().map(|(x, y)| at(*x, *y)).collect();
        painter.add(Shape::line(pts, stroke));
    };
    let closed = |pts: &[(f32, f32)]| {
        let pts = pts.iter().map(|(x, y)| at(*x, *y)).collect();
        painter.add(Shape::closed_line(pts, stroke));
    };
    let dot = |x: f32, y: f32, radius: f32| {
        painter.circle_filled(at(x, y), radius * u, color);
    };
    let ring = |x: f32, y: f32, radius: f32| {
        painter.circle_stroke(at(x, y), radius * u, stroke);
    };
    match family {
        // A pencil.
        Family::Note => {
            closed(&[
                (2.0, 14.0),
                (3.0, 10.0),
                (11.0, 2.0),
                (14.0, 5.0),
                (6.0, 13.0),
            ]);
            line(&[(9.0, 4.0), (12.0, 7.0)]);
        }
        Family::Info => {
            ring(8.0, 8.0, 6.3);
            line(&[(8.0, 7.3), (8.0, 11.5)]);
            dot(8.0, 4.9, 1.0);
        }
        // A light bulb.
        Family::Tip => {
            ring(8.0, 6.3, 4.6);
            line(&[(6.0, 12.5), (10.0, 12.5)]);
            line(&[(6.8, 14.8), (9.2, 14.8)]);
        }
        Family::Warning => {
            closed(&[(8.0, 1.8), (14.8, 14.0), (1.2, 14.0)]);
            line(&[(8.0, 6.0), (8.0, 9.8)]);
            dot(8.0, 11.9, 0.95);
        }
        // A stop sign with a cross.
        Family::Danger => {
            closed(&[
                (5.2, 1.5),
                (10.8, 1.5),
                (14.5, 5.2),
                (14.5, 10.8),
                (10.8, 14.5),
                (5.2, 14.5),
                (1.5, 10.8),
                (1.5, 5.2),
            ]);
            line(&[(5.7, 5.7), (10.3, 10.3)]);
            line(&[(10.3, 5.7), (5.7, 10.3)]);
        }
        Family::Success => {
            ring(8.0, 8.0, 6.3);
            line(&[(5.0, 8.3), (7.2, 10.5), (11.2, 5.8)]);
        }
        Family::Question => {
            ring(8.0, 8.0, 6.3);
            line(&[
                (6.0, 6.2),
                (6.5, 4.9),
                (8.0, 4.3),
                (9.5, 4.9),
                (9.9, 6.2),
                (9.2, 7.4),
                (8.0, 8.2),
                (8.0, 9.4),
            ]);
            dot(8.0, 11.6, 0.95);
        }
        // Two marks: a dot and its tail.
        Family::Quote => {
            for x in [4.3, 11.0] {
                dot(x, 6.0, 2.1);
                line(&[(x + 1.4, 6.0), (x + 1.0, 9.0), (x - 1.2, 11.5)]);
            }
        }
        Family::Example => {
            for y in [3.5, 8.0, 12.5] {
                dot(2.5, y, 1.1);
                line(&[(6.0, y), (14.5, y)]);
            }
        }
        // A sheet with lines.
        Family::Abstract => {
            closed(&[(3.0, 1.5), (13.0, 1.5), (13.0, 14.5), (3.0, 14.5)]);
            line(&[(5.5, 5.0), (10.5, 5.0)]);
            line(&[(5.5, 8.0), (10.5, 8.0)]);
            line(&[(5.5, 11.0), (8.5, 11.0)]);
        }
    }
}
