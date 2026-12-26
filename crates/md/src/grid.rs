//! Pandoc's grid tables, drawn with `+`, `-`, `=` and `|`: the form of the tables a GFM table can't hold,
//! those with merged cells. The file is read as a drawing: each cell is a box, followed along its sides.

use std::collections::BTreeMap;

use feuillet_core::table::{self, Align, Area, Table};
use feuillet_core::table_edit::table_of;
use feuillet_core::{NewBlock, Span, spans};
use unicode_width::UnicodeWidthChar;

use crate::parse::grid_cell_parts;
use crate::write::grid_cell;

/// Whether a line can be the top of a grid table: `+---+:==+`.
pub fn is_border(line: &str) -> bool {
    let line = line.trim();
    let inner = line.strip_prefix('+').and_then(|l| l.strip_suffix('+'));
    inner.is_some_and(|l| {
        l.split('+').all(|part| {
            let bar = part.trim_matches(':');
            !bar.is_empty() && (bar.chars().all(|c| c == '-') || bar.chars().all(|c| c == '='))
        })
    })
}

/// How many of the lines, from the first, are the drawing of a grid table; `None` when they aren't one.
pub fn height<'a>(lines: impl Iterator<Item = &'a str>) -> Option<usize> {
    let mut lines = lines.map(str::trim).peekable();
    if !lines.peek().is_some_and(|l| is_border(l)) {
        return None;
    }
    let drawn: Vec<&str> = lines.take_while(|l| l.starts_with(['+', '|'])).collect();
    let closed = drawn.last().is_some_and(|l| is_border(l));
    (closed && drawn.len() > 2).then_some(drawn.len())
}

/// Reads a grid table. `None` when the editor has no form for it (cells holding lists or several
/// paragraphs, no header or another one than [`Table::header_rows`]): it stays raw.
pub fn read(source: &str) -> Option<NewBlock> {
    // Pandoc counts a wide character as two columns; other programs may not.
    let drawing = trace(source, true).or_else(|| trace(source, false))?;
    let area = |f: fn(&Area) -> usize| drawing.cells.iter().map(|(a, _)| f(a)).max();
    let (rows, cols) = (area(Area::bottom)?, area(Area::right)?);
    let mut cells = vec![vec![(String::new(), Vec::new()); cols]; rows];
    for (a, md) in &drawing.cells {
        cells[a.row][a.col] = grid_cell_parts(md)?;
    }
    let areas = drawing.cells.iter().map(|(a, _)| *a);
    let t = Table {
        aligns: drawing.aligns,
        merged: areas.filter(Area::is_merged).collect(),
        ..Table::default()
    };
    (drawing.head == Some(t.header_rows())).then(|| table_of(cells, t))
}

/// What a grid table's lines draw.
struct Drawing {
    /// The place and the Markdown of each cell, in reading order.
    cells: Vec<(Area, String)>,
    /// The row the header ends before.
    head: Option<usize>,
    aligns: Vec<Align>,
}

/// The columns a character takes.
fn width_of(c: char, wide: bool) -> usize {
    if wide { c.width().unwrap_or(0) } else { 1 }
}

/// The lines of a drawing, a slice for each column: a wide character has an empty one after it, and what
/// has no width goes with what it follows.
struct Canvas<'a>(Vec<Vec<&'a str>>);

impl<'a> Canvas<'a> {
    fn new(source: &'a str, wide: bool) -> Option<Self> {
        let mut lines = Vec::new();
        for line in source.split('\n').map(str::trim) {
            let mut row: Vec<&str> = Vec::new();
            let mut start = 0;
            for (i, c) in line.char_indices() {
                let end = i + c.len_utf8();
                let n = width_of(c, wide);
                if n > 0 {
                    row.push(&line[i..end]);
                    start = i;
                    row.extend((1..n).map(|_| ""));
                } else if let Some(at) = row.iter().rposition(|s| !s.is_empty()) {
                    row[at] = &line[start..end];
                }
            }
            lines.push(row);
        }
        let width = lines.first()?.len();
        lines
            .iter()
            .all(|l| l.len() == width)
            .then_some(Self(lines))
    }

    fn at(&self, y: usize, x: usize) -> &str {
        self.0[y][x]
    }

    fn is_bar(&self, y: usize, x: usize) -> bool {
        matches!(self.at(y, x), "-" | "=" | ":")
    }

    /// The last line and column of the smallest box starting at `(y, x)`.
    fn cell(&self, y: usize, x: usize) -> Option<(usize, usize)> {
        if self.at(y, x) != "+" {
            return None;
        }
        for right in x + 1..self.0[y].len() {
            if self.is_bar(y, right) {
                continue;
            }
            if self.at(y, right) != "+" {
                return None;
            }
            let side = |y: usize, x: usize| matches!(self.at(y, x), "|" | "+");
            for bottom in y + 1..self.0.len() {
                if !side(bottom, right) || !side(bottom, x) {
                    break;
                }
                let line = |x| self.is_bar(bottom, x) || self.at(bottom, x) == "+";
                let corners = self.at(bottom, right) == "+" && self.at(bottom, x) == "+";
                if corners && (x..=right).all(line) {
                    return Some((bottom, right));
                }
            }
        }
        None
    }

    /// The text in a box, without the margins around it.
    fn text(&self, (top, left): (usize, usize), (bottom, right): (usize, usize)) -> String {
        let lines: Vec<String> = (top + 1..bottom)
            .map(|y| self.0[y][left + 1..right].concat().trim_end().to_owned())
            .collect();
        let margin = |l: &String| l.len() - l.trim_start_matches(' ').len();
        let full = lines.iter().filter(|l| !l.is_empty());
        let least = full.map(margin).min().unwrap_or(0);
        let cut = lines.iter().map(|l| l.get(least..).unwrap_or(""));
        cut.collect::<Vec<_>>()
            .join("\n")
            .trim_matches('\n')
            .to_owned()
    }
}

/// Follows the lines of a drawing. `None` when they aren't those of a table.
fn trace(source: &str, wide: bool) -> Option<Drawing> {
    let canvas = Canvas::new(source, wide)?;
    let (last_y, last_x) = (canvas.0.len() - 1, canvas.0[0].len().checked_sub(1)?);
    let mut boxes: BTreeMap<(usize, usize), (usize, usize)> = BTreeMap::new();
    let mut corners = vec![(0, 0)];
    while let Some((y, x)) = corners.pop() {
        if y == last_y || x == last_x || boxes.contains_key(&(y, x)) {
            continue;
        }
        if let Some((bottom, right)) = canvas.cell(y, x) {
            boxes.insert((y, x), (bottom, right));
            corners.extend([(y, right), (bottom, x)]);
        }
    }
    let edges = |all: &mut Vec<usize>, last| {
        all.push(last);
        all.sort_unstable();
        all.dedup();
    };
    let mut ys: Vec<usize> = boxes.keys().map(|(y, _)| *y).collect();
    let mut xs: Vec<usize> = boxes.keys().map(|(_, x)| *x).collect();
    edges(&mut ys, last_y);
    edges(&mut xs, last_x);
    let mut taken = vec![vec![false; xs.len() - 1]; ys.len() - 1];
    let mut cells = Vec::with_capacity(boxes.len());
    for (from, to) in &boxes {
        let (row, col) = (
            ys.binary_search(&from.0).ok()?,
            xs.binary_search(&from.1).ok()?,
        );
        let (bottom, right) = (ys.binary_search(&to.0).ok()?, xs.binary_search(&to.1).ok()?);
        for place in taken[row..bottom]
            .iter_mut()
            .flat_map(|r| &mut r[col..right])
        {
            if std::mem::replace(place, true) {
                return None;
            }
        }
        let area = Area {
            row,
            col,
            rows: bottom - row,
            cols: right - col,
        };
        cells.push((area, canvas.text(*from, *to)));
    }
    if !taken.iter().flatten().all(|t| *t) {
        return None;
    }
    let double = |y: &&usize| {
        let mut line = canvas.0[**y].iter();
        line.clone().any(|c| *c == "=") && line.all(|c| matches!(*c, "=" | "+" | ":"))
    };
    let mut heads = ys.iter().filter(double);
    // A second one is over a foot.
    let head = heads.next().filter(|_| heads.next().is_none());
    let align = |x: &[usize]| {
        let ends = head.map(|y| (canvas.at(*y, x[0] + 1), canvas.at(*y, x[1] - 1)));
        match ends {
            Some((":", ":")) => Align::Center,
            Some((":", _)) => Align::Left,
            Some((_, ":")) => Align::Right,
            _ => Align::None,
        }
    };
    Some(Drawing {
        cells,
        head: head.and_then(|y| ys.binary_search(y).ok()),
        aligns: xs.windows(2).map(align).collect(),
    })
}

/// A cell to draw: its place and the lines of its Markdown.
type Drawn = (Area, Vec<String>);

/// Draws a table, its columns as wide as their longest line.
pub fn write(t: &Table, text: &str, marks: &[Span]) -> String {
    let chars: Vec<char> = text.chars().collect();
    let grid = table::grid(text);
    let places = t.places(&grid).into_iter().flatten();
    let cells: Vec<Drawn> = places
        .zip(grid.iter().flatten())
        .map(|(a, c)| {
            let text: String = chars[c.clone()].iter().collect();
            let md = grid_cell(&text, &spans::extract(marks, c.start, c.end));
            (a, md.split('\n').map(str::to_owned).collect())
        })
        .collect();
    // A `|` in the text of a wide cell can fall right between the lines of two columns, and look like the
    // side of a cell: the columns are made wider until it doesn't.
    let longest = cells.iter().flat_map(|(_, l)| l).map(|l| width(l)).max();
    let as_drawn = |out: &String| {
        trace(out, true).is_some_and(|d| {
            let same = |((a, md), (b, lines)): (&(Area, String), &Drawn)| {
                a == b && *md == lines.join("\n")
            };
            d.cells.len() == cells.len() && d.cells.iter().zip(&cells).all(same)
        })
    };
    let mut tries = (0..=longest.unwrap_or(0)).map(|extra| draw(t, &cells, grid.len(), extra));
    let first = tries.next().unwrap_or_default();
    if as_drawn(&first) {
        return first;
    }
    tries.find(as_drawn).unwrap_or(first)
}

fn width(s: &str) -> usize {
    s.chars().map(|c| width_of(c, true)).sum()
}

fn draw(t: &Table, cells: &[Drawn], rows: usize, extra: usize) -> String {
    let cols = cells.iter().map(|(a, _)| a.right()).max().unwrap_or(1);
    let mut widths = vec![1 + extra; cols];
    let mut heights = vec![1; rows];
    // The cells of one column first; the others make their last one wider if they have to.
    let mut by_size: Vec<&Drawn> = cells.iter().collect();
    by_size.sort_by_key(|(a, _)| (a.right(), a.cols));
    for (a, lines) in &by_size {
        let need = lines.iter().map(|l| width(l)).max().unwrap_or(0);
        let need = if a.cols == 1 { need + extra } else { need };
        let have = widths[a.col..a.right()].iter().sum::<usize>() + 3 * (a.cols - 1);
        widths[a.right() - 1] += need.saturating_sub(have);
    }
    by_size.sort_by_key(|(a, _)| (a.bottom(), a.rows));
    for (a, lines) in &by_size {
        let have = heights[a.row..a.bottom()].iter().sum::<usize>() + a.rows - 1;
        heights[a.bottom() - 1] += lines.len().saturating_sub(have);
    }
    // Which cell has each place, and the line of the drawing each row starts at.
    let mut owner = vec![vec![0; cols]; rows];
    for (i, (a, _)) in cells.iter().enumerate() {
        for row in &mut owner[a.row..a.bottom()] {
            row[a.col..a.right()].fill(i);
        }
    }
    let mut tops = vec![0; rows];
    for r in 1..rows {
        tops[r] = tops[r - 1] + heights[r - 1] + 1;
    }
    let head = t.header_rows();
    let mut out = String::new();
    // The part of a cell on line `y`, and the column after it.
    let content = |out: &mut String, (r, c): (usize, usize), y: usize| {
        let (a, lines) = &cells[owner[r][c]];
        let line = lines.get(y - tops[a.row]).map_or("", String::as_str);
        let room = widths[a.col..a.right()].iter().sum::<usize>() + 3 * (a.cols - 1);
        out.push(' ');
        out.push_str(line);
        out.push_str(&" ".repeat(room.saturating_sub(width(line)) + 1));
        a.right()
    };
    for r in 0..=rows {
        // The line above row `r`, open where a cell goes through it.
        let open = |c: usize| r > 0 && r < rows && owner[r - 1][c] == owner[r][c];
        let side = |row: usize, c: usize| owner[row][c - 1] != owner[row][c];
        let bar = if r == head { '=' } else { '-' };
        let mut c = 0;
        while c <= cols {
            let left = c > 0 && !open(c - 1);
            let right = c < cols && !open(c);
            let crossed = c == 0
                || c == cols
                || r == head
                || left != right
                || (r > 0 && side(r - 1, c))
                || (r < rows && side(r, c));
            out.push(match (left || right, crossed) {
                (true, true) => '+',
                (true, false) => bar,
                (false, _) => '|',
            });
            if c == cols {
                break;
            }
            if open(c) {
                c = content(&mut out, (r, c), tops[r] - 1);
                continue;
            }
            let align = t.aligns.get(c).copied().filter(|_| r == head);
            let (a, z) = match align.unwrap_or_default() {
                Align::None => (bar, bar),
                Align::Left => (':', bar),
                Align::Center => (':', ':'),
                Align::Right => (bar, ':'),
            };
            out.push(a);
            out.extend(std::iter::repeat_n(bar, widths[c]));
            out.push(z);
            c += 1;
        }
        for y in 0..heights.get(r).copied().unwrap_or(0) {
            out.push('\n');
            let mut c = 0;
            while c < cols {
                out.push('|');
                c = content(&mut out, (r, c), tops[r] + y);
            }
            out.push('|');
        }
        if r < rows {
            out.push('\n');
        }
    }
    out
}
