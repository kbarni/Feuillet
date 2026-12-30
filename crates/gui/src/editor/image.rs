//! Pictures in the page: an image block (or a picture embedded alone in a paragraph) drawn at its width and
//! alignment with its caption under it; the popover that edits it; and the ways to bring one in (the file
//! dialog, a drop, a paste). Loading is in [`super::pictures`].

use std::path::{Path, PathBuf};

use egui::text::LayoutJob;
use egui::{
    Align, Area, CornerRadius, CursorIcon, Frame, Id, Key, Modifiers, Order, Pos2, Rect, Sense,
    Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use feuillet_core::figure::{LABEL_PREFIX, LabelError};
use feuillet_core::inline::{Token, Wiki};
use feuillet_core::numbering::Numbers;
use feuillet_core::{Attrs, Block, BlockAction, BlockId, BlockKind, NewBlock, Pos, Selection};
use feuillet_store::attachments;

use super::layout::{BlockText, Placed};
use super::parts::{Atom, Map, Part};
use super::pictures::{self, Pictures, Source, Status};
use super::{EditorView, block_node_id};
use crate::i18n::tr;
use crate::theme::Tokens;

/// Where there is no picture to show, a box this large says why.
const BOX: Vec2 = vec2(420.0, 84.0);
/// Between a picture and its caption.
const GAP: f32 = 6.0;
/// The width of the strip on a picture's edge that resizes it.
const GRIP: f32 = 12.0;
/// A picture resized with the pointer keeps at least this much of the text's width, in percent.
const MIN_WIDTH: f32 = 5.0;

/// Where pictures come from outside the document.
#[derive(Clone, Debug, Default)]
pub enum Desk {
    /// Nowhere (tests, unless they give some).
    #[default]
    None,
    /// The system's file dialog and clipboard (the app).
    System,
    /// These files (tests): what the dialog gives, and what the clipboard holds.
    Fixed {
        picked: Vec<PathBuf>,
        copied: Vec<PathBuf>,
    },
}

impl Desk {
    fn pick(&self, start: Option<&Path>) -> Vec<PathBuf> {
        match self {
            Desk::None => Vec::new(),
            Desk::Fixed { picked, .. } => picked.clone(),
            Desk::System => {
                let mut dialog = rfd::FileDialog::new()
                    .set_title(tr("Insert an image"))
                    .add_filter(tr("Images"), &attachments::PICTURES);
                if let Some(dir) = start {
                    dialog = dialog.set_directory(dir);
                }
                dialog.pick_files().unwrap_or_default()
            }
        }
    }

    /// The bibliography the user chooses.
    pub(super) fn pick_bibliography(&self, start: &Path) -> Option<PathBuf> {
        match self {
            Desk::System => rfd::FileDialog::new()
                .set_title(tr("Choose a bibliography"))
                .add_filter(tr("Bibliographies"), &["bib", "yml", "yaml"])
                .set_directory(start)
                .pick_file(),
            _ => self.pick(Some(start)).into_iter().next(),
        }
    }

    /// Files copied in the file manager.
    fn copied(&self) -> Vec<PathBuf> {
        match self {
            Desk::None => Vec::new(),
            Desk::Fixed { copied, .. } => copied.clone(),
            Desk::System => arboard::Clipboard::new()
                .and_then(|mut c| c.get().file_list())
                .unwrap_or_default(),
        }
    }
}

/// What a picture's place in the page was worked out from: where it is (relative to the block's text
/// corner), and what stands before its caption.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub rect: Rect,
    /// "Fig. 2 — "
    prefix: Option<String>,
}

/// The popover's fields, as typed; they are applied on Enter or when left.
#[derive(Clone, Debug)]
struct Fields {
    block: BlockId,
    width: String,
    caption: String,
    label: String,
    url: String,
    /// The document revision they were read from.
    rev: u64,
    /// Give the first field focus (opened from the keyboard).
    focus: bool,
    /// Why the label typed was refused.
    refused: Option<&'static str>,
}

/// What the page knows about pictures besides the document.
#[derive(Debug, Default)]
pub struct ImageState {
    /// The picture selected as a whole; its caption holds the caret.
    selected: Option<BlockId>,
    fields: Option<Fields>,
}

impl ImageState {
    /// Whether the popover is open.
    pub fn is_open(&self) -> bool {
        self.fields.is_some()
    }
}

// ---- layout ------------------------------------------------------------------------------------------

/// The picture a block shows, placed in a text column of `width`.
pub fn picture(
    b: &Block,
    width: f32,
    zoom: f32,
    pictures: &Pictures,
    numbers: &Numbers,
) -> Option<Picture> {
    let source = Source::of(b)?;
    let (attrs, align) = match &b.kind {
        BlockKind::Image { attrs, .. } => (attrs.clone(), align_of(attrs)),
        _ => (embed_attrs(b), Align::Center),
    };
    let size = match pictures.status(&source) {
        Status::Ready(natural, _) => {
            let resized = pictures.resizing(b.id).map(|w| w / 100.0 * width);
            shown_size(&attrs, resized, natural, width, zoom)
        }
        _ => vec2(BOX.x.min(width), BOX.y),
    };
    let left = align.align_size_within_range(size.x, egui::Rangef::new(0.0, width));
    Some(Picture {
        rect: Rect::from_min_size(pos2(left.min, GAP), size),
        prefix: match b.kind {
            BlockKind::Image { .. } => numbers.caption_prefix(b, !b.text.is_empty()),
            _ => None,
        },
    })
}

fn align_of(attrs: &Attrs) -> Align {
    match attrs.get("align") {
        Some("left") => Align::Min,
        Some("right") => Align::Max,
        _ => Align::Center,
    }
}

/// `![[plan.png|300]]`: Obsidian's width in pixels.
fn embed_attrs(b: &Block) -> Attrs {
    alias_attrs(pictures::embed(b).and_then(|w| w.alias).as_deref())
}

pub(super) fn alias_attrs(alias: Option<&str>) -> Attrs {
    let mut attrs = Attrs::default();
    if let Some(n) = alias.and_then(|a| a.split('x').next()?.parse::<u32>().ok()) {
        attrs.set("width", Some(&n.to_string()));
    }
    attrs
}

/// A picture's size on the page: what its attributes say, its own size otherwise, `zoom` times as large as
/// the text is, never wider than the text.
pub(super) fn shown_size(
    attrs: &Attrs,
    resized: Option<f32>,
    natural: Vec2,
    text_width: f32,
    zoom: f32,
) -> Vec2 {
    let natural = natural.max(Vec2::splat(1.0)) * zoom;
    let given = |key| attrs.get(key).and_then(|v| length(v, text_width, zoom));
    let size = match (resized.or(given("width")), given("height")) {
        (Some(w), Some(h)) if resized.is_none() => vec2(w, h),
        (Some(w), _) => vec2(w, w * natural.y / natural.x),
        (None, Some(h)) => vec2(h * natural.x / natural.y, h),
        (None, None) => natural,
    };
    (size * (text_width / size.x).min(1.0)).max(Vec2::splat(8.0))
}

/// A Pandoc length in points of the screen (96 to the inch, as browsers count): `70%` of the text's width,
/// `5cm`, `40mm`, `2in`, `200pt`, `300px` or `300`. The export reads the same ones.
fn length(v: &str, text_width: f32, zoom: f32) -> Option<f32> {
    let split = v
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(v.len());
    let n: f32 = v[..split].parse().ok()?;
    let points = match &v[split..] {
        "%" => return Some(n / 100.0 * text_width).filter(|p| p.is_finite() && *p > 0.0),
        "cm" => n * 96.0 / 2.54,
        "mm" => n * 96.0 / 25.4,
        "in" => n * 96.0,
        "pt" => n * 96.0 / 72.0,
        "px" | "" => n,
        _ => return None,
    };
    Some(points * zoom).filter(|p| p.is_finite() && *p > 0.0)
}

/// The caption under a picture: one part as wide as the text, so a click anywhere beside it lands in it.
pub fn parts(text: &BlockText<'_>, width: f32, picture: &Picture) -> (Vec<Part>, f32) {
    let len = text.block.char_len();
    let (mut job, mut map, mut formulas) = match pictures::embed(text.block) {
        // The file's name, unless the caret is on the source.
        Some(w) if text.active.is_none() && text.preedit.is_none() => {
            let (job, map) = file_name(text, w, len);
            (job, map, super::math::Inline::default())
        }
        _ => text.job(0, len, width),
    };
    if let Some(prefix) = &picture.prefix {
        let mut with = LayoutJob::default();
        with.append(prefix, 0.0, text.tokens.format(&text.block.kind, &[]));
        for s in &job.sections {
            let piece = &job.text[s.byte_range.start.0..s.byte_range.end.0];
            with.append(piece, s.leading_space, s.format.clone());
        }
        map = map.after(prefix.chars().count());
        formulas = formulas.after(prefix.chars().count());
        job = with;
    }
    let align = match &text.block.kind {
        BlockKind::Image { attrs, .. } => align_of(attrs),
        _ => Align::Center,
    };
    job.wrap.max_width = width.max(20.0);
    job.halign = align;
    let galley = text.ctx.fonts_mut(|f| f.layout_job(job));
    // An aligned galley is laid out around its anchor: x = 0 is its middle, or its right edge.
    let x = match align {
        Align::Min => 0.0,
        Align::Center => width / 2.0,
        Align::Max => width,
    };
    let top = picture.rect.bottom() + GAP;
    let mut part = Part::new(0, len, vec2(x, top), galley, map);
    super::math::place(&mut part, formulas);
    let height = top + part.galley.size().y + GAP;
    part.area = Rect::from_x_y_ranges(0.0..=width, 0.0..=height);
    (vec![part], height)
}

/// An embedded picture's name (or the words after its `|`) in place of its source.
fn file_name(text: &BlockText<'_>, w: Wiki, len: usize) -> (LayoutJob, Map) {
    let sized = |a: &String| a.starts_with(|c: char| c.is_ascii_digit());
    let name = w.alias.clone().filter(|a| !sized(a)).unwrap_or_else(|| {
        let name = w.target.rsplit('/').next();
        name.unwrap_or_default().to_owned()
    });
    let caption = BlockKind::Image {
        url: String::new(),
        attrs: Attrs::default(),
    };
    let mut job = LayoutJob::default();
    job.append(&name, 0.0, text.tokens.format(&caption, &[]));
    let atom = Atom {
        start: 0,
        end: len,
        at: 0,
        shown: name.chars().count(),
        token: Token::Wiki(w),
    };
    (job, Map::new(0, vec![atom]))
}

// ---- drawing and pointer -----------------------------------------------------------------------------

impl EditorView {
    fn image_block(&self, id: BlockId) -> Option<(&Block, &Attrs, &str)> {
        let b = self.editor.doc().get(id)?;
        match &b.kind {
            BlockKind::Image { url, attrs } => Some((b, attrs, url)),
            _ => None,
        }
    }

    /// The picture selected as a whole, while the caret is in its caption.
    pub fn selected_image(&self) -> Option<BlockId> {
        let sel = self.editor.selection();
        self.image
            .selected
            .filter(|id| sel.is_caret() && sel.head.block == *id && self.image_block(*id).is_some())
    }

    /// Where a block's picture is on screen, as of the last frame (tests, the popover).
    pub fn picture_rect(&self, id: BlockId) -> Option<Rect> {
        let i = self.editor.doc().index_of(id)?;
        let b = self.layout.blocks().get(i).filter(|b| !b.hidden)?;
        let at = pos2(b.x, b.top) + self.origin.to_vec2();
        Some(b.picture.as_ref()?.rect.translate(at.to_vec2()))
    }

    /// The blocks showing a picture near the visible part of the page.
    pub(super) fn pictures_in_view(&self, viewport: Rect) -> Vec<BlockId> {
        let blocks = self.layout.blocks();
        let margin = viewport.height();
        let first = blocks.partition_point(|b| b.top + b.height < viewport.top() - margin);
        blocks[first..]
            .iter()
            .take_while(|b| b.top < viewport.bottom() + margin)
            .filter(|b| b.picture.is_some() && !b.hidden)
            .map(|b| b.id)
            .collect()
    }

    /// Draws a block's picture, or a box that says why there is none. `selected` tints it.
    pub(super) fn paint_picture(
        &self,
        painter: &egui::Painter,
        b: &Placed,
        at: Pos2,
        selected: bool,
        tokens: &Tokens,
    ) {
        let (Some(picture), Some(block)) = (&b.picture, self.editor.doc().get(b.id)) else {
            return;
        };
        let rect = picture.rect.translate(at.to_vec2());
        let status = Source::of(block).map(|s| self.pictures.status(&s));
        match status {
            Some(Status::Ready(_, Some(texture))) => {
                let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                painter.image(texture.0.id(), rect, uv, tokens.picture_tint);
            }
            Some(Status::Ready(_, None) | Status::Loading) => {
                painter.rect_filled(rect, 4.0, tokens.raw_bg);
            }
            _ => {
                painter.rect_filled(rect, 4.0, tokens.raw_bg);
                let edge = Stroke::new(1.0, tokens.divider);
                painter.rect_stroke(rect, 4.0, edge, StrokeKind::Inside);
            }
        }
        if selected {
            painter.rect_filled(rect, 0.0, tokens.selection);
        }
        if self.selected_image() == Some(b.id) {
            let ring = Stroke::new(2.0, tokens.picture_ring);
            painter.rect_stroke(rect, 2.0, ring, StrokeKind::Outside);
        }
        // Where a caption would go, while the caret is there.
        let head = self.editor.selection().head;
        if head.block == b.id
            && block.text.is_empty()
            && self.preedit.is_none()
            && let Some(caret) = self.caret_rect(head)
        {
            painter.text(
                caret.right_center() + self.origin.to_vec2() + vec2(6.0, 0.0),
                egui::Align2::LEFT_CENTER,
                tr("Write a caption"),
                tokens.font(&block.kind),
                tokens.muted,
            );
        }
    }

    /// The message and button of pictures that can't be shown, and the edges that resize the others.
    /// After the page's own response, so they get the pointer over it.
    pub(super) fn picture_widgets(
        &mut self,
        ui: &mut Ui,
        editor: Id,
        width: f32,
        viewport: Rect,
        tokens: &Tokens,
    ) {
        for id in self.pictures_in_view(viewport) {
            let (Some(rect), Some(block)) = (self.picture_rect(id), self.editor.doc().get(id))
            else {
                continue;
            };
            let Some(source) = Source::of(block) else {
                continue;
            };
            let status = self.pictures.status(&source);
            if let Status::Ready(..) = status {
                if matches!(block.kind, BlockKind::Image { .. }) {
                    self.resize_grips(ui, editor, id, rect, width, tokens);
                }
                continue;
            }
            let (message, action) = explain(&status);
            let node = block_node_id(editor, id).with("picture");
            let mut inside = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(node)
                    .max_rect(rect.shrink2(vec2(12.0, 8.0)))
                    .layout(egui::Layout::top_down(Align::Center)),
            );
            inside.add_space(4.0);
            let shown = match &status {
                Status::Remote(host) => format!("{message} {host}"),
                Status::Loading => message.to_owned(),
                _ => format!("{message} {}", source.url),
            };
            inside.add(egui::Label::new(egui::RichText::new(shown).color(tokens.muted)).truncate());
            if let Some(action) = action
                && inside.button(action).clicked()
            {
                match status {
                    Status::Unreachable => self.pictures.retry(&source),
                    Status::Remote(_) => {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(&source.url));
                    }
                    _ => self.pictures.allow(&source),
                }
            }
        }
    }

    /// Drags on the left and right edges of a picture change its width; the height follows.
    fn resize_grips(
        &mut self,
        ui: &Ui,
        editor: Id,
        id: BlockId,
        rect: Rect,
        width: f32,
        tokens: &Tokens,
    ) {
        let Some((_, attrs, _)) = self.image_block(id) else {
            return;
        };
        let align = align_of(attrs);
        for right in [false, true] {
            // An edge at the margin the picture is aligned to can't move.
            if (align == Align::Min && !right) || (align == Align::Max && right) {
                continue;
            }
            let x = if right { rect.right() } else { rect.left() };
            let strip = Rect::from_center_size(
                pos2(x, rect.center().y),
                vec2(GRIP, rect.height().max(GRIP)),
            );
            let node = block_node_id(editor, id).with(("grip", right));
            let r = ui.interact(strip, node, Sense::drag());
            if r.hovered() || r.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                let bar = Rect::from_center_size(
                    strip.center(),
                    vec2(4.0, (rect.height() * 0.5).min(48.0)),
                );
                ui.painter()
                    .rect_filled(bar, CornerRadius::same(2), tokens.picture_ring);
            }
            if r.dragged()
                && let Some(p) = r.interact_pointer_pos()
            {
                let wide = match align {
                    Align::Center => 2.0 * (p.x - rect.center().x).abs(),
                    Align::Min => p.x - rect.left(),
                    Align::Max => rect.right() - p.x,
                };
                let percent = (wide / width * 100.0).round().clamp(MIN_WIDTH, 100.0);
                if self.pictures.resize(Some((id, percent))) {
                    ui.ctx().request_repaint();
                }
            }
            if r.drag_stopped()
                && let Some(percent) = self.pictures.resizing(id)
            {
                self.pictures.resize(None);
                let now = ui.input(|i| i.time);
                self.set_width(id, &format!("{percent}%"), now);
            }
        }
    }

    /// A width replaces a height too: the picture keeps its proportions.
    fn set_width(&mut self, id: BlockId, width: &str, now: f64) {
        let width = width.trim();
        let value = (!width.is_empty()).then_some(width);
        self.editor.set_image_width(id, value, now);
    }

    /// A press on a picture selects it and opens its popover. Returns true when the press was used.
    pub(super) fn press_on_picture(&mut self, ui: &Ui, pos: Pos2) -> bool {
        let found = self.layout.blocks().iter().find(|b| {
            b.picture.is_some()
                && self.image_block(b.id).is_some()
                && self
                    .picture_rect(b.id)
                    .is_some_and(|r| r.expand2(vec2(GRIP / 2.0, 0.0)).contains(pos))
        });
        let id = found.map(|b| b.id);
        if let Some(id) = id {
            self.select_image(id);
            if self.image.fields.as_ref().is_none_or(|f| f.block != id) {
                self.open_fields(id, false);
            }
            ui.ctx().request_repaint();
        } else {
            self.image.selected = None;
        }
        id.is_some()
    }

    fn select_image(&mut self, id: BlockId) {
        let end = self.editor.doc().get(id).map_or(0, Block::char_len);
        self.editor
            .set_selection(Selection::caret(Pos::new(id, end)));
        self.image.selected = Some(id);
        self.h_pos = None;
        self.drag = None;
    }

    pub(super) fn unselect_image(&mut self) {
        self.image.selected = None;
    }

    /// Keys for a picture: Backspace and Delete in an empty caption select it, then delete it; Escape lets
    /// go. Returns true when the key was used.
    pub(super) fn image_key(&mut self, key: Key, m: Modifiers, now: f64) -> bool {
        let head = self.editor.selection().head;
        let erase = matches!(key, Key::Backspace | Key::Delete) && !m.shift && !m.alt;
        if self.selected_image().is_some() {
            self.image.fields = None;
            self.unselect_image();
            if erase {
                self.editor.delete_blocks(now);
                self.after_edit();
                return true;
            }
            return key == Key::Escape;
        }
        let empty = self
            .image_block(head.block)
            .is_some_and(|(b, _, _)| b.text.is_empty());
        if erase && empty && self.editor.selection().is_caret() {
            self.image.selected = Some(head.block);
            return true;
        }
        false
    }

    /// A picture's name for screen readers: its number and caption, or what it is and why it isn't shown.
    pub(super) fn image_name(&self, b: &Block) -> String {
        let number = self
            .layout
            .numbers()
            .caption_prefix(b, !b.text.is_empty())
            .unwrap_or_default();
        let mut name = format!("{number}{}", b.text);
        if name.is_empty() {
            name = tr("Image without a caption").to_owned();
        }
        let status = Source::of(b).map(|s| self.pictures.status(&s));
        if let Some(status) = status.filter(|s| !matches!(s, Status::Ready(..))) {
            name = format!("{name}. {}", explain(&status).0);
        }
        name
    }
}

/// Why a picture isn't shown, and what the user can do about it.
fn explain(status: &Status) -> (&'static str, Option<&'static str>) {
    match status {
        Status::Loading | Status::Ready(..) => (tr("Loading the image…"), None),
        Status::Missing => (tr("Image not found:"), None),
        Status::Unreadable => (tr("This image can't be shown:"), None),
        Status::Remote(_) => (
            tr("Image on the web, not loaded:"),
            Some(tr("Open in browser")),
        ),
        Status::Unreachable => (
            tr("This image couldn't be loaded from the web:"),
            Some(tr("Try again")),
        ),
        Status::Outside => (
            tr("Image outside the document's folder, not loaded:"),
            Some(tr("Show it this time")),
        ),
        Status::NoFolder => (
            tr("This document has no file yet, so the image can't be found:"),
            None,
        ),
    }
}

// ---- the popover -------------------------------------------------------------------------------------

impl EditorView {
    fn read_fields(&self, id: BlockId, focus: bool) -> Option<Fields> {
        let (b, attrs, url) = self.image_block(id)?;
        let label = attrs.id.clone().unwrap_or_default();
        Some(Fields {
            block: id,
            width: attrs.get("width").unwrap_or_default().to_owned(),
            caption: b.text.clone(),
            label: label
                .strip_prefix(LABEL_PREFIX)
                .map(str::to_owned)
                .unwrap_or(label),
            url: url.to_owned(),
            rev: self.editor.doc().revision(),
            focus,
            refused: None,
        })
    }

    fn open_fields(&mut self, id: BlockId, focus: bool) {
        self.image.fields = self.read_fields(id, focus);
    }

    /// "Image properties…": the popover of the picture the caret is in, with the keyboard in it.
    pub(super) fn open_image_properties(&mut self) {
        let id = self.editor.selection().head.block;
        if self.image_block(id).is_none() {
            self.notice = Some(tr("Put the caret in an image's caption first.").to_owned());
            return;
        }
        self.image.selected = Some(id);
        self.scroll_to_caret = true;
        self.open_fields(id, true);
    }

    /// Applies what was typed and differs from the document. Returns why the label was refused, if it was.
    fn apply_fields(&mut self, f: &Fields, now: f64) -> Option<&'static str> {
        let current = self.read_fields(f.block, false)?;
        if f.width.trim() != current.width {
            // An unreadable width is dropped: the field shows what the picture has.
            let width = f.width.trim();
            let width = match width.parse::<f32>() {
                Ok(_) => format!("{width}%"),
                Err(_) => width.to_owned(),
            };
            if width.is_empty() || length(&width, 100.0, 1.0).is_some() {
                self.set_width(f.block, &width, now);
            }
        }
        if f.caption != current.caption {
            self.editor.set_image_caption(f.block, &f.caption, now);
        }
        if f.url.trim() != current.url && !f.url.trim().is_empty() {
            self.editor.set_image_url(f.block, f.url.trim(), now);
        }
        if f.label.trim() != current.label {
            return match self.editor.set_image_label(f.block, &f.label, now) {
                Ok(()) => None,
                Err(LabelError::BadName) => {
                    Some(tr("A label is one word: letters, digits, - _ : and dots."))
                }
                Err(LabelError::Taken) => Some(tr("Another block already has this label.")),
            };
        }
        None
    }

    pub(super) fn image_popover(&mut self, ui: &Ui, editor: Id) {
        let Some(mut f) = self.image.fields.take() else {
            return;
        };
        let (Some(rect), Some((_, attrs, _))) =
            (self.picture_rect(f.block), self.image_block(f.block))
        else {
            return;
        };
        let now = ui.input(|i| i.time);
        // Changed elsewhere (a preset, undo): show what the document says.
        if f.rev != self.editor.doc().revision()
            && let Some(fresh) = self.read_fields(f.block, f.focus)
        {
            f = fresh;
        }
        let align = align_of(attrs);
        let width = attrs.get("width").unwrap_or_default().to_owned();
        let source = Source {
            url: f.url.clone(),
            embed: false,
        };
        let file = self.pictures.file(&source).map(Path::to_path_buf);
        let mut apply = false;
        let mut new_width = None;
        let mut new_align = None;
        let mut open = None;
        // Under the caption, so both stay in view.
        let bottom = self
            .editor
            .doc()
            .index_of(f.block)
            .and_then(|i| self.layout.blocks().get(i))
            .map_or(rect.bottom(), |b| self.origin.y + b.top + b.height);
        let below = pos2(rect.left(), bottom.min(ui.clip_rect().bottom()));
        let area = Area::new(editor.with("image-popover"))
            .order(Order::Foreground)
            .fixed_pos(below)
            .constrain(true)
            .show(ui.ctx(), |ui| {
                let frame = Frame::popup(ui.style()).show(ui, |ui| {
                    egui::Grid::new("image-fields")
                        .num_columns(2)
                        .show(ui, |ui| {
                            let mut field = |ui: &mut Ui, name, text: &mut String, hint, focus| {
                                let label = ui.label(name);
                                let r = ui
                                    .add(
                                        egui::TextEdit::singleline(text)
                                            .hint_text(hint)
                                            .desired_width(280.0),
                                    )
                                    .labelled_by(label.id);
                                if focus {
                                    r.request_focus();
                                }
                                apply |= r.lost_focus();
                                ui.end_row();
                            };
                            let focus = std::mem::take(&mut f.focus);
                            field(
                                ui,
                                tr("Caption"),
                                &mut f.caption,
                                tr("Shown under the image"),
                                focus,
                            );
                            field(
                                ui,
                                tr("Width"),
                                &mut f.width,
                                tr("Natural size, or 60%, 8cm…"),
                                false,
                            );
                            ui.label("");
                            ui.horizontal(|ui| {
                                for preset in ["25%", "50%", "75%", "100%"] {
                                    if ui.selectable_label(width == preset, preset).clicked() {
                                        new_width = Some(preset);
                                    }
                                }
                                if ui
                                    .selectable_label(width.is_empty(), tr("Natural"))
                                    .clicked()
                                {
                                    new_width = Some("");
                                }
                            });
                            ui.end_row();
                            ui.label(tr("Alignment"));
                            ui.horizontal(|ui| {
                                for (name, a, value) in [
                                    (tr("Left"), Align::Min, "left"),
                                    (tr("Centre"), Align::Center, ""),
                                    (tr("Right"), Align::Max, "right"),
                                ] {
                                    if ui.selectable_label(align == a, name).clicked() {
                                        new_align = Some(value);
                                    }
                                }
                            });
                            ui.end_row();
                            field(
                                ui,
                                tr("Label"),
                                &mut f.label,
                                tr("A word, to refer to it as @fig:word"),
                                false,
                            );
                            field(ui, tr("File"), &mut f.url, "", false);
                        });
                    if let Some(why) = f.refused {
                        ui.colored_label(ui.visuals().warn_fg_color, why);
                    }
                    ui.horizontal(|ui| {
                        let r = ui.add_enabled(file.is_some(), egui::Button::new(tr("Open")));
                        if r.clicked() {
                            open.clone_from(&file);
                        }
                        let r =
                            ui.add_enabled(file.is_some(), egui::Button::new(tr("Show in folder")));
                        if r.clicked() {
                            open = file
                                .as_deref()
                                .and_then(Path::parent)
                                .map(Path::to_path_buf);
                        }
                    });
                });
                frame.response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Group, true, tr("Image properties"))
                });
            });
        if apply {
            f.refused = self.apply_fields(&f, now);
        }
        if let Some(w) = new_width {
            self.set_width(f.block, w, now);
        }
        if let Some(a) = new_align {
            let value = (!a.is_empty()).then_some(a);
            self.editor.set_image_attr(f.block, "align", value, now);
        }
        if let Some(path) = open
            && let Err(e) = open::that_detached(&path)
        {
            self.notice = Some(format!("{} {}: {e}", tr("Can't open"), path.display()));
        }
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        let pressed = ui.input(|i| {
            let at = i.pointer.interact_pos();
            at.filter(|_| i.pointer.primary_pressed())
        });
        let elsewhere = pressed
            .is_some_and(|p| !area.response.rect.contains(p) && !rect.expand(GRIP).contains(p));
        if escape || elsewhere {
            if let Some(why) = self.apply_fields(&f, now) {
                self.notice = Some(why.to_owned());
            }
            if escape {
                self.refocus = true;
            }
            return;
        }
        // A refused label stays in its field with the reason; what was applied is read back.
        if f.refused.is_none()
            && f.rev != self.editor.doc().revision()
            && let Some(fresh) = self.read_fields(f.block, false)
        {
            f = fresh;
        } else {
            f.rev = self.editor.doc().revision();
        }
        self.image.fields = Some(f);
    }
}

// ---- bringing pictures in ----------------------------------------------------------------------------

impl EditorView {
    /// The document's folder; without one, says why no picture can be added.
    fn picture_folder(&mut self) -> Option<PathBuf> {
        let dir = self.pictures.dir().map(Path::to_path_buf);
        if dir.is_none() {
            self.notice = Some(
                tr("Images are kept next to the document, and this one has no file yet.")
                    .to_owned(),
            );
        }
        dir
    }

    /// Copies files next to the document; those that can't be are told in the notice.
    fn attach(&mut self, files: &[PathBuf]) -> Vec<NewBlock> {
        let Some(dir) = self.picture_folder() else {
            return Vec::new();
        };
        let mut failed = Vec::new();
        let mut blocks = Vec::new();
        for f in files {
            match attachments::attach_file(&dir, f) {
                Ok(url) => blocks.push(image_of(url)),
                Err(e) => {
                    let name = f.file_name().unwrap_or(f.as_os_str()).to_string_lossy();
                    failed.push(format!("{name} ({e})"));
                }
            }
        }
        if !failed.is_empty() {
            self.notice = Some(format!("{} {}.", tr("Not added:"), failed.join(", ")));
        }
        blocks
    }

    /// Puts pictures at the caret: in the text of a table's cell, as blocks elsewhere.
    fn insert_images(&mut self, blocks: Vec<NewBlock>, now: f64) {
        if self.in_table() {
            self.insert_in_cell(&blocks, now);
        } else {
            self.insert_image_blocks(blocks, now);
        }
    }

    fn insert_image_blocks(&mut self, blocks: Vec<NewBlock>, now: f64) {
        for b in blocks {
            self.editor.insert_block(b, now);
            self.after_edit();
        }
    }

    /// "Insert image…"
    pub(super) fn insert_image_dialog(&mut self, now: f64) {
        let Some(dir) = self.picture_folder() else {
            return;
        };
        let files = self.desk.pick(Some(&dir));
        let blocks = self.attach(&files);
        self.insert_images(blocks, now);
        self.refocus = true;
    }

    /// `/image`: the typed command goes and the first picture takes its place, as one undo step. Returns
    /// false for the other entries of the menu.
    pub(super) fn slash_image(
        &mut self,
        from: Pos,
        to: Pos,
        action: &BlockAction,
        now: f64,
    ) -> bool {
        let BlockAction::Insert(NewBlock {
            kind: BlockKind::Image { url, .. },
            ..
        }) = action
        else {
            return false;
        };
        if !url.is_empty() {
            return false;
        }
        let mut blocks = Vec::new();
        if let Some(dir) = self.picture_folder() {
            let files = self.desk.pick(Some(&dir));
            blocks = self.attach(&files);
        }
        if blocks.is_empty() {
            // Nothing chosen: only the typed command goes.
            self.editor.set_selection(Selection {
                anchor: from,
                head: to,
            });
            self.editor.delete_selection(now);
        } else if self.in_table() {
            self.editor.set_selection(Selection {
                anchor: from,
                head: to,
            });
            self.insert_in_cell(&blocks, now);
        } else {
            let first = BlockAction::Insert(blocks.remove(0));
            self.editor.convert_typed(from, to, first, now);
            self.insert_images(blocks, now);
        }
        self.after_edit();
        self.refocus = true;
        true
    }

    /// Pastes the picture files copied in a file manager. Returns false when there are none.
    pub(super) fn paste_files(&mut self, now: f64) -> bool {
        let mut files = self.desk.copied();
        files.retain(|f| attachments::is_picture(f));
        if files.is_empty() {
            return false;
        }
        let blocks = self.attach(&files);
        self.insert_images(blocks, now);
        true
    }

    /// Pastes a bitmap (a screenshot, part of a picture) as a PNG file next to the document.
    pub(super) fn paste_bitmap(&mut self, image: &egui::ColorImage, now: f64) {
        let Some(dir) = self.picture_folder() else {
            return;
        };
        let added = png(image)
            .ok_or_else(|| tr("the image can't be read").to_owned())
            .and_then(|bytes| {
                attachments::attach_bytes(&dir, "image.png", &bytes).map_err(|e| e.to_string())
            });
        match added {
            Ok(url) => self.insert_images(vec![image_of(url)], now),
            Err(e) => self.notice = Some(format!("{} {e}.", tr("Not added:"))),
        }
    }

    /// Files dropped on the page go between the blocks at the pointer, with a line showing where.
    pub(super) fn handle_drops(&mut self, ui: &Ui, width: f32, tokens: &Tokens) {
        let (hovered, dropped, pos, now) = ui.input(|i| {
            let dropped: Vec<PathBuf> = i
                .raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect();
            (
                !i.raw.hovered_files.is_empty(),
                dropped,
                i.pointer.latest_pos(),
                i.time,
            )
        });
        if !hovered && dropped.is_empty() {
            return;
        }
        // The block it goes after. Some systems don't say where the pointer is during a drag: then it is
        // the caret's.
        let at = pos
            .filter(|p| ui.clip_rect().contains(*p))
            .map(|p| self.drop_gap(p.y - self.origin.y).saturating_sub(1))
            .or_else(|| {
                let head = self.editor.selection().head;
                self.editor.doc().index_of(head.block)
            });
        let Some(b) = at.and_then(|i| self.layout.blocks().get(i)) else {
            return;
        };
        if dropped.is_empty() {
            let y = self.origin.y + b.top + b.height + tokens.block_gap / 2.0;
            ui.painter().hline(
                self.origin.x..=self.origin.x + width,
                y,
                Stroke::new(2.0, tokens.caret),
            );
            return;
        }
        let id = b.id;
        let blocks = self.attach(&dropped);
        if !blocks.is_empty() {
            let end = self.editor.doc().get(id).map_or(0, Block::char_len);
            self.editor
                .set_selection(Selection::caret(Pos::new(id, end)));
            self.insert_image_blocks(blocks, now);
            self.refocus = true;
        }
    }
}

fn image_of(url: String) -> NewBlock {
    let attrs = Attrs::default();
    NewBlock::new(BlockKind::Image { url, attrs }, "")
}

fn png(image: &egui::ColorImage) -> Option<Vec<u8>> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let [w, h] = image.resolution();
    let rgba: Vec<u8> = image
        .pixels()
        .iter()
        .flat_map(egui::Color32::to_srgba_unmultiplied)
        .collect();
    let mut out = Vec::new();
    let encoder =
        PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Adaptive);
    let (w, h) = (u32::try_from(w).ok()?, u32::try_from(h).ok()?);
    image::ImageEncoder::write_image(encoder, &rgba, w, h, image::ExtendedColorType::Rgba8).ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_keeps_its_proportions_and_never_passes_the_text() {
        let natural = vec2(400.0, 200.0);
        let zoomed = |attrs: &str, zoom: f32| {
            let attrs = Attrs::parse(attrs).unwrap_or_default();
            shown_size(&attrs, None, natural, 1000.0, zoom)
        };
        let size = |attrs: &str| zoomed(attrs, 1.0);
        assert_eq!(size("{}"), natural);
        assert_eq!(size("{width=50%}"), vec2(500.0, 250.0));
        assert_eq!(size("{height=100px}"), vec2(200.0, 100.0));
        assert_eq!(size("{width=1in}").x, 96.0);
        assert_eq!(size("{width=300%}"), vec2(1000.0, 500.0));
        assert_eq!(size("{width=large}"), natural, "an unknown unit is ignored");
        // The width of the text has the zoom already.
        assert_eq!(zoomed("{width=50%}", 2.0), size("{width=50%}"));
        assert_eq!(zoomed("{width=1in}", 2.0), 2.0 * size("{width=1in}"));
        assert_eq!(zoomed("{}", 2.0), 2.0 * natural);
    }
}
