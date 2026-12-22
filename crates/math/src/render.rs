//! A formula as a bitmap: laid out by typst in a closed world (one source we wrote, fonts, no
//! files, packages, network or clock), then its outlines filled at the exact pixel size asked for.

use std::sync::OnceLock;

use tiny_skia::{FillRule, Mask, Path, PathBuilder, Stroke, Transform};
use ttf_parser::{GlyphId, OutlineBuilder};
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::layout::{Frame, FrameItem};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook, TextItem};
use typst::utils::LazyHash;
use typst::visualize::{CurveItem, Geometry, Shape};
use typst::{Library, LibraryExt as _, World};
use typst_kit::fonts::FontStore;
use typst_layout::PagedDocument;

use crate::fonts::{MATH_FONT, fonts, own};
use crate::translate::{MathError, literal, translate};

/// The widest and highest bitmap, in pixels: what every graphics card takes as a texture.
const MAX_SIDE: f32 = 4096.0;

/// A drawn formula. Its colour is up to who shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    pub width: usize,
    pub height: usize,
    /// Pixels from the top of the bitmap down to the baseline of the text.
    pub baseline: usize,
    /// Coverage of each pixel, row by row.
    pub alpha: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderError {
    /// The formula uses something that isn't supported.
    Math(MathError),
    /// The result would be larger than a texture can be.
    TooLarge,
    /// typst refused the formula.
    Layout(String),
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RenderError::Math(e) => e.fmt(f),
            RenderError::TooLarge => write!(f, "the formula is too large"),
            RenderError::Layout(e) => write!(f, "the formula can't be laid out: {e}"),
        }
    }
}

impl std::error::Error for RenderError {}

impl From<MathError> for RenderError {
    fn from(e: MathError) -> Self {
        RenderError::Math(e)
    }
}

/// Draws a formula at `size` points, `scale` pixels per point; `display` for one on its own line.
///
/// One with characters the math font lacks uses the system's fonts for them: finding those takes a while,
/// once.
pub fn render(tex: &str, display: bool, size: f32, scale: f32) -> Result<Bitmap, RenderError> {
    let markup = translate(tex)?.markup;
    let body = match (markup.is_empty(), display) {
        (true, _) => "\"\"".to_owned(),
        (false, true) => format!("display({markup})"),
        (false, false) => markup,
    };
    let size = size.clamp(1.0, 500.0);
    let scale = scale.clamp(0.1, 16.0);
    let font = literal(MATH_FONT);
    // The letter in front marks the baseline and where the formula starts; it isn't drawn.
    let source = format!(
        "#set page(width:auto,height:auto,margin:0pt)\n#set text(font:{font},size:{size}pt)\n#show math.equation:set text(font:{font})\n\\u{{78}}${body}$",
    );
    let out = outlines(source.clone(), own(), scale)?;
    let out = if out.missing {
        outlines(source, fonts(), scale)?
    } else {
        out
    };
    draw(&out)
}

/// Lays a typst source out: its outlines in pixels.
fn outlines(
    source: String,
    fonts: &'static FontStore,
    scale: f32,
) -> Result<Outlines, RenderError> {
    let world = Closed {
        main: Source::new(main_id()?, source),
        fonts,
    };
    let result = typst::compile::<PagedDocument>(&world);
    // Nothing is laid out twice (the caller keeps the bitmap): don't let typst's cache grow.
    typst::comemo::evict(2);
    let doc = result.output.map_err(|errors| {
        RenderError::Layout(
            errors
                .first()
                .map_or_else(String::new, |e| e.message.to_string()),
        )
    })?;
    let page = doc
        .pages()
        .first()
        .ok_or_else(|| RenderError::Layout("no page".to_owned()))?;
    let mut out = Outlines {
        width: px(page.frame.width().to_pt()) * scale,
        ..Outlines::default()
    };
    out.frame(&page.frame, Transform::from_scale(scale, scale));
    Ok(out)
}

// ---- the world -------------------------------------------------------------------------------------

fn main_id() -> Result<FileId, RenderError> {
    let path =
        VirtualPath::new("/formula.typ").map_err(|e| RenderError::Layout(format!("{e:?}")))?;
    Ok(RootedPath::new(VirtualRoot::Project, path).intern())
}

struct Closed {
    main: Source,
    fonts: &'static FontStore,
}

impl World for Closed {
    fn library(&self) -> &LazyHash<Library> {
        static LIBRARY: OnceLock<LazyHash<Library>> = OnceLock::new();
        LIBRARY.get_or_init(|| LazyHash::new(Library::default()))
    }

    fn book(&self) -> &LazyHash<FontBook> {
        self.fonts.book()
    }

    fn main(&self) -> FileId {
        self.main.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            Ok(self.main.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }

    fn file(&self, _id: FileId) -> FileResult<Bytes> {
        Err(FileError::AccessDenied)
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.font(index)
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}

// ---- drawing ---------------------------------------------------------------------------------------

/// What a frame draws, in pixels, before it is known how large the bitmap is.
#[derive(Default)]
struct Outlines {
    paths: Vec<Path>,
    /// Where the marker letter ends, on the baseline.
    origin: Option<(f32, f32)>,
    width: f32,
    /// A character no font has.
    missing: bool,
}

fn draw(out: &Outlines) -> Result<Bitmap, RenderError> {
    let (x0, baseline) = out.origin.unwrap_or_default();
    let advance = out.width - x0;
    // The room the formula takes, and any ink outside of it.
    let (mut left, mut right) = (x0, x0 + advance.max(1.0));
    let (mut top, mut bottom) = (baseline - 1.0, baseline);
    for p in &out.paths {
        let b = p.bounds();
        left = left.min(b.left());
        right = right.max(b.right());
        top = top.min(b.top());
        bottom = bottom.max(b.bottom());
    }
    let above = (baseline - top).ceil();
    let (width, height) = (
        (right - left).ceil(),
        above + (bottom - baseline).ceil().max(0.0),
    );
    if !(width <= MAX_SIDE && height <= MAX_SIDE) {
        return Err(RenderError::TooLarge);
    }
    let (w, h) = (width as u32, height as u32);
    let mut mask = Mask::new(w, h).ok_or(RenderError::TooLarge)?;
    // The baseline falls on a pixel boundary.
    let place = Transform::from_translate(-left, above - baseline);
    for p in &out.paths {
        mask.fill_path(p, FillRule::Winding, true, place);
    }
    Ok(Bitmap {
        width: w as usize,
        height: h as usize,
        baseline: above as usize,
        alpha: mask.data().to_vec(),
    })
}

fn px(pt: f64) -> f32 {
    pt as f32
}

impl Outlines {
    fn frame(&mut self, frame: &Frame, ts: Transform) {
        for (pos, item) in frame.items() {
            let at = ts.pre_translate(px(pos.x.to_pt()), px(pos.y.to_pt()));
            match item {
                FrameItem::Group(g) => {
                    let t = g.transform;
                    let own = Transform::from_row(
                        px(t.sx.get()),
                        px(t.ky.get()),
                        px(t.kx.get()),
                        px(t.sy.get()),
                        px(t.tx.to_pt()),
                        px(t.ty.to_pt()),
                    );
                    self.frame(&g.frame, at.pre_concat(own));
                }
                FrameItem::Text(t) if self.origin.is_none() => {
                    let mut end = [tiny_skia::Point::from_xy(px(t.width().to_pt()), 0.0)];
                    at.map_points(&mut end);
                    self.origin = Some((end[0].x, end[0].y));
                }
                FrameItem::Text(t) => self.text(t, at),
                FrameItem::Shape(s, _) => self.shape(s, at),
                FrameItem::Image(..) | FrameItem::Link(..) | FrameItem::Tag(_) => {}
            }
        }
    }

    fn text(&mut self, t: &TextItem, ts: Transform) {
        let face = t.font.ttf();
        let k = px(t.size.to_pt() / t.font.units_per_em());
        let (mut x, mut y) = (0.0, 0.0);
        for g in &t.glyphs {
            self.missing |= g.id == 0;
            let dx = x + g.x_offset.at(t.size).to_pt();
            let dy = y + g.y_offset.at(t.size).to_pt();
            let mut b = Builder(PathBuilder::new());
            if face.outline_glyph(GlyphId(g.id), &mut b).is_some()
                && let Some(path) = b.0.finish()
            {
                let place = ts.pre_translate(px(dx), px(-dy)).pre_scale(k, -k);
                self.paths.extend(path.transform(place));
            }
            x += g.x_advance.at(t.size).to_pt();
            y += g.y_advance.at(t.size).to_pt();
        }
    }

    fn shape(&mut self, s: &Shape, ts: Transform) {
        let point = |p: &typst::layout::Point| (px(p.x.to_pt()), px(p.y.to_pt()));
        let mut b = PathBuilder::new();
        match &s.geometry {
            Geometry::Line(to) => {
                let (x, y) = point(to);
                if y == 0.0
                    && let Some(stroke) = &s.stroke
                    && ts.kx == 0.0
                    && ts.ky == 0.0
                {
                    // Fraction bars: a whole number of pixels, on pixel boundaries.
                    let thick = (px(stroke.thickness.to_pt()) * ts.sy).round().max(1.0);
                    let top = (ts.ty - thick / 2.0).round();
                    let (a, z) = (ts.tx, ts.tx + x * ts.sx);
                    if let Some(r) =
                        tiny_skia::Rect::from_ltrb(a.min(z), top, a.max(z), top + thick)
                    {
                        self.paths.push(PathBuilder::from_rect(r));
                    }
                    return;
                }
                b.move_to(0.0, 0.0);
                b.line_to(x, y);
            }
            Geometry::Rect(size) => {
                let (w, h) = (px(size.x.to_pt()), px(size.y.to_pt()));
                if let Some(r) = tiny_skia::Rect::from_xywh(0.0, 0.0, w, h) {
                    b.push_rect(r);
                }
            }
            Geometry::Curve(c) => {
                for item in &c.0 {
                    match item {
                        CurveItem::Move(p) => {
                            let (x, y) = point(p);
                            b.move_to(x, y);
                        }
                        CurveItem::Line(p) => {
                            let (x, y) = point(p);
                            b.line_to(x, y);
                        }
                        CurveItem::Cubic(p, q, r) => {
                            let ((a, b1), (c, d), (e, f)) = (point(p), point(q), point(r));
                            b.cubic_to(a, b1, c, d, e, f);
                        }
                        CurveItem::Close => b.close(),
                    }
                }
            }
        }
        let Some(path) = b.finish() else { return };
        if let Some(stroke) = &s.stroke {
            let stroke = Stroke {
                width: px(stroke.thickness.to_pt()),
                ..Stroke::default()
            };
            let line = path.stroke(&stroke, ts.sx.abs().max(0.1));
            self.paths.extend(line.and_then(|p| p.transform(ts)));
        }
        if s.fill.is_some() {
            self.paths.extend(path.transform(ts));
        }
    }
}

/// Glyph outlines into a path.
struct Builder(PathBuilder);

impl OutlineBuilder for Builder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.quad_to(x1, y1, x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.cubic_to(x1, y1, x2, y2, x, y);
    }

    fn close(&mut self) {
        self.0.close();
    }
}
