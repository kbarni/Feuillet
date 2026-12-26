//! Formulas on screen: drawn by `feuillet-math` in a thread of their own, kept as textures, and placed in
//! the text. Typing never waits for one: until a formula is drawn, its source (or the last drawing of the
//! one being edited) stands in for it.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use egui::text::{Galley, LayoutJob, TextFormat};
use egui::{
    Color32, ColorImage, Context, Painter, Pos2, Rect, Stroke, TextureHandle, TextureOptions, Vec2,
    pos2, vec2,
};
use feuillet_core::Pos;
use feuillet_core::inline::Token;
use feuillet_core::math::offset_in;
use feuillet_core::numbering::Target;
use feuillet_math::{Bitmap, ErrorKind, MathError, RenderError};

use super::cell_image::{CellPictures, Shown};
use super::layout::BlockText;
use super::parts::{Atom, Map, Part};
use super::pictures::Source;
use crate::i18n::{mark, tr};
use crate::theme::Tokens;

/// Drawings kept beyond those on the page.
const KEEP: usize = 256;
/// Layout recurses with the nesting of a formula.
const STACK: usize = 32 << 20;
/// Room above and below a display formula, and between a source and its preview, in points.
const GAP: f32 = 6.0;
/// Stands for a drawn formula in the text: two of these, the room between them set by letter spacing. A
/// line never breaks at one.
pub const PLACEHOLDER: &str = "\u{a0}\u{a0}";

/// What a drawing depends on.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    tex: String,
    display: bool,
    /// Font size in points and pixels per point, as bits.
    size: u32,
    scale: u32,
}

/// A drawn formula, white on nothing: painted in the colour of the text.
pub struct Drawn {
    texture: TextureHandle,
    /// In points.
    size: Vec2,
    baseline: f32,
    /// The font size it was drawn for.
    font: f32,
}

impl std::fmt::Debug for Drawn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Drawn({:?})", self.size)
    }
}

#[derive(Clone, Debug)]
pub enum State {
    /// Being drawn.
    Pending,
    Ready(Arc<Drawn>),
    Failed(RenderError),
}

impl State {
    fn same(&self, other: &State) -> bool {
        match (self, other) {
            (State::Pending, State::Pending) => true,
            (State::Ready(a), State::Ready(b)) => Arc::ptr_eq(a, b),
            (State::Failed(a), State::Failed(b)) => a == b,
            _ => false,
        }
    }
}

/// The work of the drawing thread.
#[derive(Default)]
struct Queue {
    jobs: Mutex<(VecDeque<Key>, bool)>,
    added: Condvar,
}

impl Queue {
    fn push(&self, key: Key, first: bool) {
        let mut jobs = self.jobs.lock().unwrap_or_else(PoisonError::into_inner);
        if first {
            jobs.0.push_front(key);
        } else {
            jobs.0.push_back(key);
        }
        self.added.notify_one();
    }

    /// Waits for the next job; `None` when there will be no more.
    fn next(&self) -> Option<Key> {
        let mut jobs = self.jobs.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if jobs.1 {
                return None;
            }
            if let Some(key) = jobs.0.pop_front() {
                return Some(key);
            }
            jobs = self
                .added
                .wait(jobs)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn close(&self) {
        self.jobs.lock().unwrap_or_else(PoisonError::into_inner).1 = true;
        self.added.notify_one();
    }
}

type Outcome = (Key, Result<Bitmap, RenderError>);

struct Worker {
    queue: Arc<Queue>,
    done: Receiver<Outcome>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.queue.close();
    }
}

fn work(queue: &Queue, done: &Sender<Outcome>, ctx: &Context) {
    while let Some(key) = queue.next() {
        let draw = || {
            let (size, scale) = (f32::from_bits(key.size), f32::from_bits(key.scale));
            feuillet_math::render(&key.tex, key.display, size, scale)
        };
        // A formula that breaks the typesetter is one that can't be drawn, not the end of the others.
        let result = catch_unwind(AssertUnwindSafe(draw))
            .unwrap_or_else(|_| Err(RenderError::Layout(String::new())));
        if done.send((key, result)).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

/// The formulas drawn so far, and the thread that draws them (started by the first one).
#[derive(Default)]
pub struct Formulas {
    known: RefCell<HashMap<Key, State>>,
    worker: RefCell<Option<Worker>>,
    /// Counts the drawings that arrived, so the layout knows when to run again.
    rev: Cell<u64>,
    /// The last good drawing of the formula being edited: its block, its start in it, the drawing.
    last_good: RefCell<Option<(Pos, Arc<Drawn>)>>,
}

impl std::fmt::Debug for Formulas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Formulas(rev {})", self.rev.get())
    }
}

impl Formulas {
    pub fn rev(&self) -> u64 {
        self.rev.get()
    }

    /// Whether every formula asked for is drawn or refused.
    pub fn settled(&self) -> bool {
        let known = self.known.borrow();
        !known.values().any(|s| matches!(s, State::Pending))
    }

    /// Takes in what the thread has drawn since the last frame.
    pub fn poll(&self, ctx: &Context) {
        let worker = self.worker.borrow();
        let Some(worker) = &*worker else { return };
        let mut known = self.known.borrow_mut();
        for (key, result) in worker.done.try_iter() {
            let state = match result {
                Ok(b) => State::Ready(Arc::new(upload(ctx, &key, &b))),
                Err(e) => State::Failed(e),
            };
            known.insert(key, state);
            self.rev.set(self.rev.get() + 1);
        }
        if known.len() > 2 * KEEP {
            let unused = |s: &State| match s {
                State::Ready(d) => Arc::strong_count(d) == 1,
                State::Failed(_) => true,
                State::Pending => false,
            };
            let mut excess = known.len() - KEEP;
            known.retain(|_, s| {
                let drop = excess > 0 && unused(s);
                excess -= usize::from(drop);
                !drop
            });
        }
    }

    fn key(ctx: &Context, tex: &str, display: bool, size: f32) -> Key {
        Key {
            tex: tex.to_owned(),
            display,
            size: size.to_bits(),
            scale: ctx.pixels_per_point().to_bits(),
        }
    }

    /// The state of a formula, asking for its drawing the first time. The one being edited (`first`) goes
    /// before those waiting.
    fn state(&self, ctx: &Context, key: &Key, first: bool) -> State {
        if let Some(s) = self.known.borrow().get(key) {
            return s.clone();
        }
        // Reading the formula takes microseconds: its errors don't wait.
        let state = match feuillet_math::translate(&key.tex) {
            Err(e) => State::Failed(RenderError::Math(e)),
            Ok(_) => {
                self.ask(ctx, key.clone(), first);
                State::Pending
            }
        };
        self.known.borrow_mut().insert(key.clone(), state.clone());
        state
    }

    fn ask(&self, ctx: &Context, key: Key, first: bool) {
        let mut worker = self.worker.borrow_mut();
        let worker = worker.get_or_insert_with(|| {
            let queue = Arc::new(Queue::default());
            let (send, done) = channel();
            let (jobs, ctx) = (Arc::clone(&queue), ctx.clone());
            let thread = std::thread::Builder::new()
                .name("formulas".to_owned())
                .stack_size(STACK);
            // Without a thread, formulas stay as their source.
            let _ = thread.spawn(move || work(&jobs, &send, &ctx));
            Worker { queue, done }
        });
        worker.queue.push(key, first);
    }

    /// A drawing of the same formula at another size or scale, while the right one is on its way.
    fn stand_in(&self, key: &Key) -> Option<Arc<Drawn>> {
        self.known.borrow().iter().find_map(|(k, s)| match s {
            State::Ready(d) if k.tex == key.tex && k.display == key.display => Some(Arc::clone(d)),
            _ => None,
        })
    }

    /// A formula to place in at most `room` points.
    pub fn look_up(
        &self,
        ctx: &Context,
        tex: &str,
        display: bool,
        size: f32,
        room: f32,
        first: bool,
    ) -> LookUp {
        let mut uses = Vec::new();
        let mut get = |size: f32| {
            let key = Self::key(ctx, tex, display, size);
            let state = self.state(ctx, &key, first);
            let drawn = match &state {
                State::Ready(d) => Some(Arc::clone(d)),
                State::Pending => self.stand_in(&key),
                State::Failed(_) => None,
            };
            uses.push((key, state.clone()));
            (state, drawn.map(|d| Fit::new(d, size, room)))
        };
        let (mut state, mut fit) = get(size);
        // Too wide: drawn again, smaller, so it stays sharp.
        if let (State::Ready(d), Some(_)) = (&state, &fit)
            && d.size.x > room
        {
            let smaller = (size * room / d.size.x * 4.0).floor() / 4.0;
            if smaller >= 4.0 {
                let (s, f) = get(smaller);
                if let (State::Ready(_), Some(f)) = (&s, f) {
                    (state, fit) = (s, Some(f));
                }
            }
        }
        LookUp { state, fit, uses }
    }

    /// Whether what a layout was made with still holds.
    fn holds(&self, uses: &[(Key, State)]) -> bool {
        let known = self.known.borrow();
        let same = |(k, s): &(Key, State)| known.get(k).is_some_and(|now| now.same(s));
        uses.iter().all(same)
    }

    /// Forgets the drawing kept for the formula being edited: the document is another one.
    pub fn forget_last(&self) {
        self.last_good.borrow_mut().take();
    }

    /// The drawing to preview for the formula being edited: its own, or the last good one.
    pub fn preview(&self, at: Pos, found: &LookUp) -> Option<Fit> {
        let mut last = self.last_good.borrow_mut();
        if let Some(fit) = &found.fit {
            *last = Some((at, Arc::clone(&fit.drawn)));
            return Some(fit.clone());
        }
        let (_, drawn) = last.as_ref().filter(|(p, _)| *p == at)?;
        let size = drawn.font;
        Some(Fit::new(Arc::clone(drawn), size, f32::INFINITY))
    }
}

/// What [`Formulas::look_up`] found.
pub struct LookUp {
    pub state: State,
    pub fit: Option<Fit>,
    uses: Vec<(Key, State)>,
}

/// A drawing at the size it takes on the page.
#[derive(Clone, Debug)]
pub struct Fit {
    drawn: Arc<Drawn>,
    pub size: Vec2,
    baseline: f32,
}

impl Fit {
    fn new(drawn: Arc<Drawn>, font: f32, room: f32) -> Self {
        let k = (font / drawn.font).min(room.max(1.0) / drawn.size.x);
        // Untouched at its own size: any factor would blur it.
        let k = if (k - 1.0).abs() < 0.001 { 1.0 } else { k };
        Fit {
            size: drawn.size * k,
            baseline: drawn.baseline * k,
            drawn,
        }
    }

    /// Paints it with its top left corner at `at`, on whole pixels.
    pub fn paint(&self, painter: &Painter, at: Pos2, color: Color32) {
        let ppp = painter.ctx().pixels_per_point();
        let at = pos2((at.x * ppp).round() / ppp, (at.y * ppp).round() / ppp);
        painter.image(
            self.drawn.texture.id(),
            Rect::from_min_size(at, self.size),
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            color,
        );
    }
}

fn upload(ctx: &Context, key: &Key, b: &Bitmap) -> Drawn {
    let scale = f32::from_bits(key.scale);
    let pixels = b
        .alpha
        .iter()
        .map(|a| Color32::from_rgba_premultiplied(*a, *a, *a, *a))
        .collect();
    let image = ColorImage::new([b.width, b.height], pixels);
    Drawn {
        texture: ctx.load_texture("formula", image, TextureOptions::LINEAR),
        size: vec2(b.width as f32, b.height as f32) / scale,
        baseline: b.baseline as f32 / scale,
        font: f32::from_bits(key.size),
    }
}

/// A formula error in words.
pub fn message(e: &RenderError) -> String {
    let with = |text: &'static str, what: &str| format!("{} {what}", tr(text));
    match e {
        RenderError::TooLarge => tr("The formula is too large").to_owned(),
        RenderError::Layout(_) => tr("The formula can't be drawn").to_owned(),
        RenderError::Math(MathError { kind, .. }) => match kind {
            ErrorKind::UnknownCommand(c) => with(mark("Unknown command:"), c),
            ErrorKind::UnknownEnvironment(e) => with(mark("Unknown environment:"), e),
            ErrorKind::Macro => tr("Macros aren't supported").to_owned(),
            ErrorKind::MissingArgument(c) => with(mark("Nothing after"), c),
            ErrorKind::UnclosedGroup => tr("This bracket is never closed").to_owned(),
            ErrorKind::UnexpectedClose => tr("This } closes nothing").to_owned(),
            ErrorKind::UnclosedEnvironment(e) => with(mark("Missing:"), &format!("\\end{{{e}}}")),
            ErrorKind::UnexpectedEnd(e) => with(mark("Ends nothing:"), &format!("\\end{{{e}}}")),
            ErrorKind::MissingDelimiter(c) => with(mark("No delimiter after"), c),
            ErrorKind::UnmatchedLeft => tr("\\left without \\right").to_owned(),
            ErrorKind::UnmatchedRight => tr("\\right without \\left").to_owned(),
            ErrorKind::DoubleSuperscript => tr("Two superscripts in a row").to_owned(),
            ErrorKind::DoubleSubscript => tr("Two subscripts in a row").to_owned(),
            ErrorKind::UnexpectedChar(c) => with(mark("Can't be used here:"), &c.to_string()),
            ErrorKind::TooComplex => tr("Too long, or nested too deep").to_owned(),
        },
    }
}

/// Whether the error of a formula is only that the caret, `caret` chars into it, hasn't got to the end of
/// what is being typed: a command half written, or one still without its argument.
pub fn unfinished(tex: &str, caret: usize) -> bool {
    match feuillet_math::translate(tex) {
        Ok(_) => false,
        Err(MathError { kind, range }) => match kind {
            ErrorKind::UnknownCommand(_) => range.end == caret,
            ErrorKind::MissingArgument(_) | ErrorKind::MissingDelimiter(_) => {
                let between = tex.chars().skip(range.end);
                caret >= range.end && between.take(caret - range.end).all(char::is_whitespace)
            }
            _ => false,
        },
    }
}

/// The chars of a formula to underline for its error, at least one when there are any.
fn fault(tex: &str) -> Option<Range<usize>> {
    let r = feuillet_math::translate(tex).err()?.range;
    let len = tex.chars().count();
    if r.is_empty() {
        return (len > 0).then(|| r.start.min(len - 1)..r.start.min(len - 1) + 1);
    }
    Some(r)
}

// ---- in the layout ---------------------------------------------------------------------------------

/// The formulas of a part of a block, with what else is drawn with them.
#[derive(Clone, Debug, Default)]
pub struct MathPart {
    /// Drawings, with their corner relative to the galley's.
    pub shown: Vec<(Vec2, Fit, Color32)>,
    /// Text that isn't in the document: a number, an error, a hint.
    pub notes: Vec<(Vec2, Arc<Galley>)>,
    /// The LaTeX of each drawing in the text, for assistive technology.
    pub sources: Vec<String>,
    /// What this was made with.
    uses: Vec<(Key, State)>,
    /// A display formula shown drawn, not as its source.
    pub drawn: bool,
}

impl MathPart {
    /// Whether nothing it was made with has changed.
    pub fn is_current(&self, formulas: &Formulas) -> bool {
        formulas.holds(&self.uses)
    }
}

/// The drawings to place in a galley being laid out: the galley char each starts at.
#[derive(Default)]
pub struct Inline {
    fits: Vec<(usize, String, Fit, Color32)>,
    uses: Vec<(Key, State)>,
    /// Pictures of a table cell, and what their sizes were.
    pub pictures: Vec<(usize, Shown)>,
    pub picture_uses: Vec<(Source, Option<Vec2>)>,
}

impl Inline {
    /// The same drawings after `lead` more chars.
    pub fn after(mut self, lead: usize) -> Self {
        for f in &mut self.fits {
            f.0 += lead;
        }
        for p in &mut self.pictures {
            p.0 += lead;
        }
        self
    }
}

impl BlockText<'_> {
    /// Adds an inline formula to the job, as the room for its drawing or, without one, as its source.
    /// Returns how many chars it takes.
    pub fn push_formula(
        &self,
        job: &mut LayoutJob,
        at: usize,
        (tex, display): (&str, bool),
        format: TextFormat,
        room: f32,
        inline: &mut Inline,
    ) -> usize {
        let (size, format_color) = (format.font_id.size, format.color);
        let found = self
            .formulas
            .look_up(self.ctx, tex, display, size, room - 1.0, false);
        inline.uses.extend(found.uses);
        let Some(fit) = found.fit else {
            let mut format = TextFormat {
                italics: true,
                ..format
            };
            if let State::Failed(_) = &found.state {
                format.underline = Stroke::new(1.0, self.tokens.error);
            }
            job.append(tex, 0.0, format);
            return tex.chars().count();
        };
        let font = format.font_id.clone();
        let blank = self.ctx.fonts_mut(|f| f.glyph_width(&font, '\u{a0}'));
        let format = TextFormat {
            underline: Stroke::NONE,
            strikethrough: Stroke::NONE,
            ..format
        };
        let spread = TextFormat {
            extra_letter_spacing: fit.size.x - 2.0 * blank,
            ..format.clone()
        };
        job.append("\u{a0}", 0.0, format);
        job.append("\u{a0}", 0.0, spread);
        let color = format_color;
        inline.fits.push((at, tex.to_owned(), fit, color));
        PLACEHOLDER.chars().count()
    }

    /// The chars to underline in the source being edited, in the block's text.
    pub fn fault(&self) -> Option<Range<usize>> {
        let start = self.active?;
        if self.quiet {
            return None;
        }
        let b = self.block;
        if matches!(b.kind, feuillet_core::BlockKind::Math { .. }) {
            return fault(&b.text);
        }
        let found = feuillet_core::inline::tokens(b)
            .into_iter()
            .find(|f| f.start == start)?;
        let Token::Math { tex, .. } = &found.token else {
            return None;
        };
        let r = fault(tex)?;
        let from = start + offset_in(&b.text, found.start, found.end);
        Some(from + r.start..from + r.end)
    }

    /// A display formula: drawn, centred, with its number; or its source, with a preview under it and
    /// what is wrong with it.
    pub fn display_formula(&self, width: f32) -> (Vec<Part>, f32) {
        let b = self.block;
        let len = b.char_len();
        let size = self.tokens.body_size;
        let note = |text: String, color: Color32, size: f32, width: f32| {
            let font = egui::FontId::new(size, egui::FontFamily::Proportional);
            self.ctx
                .fonts_mut(|f| f.layout(text, font, color, width.max(20.0)))
        };
        if b.text.trim().is_empty() {
            let mut part = self.part(0, len, width, vec2(0.0, 0.0));
            if self.preedit.is_none() {
                let hint = note(
                    tr("Formula, in LaTeX").to_owned(),
                    self.tokens.muted,
                    size * self.tokens.mono_scale,
                    width,
                );
                let y = (part.galley.size().y - hint.size().y) / 2.0;
                part.math.notes.push((vec2(0.0, y), hint));
            }
            let height = part.galley.size().y;
            return (vec![part], height);
        }
        let number = self.number().map(|n| {
            let g = note(n, self.tokens.text, size, width);
            let w = g.size().x;
            (g, w)
        });
        // As much room on the left as the number takes on the right: the formula stays centred.
        let side = number.as_ref().map_or(0.0, |(_, w)| w + 2.0 * GAP);
        let room = (width - 2.0 * side).max(40.0);
        let active = self.active.is_some() || self.preedit.is_some();
        let found = self
            .formulas
            .look_up(self.ctx, &b.text, true, size, room, active);

        if let (false, Some(fit)) = (active, &found.fit) {
            let left = ((width - fit.size.x) / 2.0).max(0.0);
            let (job, map) = self.formula_room(fit, len);
            let galley = self.ctx.fonts_mut(|f| f.layout_job(job));
            let mut part = Part::new(0, len, vec2(left, GAP), galley, map);
            let inline = Inline {
                fits: vec![(0, b.text.clone(), fit.clone(), self.tokens.text)],
                uses: found.uses,
                ..Inline::default()
            };
            place(&mut part, inline);
            part.math.drawn = true;
            let height = part.galley.size().y + 2.0 * GAP;
            part.area = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, height));
            if let (Some((g, w)), Some((at, fit, _))) = (number, part.math.shown.first()) {
                // Its middle at the height of the formula's axis, about a quarter of an em up.
                let y = at.y + fit.baseline - size * 0.27 - g.size().y / 2.0;
                part.math.notes.push((vec2(width - left - w, y), g));
            }
            return (vec![part], height);
        }

        let mut part = self.part(0, len, width, vec2(0.0, 0.0));
        let mut y = part.galley.size().y;
        let mut below = |part: &mut Part, height: f32| {
            let at = y + GAP;
            y = at + height;
            part.area.max.y = y;
            at
        };
        if active && let Some(fit) = self.formulas.preview(Pos::new(b.id, 0), &found) {
            let k = (width / fit.size.x).min(1.0);
            let fit = Fit {
                size: fit.size * k,
                baseline: fit.baseline * k,
                ..fit
            };
            let at = vec2((width - fit.size.x) / 2.0, below(&mut part, fit.size.y));
            part.math.shown.push((at, fit, self.tokens.text));
        }
        if let State::Failed(e) = &found.state
            && !self.quiet
        {
            let g = note(message(e), self.tokens.error, size * 0.85, width);
            let at = vec2(0.0, below(&mut part, g.size().y));
            part.math.notes.push((at, g));
        }
        part.math.uses = found.uses;
        part.area.max.x = width;
        (vec![part], y)
    }

    fn formula_room(&self, fit: &Fit, len: usize) -> (LayoutJob, Map) {
        let mut job = LayoutJob::default();
        let format = self
            .tokens
            .format(&feuillet_core::BlockKind::Paragraph, &[]);
        let font = format.font_id.clone();
        let blank = self.ctx.fonts_mut(|f| f.glyph_width(&font, '\u{a0}'));
        let spread = TextFormat {
            extra_letter_spacing: fit.size.x - 2.0 * blank,
            ..format.clone()
        };
        job.append("\u{a0}", 0.0, format);
        job.append("\u{a0}", 0.0, spread);
        job.wrap.max_width = f32::INFINITY;
        let atom = Atom {
            start: 0,
            end: len,
            at: 0,
            shown: PLACEHOLDER.chars().count(),
            token: Token::Math {
                tex: self.block.text.clone(),
                display: true,
            },
        };
        (job, Map::new(0, vec![atom]))
    }

    /// What numbers a display formula: its `\tag`, or its place among those with a label.
    fn number(&self) -> Option<String> {
        let tag = feuillet_math::translate(&self.block.text)
            .ok()
            .and_then(|t| t.tag);
        let label = feuillet_core::numbering::label_of(self.block)?;
        tag.or_else(|| match self.numbers.target(&label) {
            Some(Target::Equation(n)) => Some(format!("({n})")),
            _ => None,
        })
    }
}

/// Puts the drawings of a part on the baseline of their line, moving the lines apart where one is taller
/// than its line.
pub fn place(part: &mut Part, inline: Inline) {
    part.math.uses = inline.uses;
    part.pictures = CellPictures::new(inline.picture_uses);
    if inline.fits.is_empty() && inline.pictures.is_empty() {
        return;
    }
    let galley = Arc::make_mut(&mut part.galley);
    let mut first = 0;
    let mut moved = 0.0;
    for row in &mut galley.rows {
        let end = first + row.char_count_including_newline().0;
        let here: Vec<_> = inline
            .fits
            .iter()
            .filter(|(at, ..)| (first..end).contains(at))
            .filter_map(|(at, tex, fit, color)| {
                let g = row.glyphs.get(at - first)?;
                Some((g.pos, tex, fit, *color))
            })
            .collect();
        // Pictures stand on the line.
        let standing: Vec<_> = inline
            .pictures
            .iter()
            .filter(|(at, _)| (first..end).contains(at))
            .filter_map(|(at, s)| Some((row.glyphs.get(at - first)?.pos, s)))
            .collect();
        let above = here.iter().map(|(p, _, f, _)| f.baseline - p.y);
        let above = above.chain(standing.iter().map(|(p, s)| s.rect.height() - p.y));
        let above = above.fold(0.0, f32::max);
        let height = row.size.y;
        let below = here
            .iter()
            .map(|(p, _, f, _)| p.y + f.size.y - f.baseline - height);
        let below = below.fold(0.0, f32::max);
        moved += above;
        row.pos.y += moved;
        for (p, tex, fit, color) in here {
            let corner = row.pos + p.to_vec2() - vec2(0.0, fit.baseline);
            part.math.shown.push((corner.to_vec2(), fit.clone(), color));
            part.math.sources.push(tex.clone());
        }
        for (p, s) in standing {
            let corner = row.pos + p.to_vec2() - vec2(0.0, s.rect.height());
            part.pictures.shown.push(Shown {
                rect: s.rect.translate(corner.to_vec2()),
                ..s.clone()
            });
        }
        moved += below;
        first = end;
    }
    galley.rect.max.y += moved;
    galley.mesh_bounds.max.y += moved;
    part.area.max.y += moved;
}

/// Paints the formulas of a part, whose galley is at `at`.
/// Draws a part's formulas; all in the colour `aside` when there is one.
pub fn paint(painter: &Painter, at: Pos2, part: &Part, aside: Option<Color32>, tokens: &Tokens) {
    for (corner, fit, color) in &part.math.shown {
        fit.paint(painter, at + *corner, aside.unwrap_or(*color));
    }
    for (corner, galley) in &part.math.notes {
        painter.galley(at + *corner, Arc::clone(galley), tokens.text);
    }
}
