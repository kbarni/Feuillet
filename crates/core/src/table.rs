//! Tables. A table is one block, so moving, deleting, copying and undoing it work as for any block. Its
//! cells are parts of the block's text, separated by [`CELL_SEP`] inside a row and [`ROW_SEP`] between rows,
//! so the caret, selections, marks and find work in cells like anywhere else. Editor commands never
//! delete a separator on their own; only the table commands change the grid.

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

/// What a table is besides its cells' text. The first row is the header.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    /// One per column.
    pub aligns: Vec<Align>,
    /// Markdown source of the caption, on one line; empty for none.
    pub caption: String,
    /// `{#tbl:x …}`, written after the caption.
    pub attrs: Attrs,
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

/// The `(row, column)` of the cell holding char `offset`.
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
