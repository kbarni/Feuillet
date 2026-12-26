//! Tables. A table is one block, so moving, deleting, copying and undoing it work as for any block. Its
//! cells are parts of the block's text, separated by [`CELL_SEP`] inside a row and [`ROW_SEP`] between rows,
//! so the caret, selections, marks and find work in cells like anywhere else. Editor commands never
//! delete a separator on their own; only the table commands change the grid.
//!
//! A merged cell is in the text once, where it starts; the places it covers are not in the text, so the rows
//! of a table with merged cells have different numbers of cells. [`Table::places`] says where each one is.

use std::ops::Range;

use crate::attrs::Attrs;

/// Between two cells of a row.
pub const CELL_SEP: char = '\t';
/// Between two rows.
pub const ROW_SEP: char = '\n';
/// A line break inside a cell (`<br>` in the file).
pub const CELL_BREAK: char = '\u{2028}';

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Align {
    #[default]
    None,
    Left,
    Center,
    Right,
}

/// The rows and columns a cell takes: one of each, unless it is merged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Area {
    pub row: usize,
    pub col: usize,
    pub rows: usize,
    pub cols: usize,
}

impl Area {
    /// The place of a cell that isn't merged.
    pub fn cell(row: usize, col: usize) -> Self {
        Self {
            row,
            col,
            rows: 1,
            cols: 1,
        }
    }

    /// The row after its last one.
    pub fn bottom(&self) -> usize {
        self.row + self.rows
    }

    /// The column after its last one.
    pub fn right(&self) -> usize {
        self.col + self.cols
    }

    pub fn is_merged(&self) -> bool {
        self.rows > 1 || self.cols > 1
    }

    pub fn contains(&self, row: usize, col: usize) -> bool {
        (self.row..self.bottom()).contains(&row) && (self.col..self.right()).contains(&col)
    }

    pub fn overlaps(&self, other: &Area) -> bool {
        self.row < other.bottom()
            && other.row < self.bottom()
            && self.col < other.right()
            && other.col < self.right()
    }

    /// The smallest area holding both.
    pub fn union(&self, other: &Area) -> Area {
        let (row, col) = (self.row.min(other.row), self.col.min(other.col));
        Area {
            row,
            col,
            rows: self.bottom().max(other.bottom()) - row,
            cols: self.right().max(other.right()) - col,
        }
    }
}

/// What a table is besides its cells' text. The first row is the header, with the rows its merged cells
/// reach ([`Table::header_rows`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    /// One per column.
    pub aligns: Vec<Align>,
    /// The merged cells, in reading order; they don't overlap.
    pub merged: Vec<Area>,
    /// Markdown source of the caption, on one line; empty for none.
    pub caption: String,
    /// `{#tbl:x …}`, written after the caption.
    pub attrs: Attrs,
}

impl Table {
    /// The place of the cell at `(row, col)`, which may start before.
    pub fn area_at(&self, row: usize, col: usize) -> Area {
        let merged = self.merged.iter().find(|a| a.contains(row, col));
        merged.copied().unwrap_or(Area::cell(row, col))
    }

    /// How many rows the header has: a merged cell is not cut by its end.
    pub fn header_rows(&self) -> usize {
        let grow = |rows: usize, a: &Area| {
            if a.row < rows {
                rows.max(a.bottom())
            } else {
                rows
            }
        };
        self.merged.iter().fold(1, grow)
    }

    /// Where each cell of [`grid`] is.
    pub fn places<T>(&self, grid: &[Vec<T>]) -> Vec<Vec<Area>> {
        let mut out: Vec<Vec<Area>> = Vec::with_capacity(grid.len());
        // The merged cells that reach the row, and the next one to start.
        let mut open: Vec<Area> = Vec::new();
        let mut next = self.merged.iter().peekable();
        for (row, cells) in grid.iter().enumerate() {
            open.retain(|a| a.bottom() > row);
            while let Some(a) = next.next_if(|a| a.row <= row) {
                open.push(*a);
            }
            let mut col = 0;
            let place = |_: &T| {
                loop {
                    match open.iter().find(|a| a.contains(row, col)) {
                        Some(a) if (a.row, a.col) == (row, col) => {
                            col = a.right();
                            return *a;
                        }
                        Some(a) => col = a.right(),
                        None => {
                            col += 1;
                            return Area::cell(row, col - 1);
                        }
                    }
                }
            };
            out.push(cells.iter().map(place).collect());
        }
        out
    }

    /// The place of the cell holding char `offset` of the table's `text`.
    pub fn place_of(&self, text: &str, offset: usize) -> Area {
        let (row, i) = cell_at(text, offset);
        if self.merged.is_empty() {
            return Area::cell(row, i);
        }
        let places = self.places(&grid(text));
        let place = places.get(row).and_then(|r| r.get(i));
        place.copied().unwrap_or(Area::cell(row, i))
    }
}

/// Whether `c` separates cells.
pub fn is_sep(c: char) -> bool {
    c == CELL_SEP || c == ROW_SEP
}

/// Whether a word is a number, such as `−0.49`, `12,5%` or `10½`, which is hard to read on two lines.
pub fn is_number(word: impl Iterator<Item = char>) -> bool {
    let mut digits = false;
    for c in word {
        if c.is_alphabetic() {
            return false;
        }
        digits |= c.is_numeric();
    }
    digits
}

/// The cells of a table's text as char ranges, row by row.
pub fn grid(text: &str) -> Vec<Vec<Range<usize>>> {
    let mut rows = vec![Vec::new()];
    let mut start = 0;
    let mut n = 0;
    for c in text.chars() {
        if is_sep(c) {
            if let Some(row) = rows.last_mut() {
                row.push(start..n);
            }
            if c == ROW_SEP {
                rows.push(Vec::new());
            }
            start = n + 1;
        }
        n += 1;
    }
    if let Some(row) = rows.last_mut() {
        row.push(start..n);
    }
    rows
}

/// The row of the cell holding char `offset`, and which of the row's cells it is.
pub fn cell_at(text: &str, offset: usize) -> (usize, usize) {
    let (mut row, mut col) = (0, 0);
    for c in text.chars().take(offset) {
        match c {
            ROW_SEP => {
                row += 1;
                col = 0;
            }
            CELL_SEP => col += 1,
            _ => {}
        }
    }
    (row, col)
}

/// The text of an empty table.
pub fn empty_text(rows: usize, cols: usize) -> String {
    let row = CELL_SEP.to_string().repeat(cols.saturating_sub(1));
    vec![row; rows.max(1)].join(&ROW_SEP.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_covers_the_text_and_finds_its_cells() {
        let text = "ab\tc\n\té";
        let g = grid(text);
        assert_eq!(g, vec![vec![0..2, 3..4], vec![5..5, 6..7]]);
        for (r, row) in g.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                assert_eq!(cell_at(text, cell.start), (r, c));
                assert_eq!(cell_at(text, cell.end), (r, c));
            }
        }
        assert_eq!(grid(&empty_text(3, 2)).len(), 3);
    }

    #[test]
    fn numbers_are_told_from_words() {
        for n in ["7", "−0.49", "+1.515", "12,5%", "10½"] {
            assert!(is_number(n.chars()), "{n}");
        }
        for w in ["", "—", "n=4", "x2"] {
            assert!(!is_number(w.chars()), "{w}");
        }
    }
}
