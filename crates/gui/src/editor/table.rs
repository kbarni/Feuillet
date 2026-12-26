//! Tables in the editor: cells laid out in columns fitted to their content, the grid and the caption, the
//! table menu (a button beside the table, or the "Table options" command), and the nodes a screen reader
//! goes through. Changes to the grid are `feuillet_core::TableAction` commands.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use egui::{
    Align as HAlign, Area, Frame, Id, Key, Order, Pos2, Rect, Response, RichText, Role, Sense,
    Stroke, TextEdit, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use feuillet_core::inline::Token;
use feuillet_core::numbering::Target;
use feuillet_core::table_edit::LABEL_PREFIX;
use feuillet_core::{
    Align, Area as Cells, Block, BlockId, BlockKind, CaptionError, Mark, Pos, Span, Table,
    TableAction, spans, table,
};

use super::EditorView;
use super::cell_image::Room;
use super::layout::{BlockText, Placed, look, shown};
use super::parts::{self, Part};
use crate::commands::{Command, EguiCommand as _};
use crate::i18n::{mark, tr};
use crate::theme::Tokens;

/// Side of the table button, and its gap to the table.
const BUTTON: f32 = 22.0;
const BUTTON_GAP: f32 = 6.0;

// ---- layout -------------------------------------------------------------------------------------------

/// What a table's layout holds besides its cells, which are the block's [`Part`]s in reading order.
#[derive(Clone, Debug)]
pub struct TableLayout {
    /// Column and row edges, relative to the block's corner: one more than there are columns and rows.
    xs: Vec<f32>,
    ys: Vec<f32>,
    /// The place of each cell, in the order of the parts.
    places: Vec<Cells>,
    header: usize,
    /// The caption above the grid; its offsets are its own, not the block's.
    caption: Option<Part>,
    /// The references in the caption and the table's own number, as shown.
    pub refs: Vec<(Token, String)>,
    /// Cells by content, to lay out only the ones that changed.
    cells: HashMap<CellKey, CellText>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct CellKey {
    text: String,
    marks: Vec<Span>,
    header: bool,
    align: Align,
    active: Option<usize>,
    preedit: Option<(usize, String)>,
    /// The size of its text, as bits.
    size: u32,
    /// The room for its pictures, as bits, when it may have some.
    pictures: Option<(u32, u32)>,
}

/// A cell's text on as few lines as it can be, and wrapped when its column is narrower.
#[derive(Clone, Debug)]
struct CellText {
    natural: Part,
    wrapped: Option<(u32, Part)>,
    /// The width of the text, and of its longest word.
    max: f32,
    min: f32,
    /// The width of its longest number, which stays on one line as long as the page allows.
    number: f32,
}

/// What a column needs: for its longest number, for its longest word, and for each cell on one line.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Needs {
    number: f32,
    word: f32,
    line: f32,
}

impl Needs {
    fn grow(&mut self, other: &Needs) {
        self.number = self.number.max(other.number);
        self.word = self.word.max(other.word);
        self.line = self.line.max(other.line);
    }
}

/// The sizes of the text and of the room around it, relative to the theme's, tried in turn until every
/// column holds its longest word.
const SIZES: [(f32, f32); 4] = [(1.0, 1.0), (1.0, 0.6), (0.9, 0.6), (0.8, 0.5)];

/// A word longer than this many times the text's size, such as an address, is broken rather than making
/// the whole table smaller.
const LONG_WORD: f32 = 9.0;

/// A cell with where it starts in the block.
type PlacedCell = (usize, CellKey, CellText);

impl CellText {
    /// Whether the formulas in it are drawn as they were when it was laid out,
    /// and its pictures are as large.
    fn is_current(&self, text: &BlockText<'_>) -> bool {
        let wrapped = self.wrapped.iter().map(|(_, p)| p);
        let mut parts = std::iter::once(&self.natural).chain(wrapped);
        parts.all(|p| p.math.is_current(text.formulas) && p.pictures.is_current(text.pictures))
    }
}

impl TableLayout {
    /// The caption line.
    pub fn caption(&self) -> Option<&Part> {
        self.caption.as_ref()
    }

    fn cols(&self) -> usize {
        self.xs.len() - 1
    }

    fn rows(&self) -> usize {
        self.ys.len() - 1
    }

    /// The grid's place, below the caption, relative to the block's corner.
    fn grid(&self) -> Rect {
        let end = |v: &[f32]| v.last().copied().unwrap_or(0.0);
        let top = self.ys.first().copied().unwrap_or(0.0);
        Rect::from_min_max(pos2(0.0, top), pos2(end(&self.xs), end(&self.ys)))
    }
}

/// Lays out a table in `width`. `old` is its last layout, for the cells that haven't changed.
pub fn table_parts(
    text: &BlockText<'_>,
    t: &Table,
    width: f32,
    old: Option<TableLayout>,
) -> (Vec<Part>, f32, TableLayout) {
    let old = old.map(|o| o.cells).unwrap_or_default();
    let mut cells: HashMap<CellKey, CellText> = HashMap::new();
    let grid = table::grid(&text.block.text);
    let places = t.places(&grid);
    let cols = places.iter().flatten().map(Cells::right).max().unwrap_or(1);
    let align = |c: usize| t.aligns.get(c).copied().unwrap_or_default();

    // Every column can hold a picture and the table still fits the page.
    let room_of = |pad: f32| Room {
        text: width,
        cell: (width / cols as f32 - 2.0 * pad).floor().max(8.0),
    };

    let mut tokens = text.tokens.clone();
    let mut placed = Vec::new();
    let mut needs = Vec::new();
    for (size, room) in SIZES {
        tokens.body_size = text.tokens.body_size * size;
        tokens.cell_pad = (text.tokens.cell_pad * room).round();
        let text = BlockText {
            tokens: &tokens,
            picture_room: Some(room_of(tokens.cell_pad)),
            ..*text
        };
        (placed, needs) = measure(&text, t, (&grid, &places), cols, &old, &mut cells);
        let long = LONG_WORD * tokens.body_size;
        let least = needs.iter().map(|n| n.word.min(long.max(n.number)).ceil());
        if least.sum::<f32>() <= width {
            break;
        }
    }
    // The caption is as in the other tables.
    let (caption, refs) = caption(text, t, width, 0.0);
    let text = &BlockText {
        tokens: &tokens,
        picture_room: Some(room_of(tokens.cell_pad)),
        ..*text
    };
    let pad = tokens.cell_pad;
    let widths = fit(&needs, width, tokens.table_min_col);
    let mut xs = vec![0.0];
    for w in &widths {
        xs.push(xs[xs.len() - 1] + w);
    }

    let mut parts = Vec::with_capacity(grid.len() * cols);
    // The caption stands above the grid, as in exports.
    let top = caption.as_ref().map_or(0.0, |c| c.area.bottom() + pad);
    let mut ys = vec![top; grid.len() + 1];
    let places: Vec<Cells> = places.into_iter().flatten().collect();
    let mut placed = placed.into_iter().flatten().zip(&places).peekable();
    for r in 0..grid.len() {
        while let Some(((start, key, laid), place)) = placed.next_if(|(_, a)| a.row == r) {
            let (left, right) = (xs[place.col], xs[place.right()]);
            let inner = right - left - 2.0 * pad;
            let mut part = if laid.max <= inner + 0.5 {
                laid.natural
            } else {
                match laid.wrapped {
                    Some((w, p)) if w == inner.to_bits() => p,
                    _ => {
                        let p = cell_part(text, &key, inner);
                        if let Some(l) = cells.get_mut(&key) {
                            l.wrapped = Some((inner.to_bits(), p.clone()));
                        }
                        p
                    }
                }
            };
            let x = match align(place.col) {
                Align::None | Align::Left => left + pad,
                Align::Center => (left + right) / 2.0,
                Align::Right => right - pad,
            };
            part.shift(start);
            part.at = vec2(x.round(), pad);
            parts.push(part);
        }
    }
    // Each row is as high as the cells that end in it need.
    for r in 0..grid.len() {
        let ends = parts
            .iter()
            .zip(&places)
            .filter(|(_, a)| a.bottom() == r + 1);
        let bottoms = ends.map(|(p, a)| ys[a.row] + p.galley.size().y + 2.0 * pad);
        ys[r + 1] = bottoms.fold(ys[r], f32::max);
    }
    for (p, a) in parts.iter_mut().zip(&places) {
        p.at.y += ys[a.row];
        p.area = Rect::from_min_max(
            pos2(xs[a.col], ys[a.row]),
            pos2(xs[a.right()], ys[a.bottom()]),
        );
    }

    // Some air before the next block, which the grid lines would touch otherwise.
    let height = ys[ys.len() - 1] + pad;
    let layout = TableLayout {
        xs,
        ys,
        places,
        header: t.header_rows().min(grid.len()),
        caption,
        refs,
        cells,
    };
    (parts, height, layout)
}

/// Every cell on one line, to see what its column needs. Those laid out are kept in `cells`.
fn measure(
    text: &BlockText<'_>,
    t: &Table,
    (grid, places): (&[Vec<Range<usize>>], &[Vec<Cells>]),
    cols: usize,
    old: &HashMap<CellKey, CellText>,
    cells: &mut HashMap<CellKey, CellText>,
) -> (Vec<Vec<PlacedCell>>, Vec<Needs>) {
    let block = text.block;
    let chars: Vec<char> = block.text.chars().collect();
    let around = 2.0 * text.tokens.cell_pad;
    let mut placed = Vec::with_capacity(grid.len());
    let mut needs = vec![Needs::default(); cols];
    let mut next_span = 0;
    let header = t.header_rows();
    let mut wide: Vec<(Cells, Needs)> = Vec::new();
    for (row, places) in grid.iter().zip(places) {
        let mut line = Vec::with_capacity(row.len());
        for (cell, place) in row.iter().zip(places) {
            // Marks are sorted and stay in their cell.
            let from = next_span;
            while block
                .spans
                .get(next_span)
                .is_some_and(|s| s.start < cell.end)
            {
                next_span += 1;
            }
            let inside = |p: usize| (cell.start..=cell.end).contains(&p);
            let key = CellKey {
                text: chars[cell.clone()].iter().collect(),
                marks: spans::extract(&block.spans[from..next_span], cell.start, cell.end),
                header: place.row < header,
                align: t.aligns.get(place.col).copied().unwrap_or_default(),
                active: text.active.filter(|a| inside(*a)).map(|a| a - cell.start),
                preedit: text
                    .preedit
                    .filter(|(p, _)| inside(*p))
                    .map(|(p, s)| (p - cell.start, s.to_owned())),
                size: text.tokens.body_size.to_bits(),
                pictures: None,
            };
            let key = CellKey {
                pictures: text
                    .picture_room
                    .filter(|_| key.text.contains("!["))
                    .map(|r| (r.text.to_bits(), r.cell.to_bits())),
                ..key
            };
            let current = |l: &&CellText| l.is_current(text);
            let laid = match cells.get(&key).or_else(|| old.get(&key)).filter(current) {
                Some(l) => l.clone(),
                None => natural(text, &key),
            };
            let need = Needs {
                number: laid.number + around,
                word: laid.min + around,
                line: laid.max + around,
            };
            if place.cols == 1 {
                needs[place.col].grow(&need);
            } else {
                wide.push((*place, need));
            }
            // A number shown in the cell can change without the cell: those are laid out each time.
            // The one being edited depends on what is wrong in its formula.
            let keep = key.active.is_none()
                && !laid.natural.map.atoms().iter().any(|a| numbered(&a.token));
            if keep {
                cells.insert(key.clone(), laid.clone());
            }
            line.push((cell.start, key, laid));
        }
        placed.push(line);
    }
    // What the columns under a wide cell lack is shared between them.
    wide.sort_by_key(|(a, _)| a.cols);
    for (a, need) in wide {
        let columns = &mut needs[a.col..a.right()];
        let share = |need: f32, of: fn(&Needs) -> f32| {
            let have: f32 = columns.iter().map(of).sum();
            (need - have).max(0.0) / a.cols as f32
        };
        let more = Needs {
            number: share(need.number, |n| n.number),
            word: share(need.word, |n| n.word),
            line: share(need.line, |n| n.line),
        };
        for n in columns {
            n.number += more.number;
            n.word += more.word;
            n.line += more.line;
        }
    }
    (placed, needs)
}

fn numbered(t: &Token) -> bool {
    matches!(
        t,
        Token::Ref { .. } | Token::Footnote { .. } | Token::Wiki(_) | Token::Cite { .. }
    )
}

/// Lays out one cell in `width`, with offsets from its own start.
fn cell_part(text: &BlockText<'_>, key: &CellKey, width: f32) -> Part {
    let len = key.text.chars().count();
    let mut marks = key.marks.clone();
    if key.header {
        marks.push(Span::new(0, len, Mark::Bold));
        spans::normalize(&mut marks);
    }
    let block = Block {
        id: text.block.id,
        kind: BlockKind::Paragraph,
        text: key.text.clone(),
        spans: marks,
        indent: 0,
        depth: 0,
        rev: 0,
    };
    let cell = BlockText {
        block: &block,
        preedit: key.preedit.as_ref().map(|(p, s)| (*p, s.as_str())),
        active: key.active,
        ..*text
    };
    let align = match key.align {
        Align::None | Align::Left => HAlign::LEFT,
        Align::Center => HAlign::Center,
        Align::Right => HAlign::RIGHT,
    };
    cell.part_aligned(0, len, width, Vec2::ZERO, align)
}

fn natural(text: &BlockText<'_>, key: &CellKey) -> CellText {
    let part = cell_part(text, key, f32::INFINITY);
    let (mut max, mut min, mut number) = (0.0_f32, 0.0_f32, 0.0_f32);
    for row in &part.galley.rows {
        let Some(first) = row.glyphs.first().map(|g| g.pos.x) else {
            continue;
        };
        for word in row.glyphs.split(|g| g.chr.is_whitespace()) {
            let (Some(a), Some(z)) = (word.first(), word.last()) else {
                continue;
            };
            let wide = z.pos.x + z.advance_width - a.pos.x;
            min = min.max(wide);
            if table::is_number(word.iter().map(|g| g.chr)) {
                number = number.max(wide);
            }
        }
        let end = row.glyphs.last().map(|g| g.pos.x + g.advance_width);
        max = max.max(end.unwrap_or(first) - first);
    }
    // A formula doesn't break, and a picture isn't made smaller while there is room.
    for (_, fit, _) in &part.math.shown {
        min = min.max(fit.size.x);
    }
    for s in &part.pictures.shown {
        min = min.max(s.rect.width());
    }
    CellText {
        natural: part,
        wrapped: None,
        max,
        min,
        number,
    }
}

/// Column widths from what each one needs: all the way to one line for each cell when the page has room,
/// otherwise sharing what is left once every column holds its longest word.
fn fit(needs: &[Needs], width: f32, least: f32) -> Vec<f32> {
    let columns: Vec<(f32, f32)> = needs
        .iter()
        .map(|n| (n.word.ceil().max(least), n.line.ceil().max(least)))
        .collect();
    let lo: f32 = columns.iter().map(|c| c.0).sum();
    let hi: f32 = columns.iter().map(|c| c.1).sum();
    if hi <= width {
        return columns.iter().map(|c| c.1).collect();
    }
    if lo <= width {
        let share = (width - lo) / (hi - lo);
        return columns
            .iter()
            .map(|(a, b)| (a + (b - a) * share).floor())
            .collect();
    }
    if least > 0.0 {
        return fit(needs, width, 0.0);
    }
    // Words are broken, in the widest columns first, but no number unless there are too many of them.
    let numbers: f32 = needs.iter().map(|n| n.number.ceil()).sum();
    let floor = |n: &Needs| {
        if numbers <= width {
            n.number.ceil()
        } else {
            0.0
        }
    };
    let at = |most: f32| -> Vec<f32> {
        let one = |n: &Needs| n.word.ceil().min(most.max(floor(n))).floor();
        needs.iter().map(one).collect()
    };
    let (mut fits, mut over) = (0.0, width);
    while over - fits > 0.5 {
        let middle = (fits + over) / 2.0;
        if at(middle).iter().sum::<f32>() <= width {
            fits = middle;
        } else {
            over = middle;
        }
    }
    at(fits)
}

/// The caption line: "Table 2 — text", the number only with a label. `y` is its top.
fn caption(
    text: &BlockText<'_>,
    t: &Table,
    width: f32,
    y: f32,
) -> (Option<Part>, Vec<(Token, String)>) {
    let mut refs = Vec::new();
    let mut line = String::new();
    if let Some(label) = &t.attrs.id {
        let token = Token::Ref {
            label: label.clone(),
        };
        let number = shown(&token, text.numbers);
        if let Some(Target::Table(_)) = text.numbers.target(label) {
            line.push_str(&number);
        }
        refs.push((token, number));
    }
    let mut marks = vec![Span::new(0, line.chars().count(), Mark::Bold)];
    if !t.caption.is_empty() {
        if !line.is_empty() {
            line.push_str(" — ");
        }
        let doc = feuillet_md::read(&t.caption);
        match doc.blocks() {
            [b] if b.kind == BlockKind::Paragraph => {
                let n = line.chars().count();
                let shift = |s: &Span| Span::new(s.start + n, s.end + n, s.mark.clone());
                marks.extend(b.spans.iter().map(shift));
                line.push_str(&b.text);
            }
            _ => line.push_str(&t.caption),
        }
    }
    if line.is_empty() {
        return (None, refs);
    }
    spans::normalize(&mut marks);
    let block = Block {
        id: text.block.id,
        // Captions look alike under a picture and under a table.
        kind: BlockKind::Image {
            url: String::new(),
            attrs: Default::default(),
        },
        text: line,
        spans: marks,
        indent: 0,
        depth: 0,
        rev: 0,
    };
    let caption = BlockText {
        block: &block,
        preedit: None,
        active: None,
        ..*text
    };
    let part = caption.part(0, block.char_len(), width, vec2(0.0, y));
    let shown_refs = part.map.atoms().iter().filter(|a| numbered(&a.token));
    refs.extend(shown_refs.map(|a| (a.token.clone(), look(&a.token, text.numbers, text.targets))));
    (Some(part), refs)
}

// ---- painting -----------------------------------------------------------------------------------------

/// Paints what goes under a table's text and selection: the header's background.
pub fn paint_back(painter: &egui::Painter, t: &TableLayout, at: Pos2, tokens: &Tokens) {
    let head = Rect::from_min_max(t.grid().min, pos2(t.grid().right(), t.ys[t.header]));
    painter.rect_filled(head.translate(at.to_vec2()), 0.0, tokens.table_head);
}

/// Paints the grid lines and the caption.
pub fn paint_front(painter: &egui::Painter, t: &TableLayout, at: Pos2, tokens: &Tokens) {
    let stroke = Stroke::new(1.0, tokens.table_line);
    let grid = t.grid().translate(at.to_vec2());
    let merged: Vec<&Cells> = t.places.iter().filter(|a| a.is_merged()).collect();
    for (c, x) in t.xs.iter().enumerate() {
        // Not through the merged cells.
        let through = merged.iter().filter(|a| a.col < c && c < a.right());
        for (from, to) in around(through.map(|a| (a.row, a.bottom())), t.rows()) {
            let y = (at.y + t.ys[from])..=(at.y + t.ys[to]);
            painter.vline(at.x + x, y, stroke);
        }
    }
    let clip = painter.clip_rect();
    for (r, y) in t.ys.iter().map(|y| at.y + y).enumerate() {
        if !clip.y_range().contains(y) {
            continue;
        }
        let through = merged.iter().filter(|a| a.row < r && r < a.bottom());
        for (from, to) in around(through.map(|a| (a.col, a.right())), t.cols()) {
            let x = (grid.left() + t.xs[from])..=(grid.left() + t.xs[to]);
            painter.hline(x, y, stroke);
        }
    }
    if let Some(c) = &t.caption {
        painter.galley(at + c.at, Arc::clone(&c.galley), tokens.muted);
        super::math::paint(painter, at + c.at, c, None, tokens);
    }
}

/// What is left of `0..end` around the `holes`, which are in order and apart.
fn around(holes: impl Iterator<Item = (usize, usize)>, end: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut from = 0;
    for (a, b) in holes.chain([(end, end)]) {
        if from < a {
            out.push((from, a));
        }
        from = b;
    }
    out
}

/// The area to paint for the selection `from..to` of the block in cell `p`: the whole cell when the
/// selection goes on past it, and its selected text otherwise.
pub fn cell_selection(p: &Part, from: usize, to: usize, more: bool) -> Vec<Rect> {
    let whole = from <= p.start && p.end <= to && (more || from < p.start || p.end < to);
    if whole {
        vec![p.area]
    } else {
        parts::selection_rects(p, from, to, None)
    }
}

// ---- the menu -----------------------------------------------------------------------------------------

/// The table button and menu.
#[derive(Debug, Default)]
pub struct TableUi {
    menu: Option<TableMenu>,
    /// Where buttons and captions were last frame: presses there are theirs, not the text's.
    rects: Vec<Rect>,
}

impl TableUi {
    /// Whether the menu is open.
    pub fn is_open(&self) -> bool {
        self.menu.is_some()
    }

    pub fn contains(&self, p: Pos2) -> bool {
        self.rects.iter().any(|r| r.contains(p))
    }
}

#[derive(Debug)]
struct TableMenu {
    block: BlockId,
    /// Where the menu opened from.
    anchor: Rect,
    /// The pass it opened in.
    opened: u64,
    caption: String,
    label: String,
    error: Option<&'static str>,
    focus: Option<Focus>,
}

/// What gets keyboard focus when the menu opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Actions,
    Caption,
}

/// The menu's rows of buttons: a short label for each, named in full for assistive technology.
const ACTIONS: [(&str, &[(&str, TableAction)]); 5] = [
    (
        mark("Row"),
        &[
            (mark("Insert above"), TableAction::RowAbove),
            (mark("Insert below"), TableAction::RowBelow),
            (mark("Move up"), TableAction::MoveRowUp),
            (mark("Move down"), TableAction::MoveRowDown),
            (mark("Delete"), TableAction::DeleteRow),
        ],
    ),
    (
        mark("Column"),
        &[
            (mark("Insert left"), TableAction::ColumnLeft),
            (mark("Insert right"), TableAction::ColumnRight),
            (mark("Move left"), TableAction::MoveColumnLeft),
            (mark("Move right"), TableAction::MoveColumnRight),
            (mark("Delete"), TableAction::DeleteColumn),
        ],
    ),
    (
        mark("Cells"),
        &[
            (mark("Merge"), TableAction::MergeCells),
            (mark("Split"), TableAction::SplitCells),
        ],
    ),
    (
        mark("Align"),
        &[
            (mark("Default"), TableAction::Align(Align::None)),
            (mark("Left"), TableAction::Align(Align::Left)),
            (mark("Center"), TableAction::Align(Align::Center)),
            (mark("Right"), TableAction::Align(Align::Right)),
        ],
    ),
    (
        mark("Sort"),
        &[
            (mark("Ascending"), TableAction::SortAscending),
            (mark("Descending"), TableAction::SortDescending),
        ],
    ),
];

impl EditorView {
    pub(super) fn in_table(&self) -> bool {
        self.editor.table_cell().is_some()
    }

    /// Says why a table command did nothing.
    pub(super) fn not_in_table(&mut self) {
        self.notice =
            Some(tr("This works in a table: put the caret in one of its cells first.").to_owned());
    }

    /// Text for a table's cells: whether `s` was pasted into the cells from the caret on. HTML with a table
    /// and Markdown go the usual way, which keeps their formatting.
    pub(super) fn paste_tabs(&mut self, s: &str, plain: bool, now: f64) -> bool {
        if !s.contains(table::CELL_SEP) || !self.in_table() {
            return false;
        }
        let html = || self.html_clipboard.read();
        let formatted = s.trim_start().starts_with('|')
            || html().is_some_and(|h| h.to_ascii_lowercase().contains("<table"));
        if formatted && !plain {
            return false;
        }
        self.editor.insert_text(s, now);
        true
    }

    /// The block's table layout and its corner on screen.
    fn table_at(&self, block: BlockId) -> Option<(&Placed, &TableLayout, Pos2)> {
        let i = self.editor.doc().index_of(block)?;
        let b = self.layout.blocks().get(i).filter(|b| !b.hidden)?;
        let at = pos2(b.x, b.top) + self.origin.to_vec2();
        Some((b, b.table.as_ref()?, at))
    }

    /// Opens the menu of the table the caret is in.
    pub(super) fn open_table_menu(&mut self, ctx: &egui::Context, focus: Focus) {
        let Some((block, ..)) = self.editor.table_cell() else {
            return;
        };
        let kind = self.editor.doc().get(block).map(|b| &b.kind);
        let Some(BlockKind::Table(t)) = kind else {
            return;
        };
        let (caption, label) = (t.caption.clone(), t.attrs.id.clone().unwrap_or_default());
        let anchor = match self.table_at(block) {
            Some((b, t, at)) => Rect::from_min_size(at, vec2(t.grid().right(), b.height)),
            None => Rect::from_min_size(self.origin, Vec2::ZERO),
        };
        self.table_ui.menu = Some(TableMenu {
            block,
            anchor,
            opened: ctx.cumulative_pass_nr(),
            caption,
            label,
            error: None,
            focus: Some(focus),
        });
        self.refocus = false;
    }

    /// The button beside the table the caret or the pointer is in, and clicks on captions.
    pub(super) fn table_buttons(&mut self, ui: &Ui, editor: Id, tokens: &Tokens) {
        self.table_ui.rects.clear();
        let clip = ui.clip_rect();
        let pointer = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|p| clip.contains(*p) && self.drag.is_none());
        let hovered = pointer
            .and_then(|p| self.block_at_y(p.y - self.origin.y))
            .map(|i| self.layout.blocks()[i].id);
        let caret = self.editor.table_cell().map(|(b, ..)| b);
        let mut open = None;
        let mut rects = Vec::new();
        let once = hovered.filter(|h| caret != Some(*h));
        for block in caret.into_iter().chain(once) {
            let Some((_, t, at)) = self.table_at(block) else {
                continue;
            };
            let grid = t.grid().translate(at.to_vec2());
            // Beside the first row in view.
            let y = grid.top().max(clip.top() + 4.0);
            if y + BUTTON <= grid.bottom().max(grid.top() + BUTTON) && y < clip.bottom() {
                let x = (grid.right() + BUTTON_GAP).min(clip.right() - BUTTON);
                let rect = Rect::from_min_size(pos2(x, y), Vec2::splat(BUTTON));
                let r = ui.interact(rect, editor.with(("table-menu", block.0)), Sense::click());
                r.widget_info(|| {
                    WidgetInfo::labeled(Role::Button, true, Command::TableMenu.name())
                });
                let hot = r.hovered() || r.has_focus();
                if hot {
                    ui.painter().rect_filled(rect, 4.0, tokens.table_head);
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let color = if hot { tokens.text } else { tokens.marker };
                for dx in [-5.0, 0.0, 5.0] {
                    let c = rect.center() + vec2(dx, 0.0);
                    ui.painter().circle_filled(c, 1.6, color);
                }
                let r = r.on_hover_text(Command::TableMenu.name());
                if r.clicked() {
                    open = Some((block, Focus::Actions));
                }
                rects.push(rect);
            }
            if let Some(c) = &t.caption {
                let rect = c.area.translate(at.to_vec2());
                let r = ui.interact(rect, editor.with(("caption", block.0)), Sense::click());
                r.widget_info(|| {
                    WidgetInfo::labeled(Role::Button, true, tr("Edit the caption and label"))
                });
                if r.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if r.clicked() {
                    open = Some((block, Focus::Caption));
                }
                rects.push(rect);
            }
        }
        self.table_ui.rects = rects;
        if let Some((block, focus)) = open {
            if caret != Some(block) {
                let at = Pos::new(block, 0);
                self.editor
                    .set_selection(feuillet_core::Selection::caret(at));
            }
            self.open_table_menu(ui.ctx(), focus);
        }
    }

    /// The menu: actions on the caret's row and column, the caption and the label. It stays open while
    /// actions are used, and closes on Escape, Enter in a field, or a press elsewhere.
    pub(super) fn table_menu(&mut self, ui: &Ui, tokens: &Tokens) {
        let Some(mut menu) = self.table_ui.menu.take() else {
            return;
        };
        let now = ui.input(|i| i.time);
        let Some((block, _, col)) = self.editor.table_cell().filter(|c| c.0 == menu.block) else {
            // The caret left (a click in the text, a deleted table).
            self.finish_caption(&menu, now);
            self.refocus = true;
            return;
        };
        let aligns = match self.editor.doc().get(block).map(|b| &b.kind) {
            Some(BlockKind::Table(t)) => t.aligns.clone(),
            _ => Vec::new(),
        };
        if let Some((_, t, at)) = self.table_at(block)
            && let Some((_, area)) = self.editor.table_area()
            && area.bottom() <= t.rows()
            && area.right() <= t.cols()
        {
            // The editor has no focus now: show which cells the actions are for.
            let cell = Rect::from_min_max(
                pos2(t.xs[area.col], t.ys[area.row]),
                pos2(t.xs[area.right()], t.ys[area.bottom()]),
            );
            ui.painter().rect_stroke(
                cell.translate(at.to_vec2()),
                0.0,
                Stroke::new(2.0, tokens.link),
                egui::StrokeKind::Middle,
            );
        }
        let clip = ui.clip_rect();
        let area = Area::new(Id::unique("feuillet-table-menu")).order(Order::Foreground);
        // Under the table when it ends in view, else over its top.
        let area = if menu.anchor.bottom() + 220.0 < clip.bottom() {
            area.fixed_pos(menu.anchor.left_bottom() + vec2(0.0, 6.0))
        } else {
            let top = menu.anchor.left_top().max(clip.left_top() + vec2(0.0, 6.0));
            area.pivot(egui::Align2::LEFT_BOTTOM)
                .fixed_pos(top - vec2(0.0, 6.0))
        };
        let mut run = None;
        let (mut apply, mut done) = (false, false);
        let area = area.constrain(true).show(ui.ctx(), |ui| {
            Frame::popup(ui.style()).show(ui, |ui| {
                egui::Grid::new("feuillet-table-actions")
                    .num_columns(2)
                    .spacing([10.0, 6.0])
                    .show(ui, |ui| {
                        for (group, actions) in ACTIONS {
                            ui.label(RichText::new(tr(group)).weak());
                            ui.horizontal(|ui| {
                                for (label, action) in actions {
                                    let on = matches!(action, TableAction::Align(a)
                                        if aligns.get(col) == Some(a));
                                    let r = action_button(ui, *action, tr(label), on);
                                    if menu.focus == Some(Focus::Actions) {
                                        r.request_focus();
                                        menu.focus = None;
                                    }
                                    if r.clicked() {
                                        run = Some(Command::Table(*action));
                                    }
                                }
                            });
                            ui.end_row();
                        }
                        let caption = field(ui, tr("Caption"), &mut menu.caption, "", 380.0);
                        if menu.focus.take() == Some(Focus::Caption) {
                            caption.request_focus();
                        }
                        let label = field(ui, tr("Label"), &mut menu.label, LABEL_PREFIX, 160.0);
                        for r in [caption, label] {
                            if r.changed() {
                                menu.error = None;
                            }
                            if r.lost_focus() {
                                apply = true;
                                done |= ui.input(|i| i.key_pressed(Key::Enter));
                            }
                        }
                    });
                if let Some(e) = menu.error {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
            });
        });
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            self.refocus = true;
            return;
        }
        if area.response.clicked_elsewhere() && ui.ctx().cumulative_pass_nr() > menu.opened {
            self.finish_caption(&menu, now);
            self.refocus = true;
            return;
        }
        if apply && menu.error.is_none() {
            menu.error = self.apply_caption(&menu, now).err();
            if done && menu.error.is_none() {
                self.refocus = true;
                return;
            }
        }
        if let Some(cmd) = run {
            self.run_command(ui.ctx(), cmd, now);
        }
        self.table_ui.menu = Some(menu);
    }

    fn apply_caption(&mut self, menu: &TableMenu, now: f64) -> Result<(), &'static str> {
        self.editor
            .set_table_caption(menu.block, &menu.caption, &menu.label, now)
            .map_err(|e| match e {
                CaptionError::NoTable => tr("The table is gone."),
                CaptionError::Caption => tr(
                    "A caption can't end with a backslash or with attributes in braces: the file would not read back the same.",
                ),
                CaptionError::Label => {
                    tr("A label is tbl: and a name of letters, digits, - _ : or a point.")
                }
                CaptionError::Duplicate => tr("Another block already has this label."),
            })
    }

    /// Applies what is typed in the fields when the menu closes; says so when it can't.
    fn finish_caption(&mut self, menu: &TableMenu, now: f64) {
        if self.editor.doc().get(menu.block).is_some()
            && let Err(e) = self.apply_caption(menu, now)
        {
            self.notice = Some(format!("{} {e}", tr("The caption was not changed.")));
        }
    }

    // ---- accessibility --------------------------------------------------------------------------------

    /// Exposes a table as rows of cells with their places, the ones between `top` and `bottom` (document
    /// coordinates) and the ones holding the selection's ends.
    pub(super) fn expose_table(
        &self,
        ui: &mut Ui,
        editor: Id,
        b: &Placed,
        t: &TableLayout,
        (top, bottom): (f32, f32),
    ) {
        let ctx = ui.ctx().clone();
        let node = super::block_node_id(editor, b.id);
        let name = t.caption.as_ref().map(|c| c.galley.text().to_owned());
        ctx.accesskit_node_builder(node, |n| {
            n.set_row_count(t.rows());
            n.set_column_count(t.cols());
            if let Some(name) = name {
                n.set_label(name);
            }
        });
        let at = pos2(b.x, b.top) + self.origin.to_vec2();
        let sel = self.editor.selection();
        let ends: Vec<usize> = [sel.anchor, sel.head]
            .into_iter()
            .filter(|p| p.block == b.id)
            .map(|p| parts::part_of(&b.parts, p.offset))
            .collect();
        let mut first = 0;
        for cells in t.places.chunk_by(|a, b| a.row == b.row) {
            let at_cell = first;
            first += cells.len();
            let (first, r) = (at_cell, cells[0].row);
            // The cells of a row can go on into the next ones.
            let last = cells.iter().map(Cells::bottom).max().unwrap_or(r + 1);
            let shown = b.top + t.ys[r] <= bottom && b.top + t.ys[last] >= top;
            let holds = |k: &usize| (first..first + cells.len()).contains(k);
            if !shown && !ends.iter().any(holds) {
                continue;
            }
            let row_id = node.with(("row", r));
            let area = Rect::from_min_max(pos2(0.0, t.ys[r]), pos2(t.grid().right(), t.ys[r + 1]));
            let row =
                child(ui, node).interact(area.translate(at.to_vec2()), row_id, Sense::hover());
            row.widget_info(|| WidgetInfo::new(Role::Row));
            ctx.accesskit_node_builder(row_id, |n| n.set_row_index(r));
            let row_ui = child(ui, row_id);
            for (c, (place, p)) in cells.iter().zip(&b.parts[first..]).enumerate() {
                let id = super::part_node_id(node, b, first + c);
                let cell = row_ui.interact(p.area.translate(at.to_vec2()), id, Sense::hover());
                let role = if r < t.header {
                    Role::ColumnHeader
                } else {
                    Role::Cell
                };
                cell.widget_info(|| WidgetInfo::new(role));
                ctx.accesskit_node_builder(id, |n| {
                    n.set_row_index(r);
                    n.set_column_index(place.col);
                    if place.is_merged() {
                        n.set_row_span(place.rows);
                        n.set_column_span(place.cols);
                    }
                });
                egui::text_selection::accesskit_text::update_accesskit_for_text_widget(
                    &ctx,
                    id,
                    None,
                    egui::emath::TSTransform::from_translation(at.to_vec2() + p.at),
                    &p.galley,
                );
            }
        }
    }
}

/// A `Ui` whose nodes go inside node `parent`.
fn child(ui: &mut Ui, parent: Id) -> Ui {
    ui.new_child(
        egui::UiBuilder::new()
            .max_rect(ui.max_rect())
            .accessibility_parent(parent),
    )
}

fn action_button(ui: &mut Ui, action: TableAction, label: &str, on: bool) -> Response {
    let cmd = Command::Table(action);
    let tip = match cmd.shortcut_text(ui.ctx()) {
        Some(s) => format!("{} ({s})", cmd.name()),
        None => cmd.name().to_owned(),
    };
    let r = ui
        .add(egui::Button::new(label).selected(on))
        .on_hover_text(tip);
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, cmd.name()));
    r
}

/// A labelled text field in a row of the menu's grid.
fn field(ui: &mut Ui, name: &str, text: &mut String, hint: &str, width: f32) -> Response {
    let label = ui.label(RichText::new(name).weak());
    let r = ui
        .add(
            TextEdit::singleline(text)
                .hint_text(hint)
                .desired_width(width),
        )
        .labelled_by(label.id);
    ui.end_row();
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_take_what_they_need_and_share_what_is_short() {
        let sum = |v: &[f32]| v.iter().sum::<f32>();
        let fit = |columns: &[(f32, f32, f32)], width, least| {
            let needs = columns
                .iter()
                .map(|&(number, word, line)| Needs { number, word, line });
            fit(&needs.collect::<Vec<_>>(), width, least)
        };
        // Room for all: each as wide as its content.
        let w = fit(&[(0.0, 40.0, 80.0), (0.0, 30.0, 200.0)], 400.0, 20.0);
        assert_eq!(w, [80.0, 200.0]);
        // Less: no column under its longest word, none over its content.
        let w = fit(&[(0.0, 40.0, 60.0), (0.0, 60.0, 900.0)], 400.0, 20.0);
        assert!(sum(&w) <= 400.0 && w[0] >= 40.0 && w[1] > 250.0, "{w:?}");
        // Not even the longest words fit: the short column keeps its own.
        let long = [(0.0, 40.0, 60.0), (0.0, 600.0, 900.0), (0.0, 700.0, 700.0)];
        let w = fit(&long, 400.0, 20.0);
        assert!(sum(&w) <= 400.0 && w[0] == 40.0 && w[1] == w[2], "{w:?}");
        // Many short columns give up the least width before a long word is broken.
        let short = (0.0, 20.0, 20.0);
        let w = fit(&[short, short, (0.0, 90.0, 90.0)], 150.0, 60.0);
        assert!(sum(&w) <= 150.0 && w[2] == 90.0, "{w:?}");
        // The words are broken, not the number, though it is the widest.
        let w = fit(
            &[(0.0, 80.0, 80.0), (0.0, 80.0, 80.0), (90.0, 90.0, 90.0)],
            200.0,
            60.0,
        );
        assert!(sum(&w) <= 200.0 && w[2] == 90.0 && w[0] > 50.0, "{w:?}");
        // Too many numbers: the table stays on the page all the same.
        let w = fit(&[(90.0, 90.0, 90.0); 4], 200.0, 60.0);
        assert!(sum(&w) <= 200.0 && w[0] > 45.0, "{w:?}");
    }
}
