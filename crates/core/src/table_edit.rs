//! Commands that change a table's grid. Each one reads the table into cells, changes those, and writes back
//! the text that differs, so it is one undo step and marks stay with their cell. The grid stays rectangular.

use std::cmp::Ordering;
use std::ops::RangeInclusive;

use crate::attrs::{self, Attrs};
use crate::editor::Editor;
use crate::find::fold;
use crate::history::EditKind;
use crate::id::BlockId;
use crate::model::{Block, BlockKind, NewBlock};
use crate::numbering;
use crate::ops::{Op, OpError};
use crate::selection::{Pos, Selection};
use crate::spans::{self, Span};
use crate::table::{self, Align, CELL_BREAK, CELL_SEP, ROW_SEP, Table};
use crate::text::char_len;

/// What a table command does, at the caret's cell or to the rows and columns the selection touches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TableAction {
    /// Tab: in the last cell, adds a row.
    NextCell,
    PreviousCell,
    RowAbove,
    RowBelow,
    ColumnLeft,
    ColumnRight,
    /// Deleting the last row or column removes the table.
    DeleteRow,
    DeleteColumn,
    MoveRowUp,
    MoveRowDown,
    MoveColumnLeft,
    MoveColumnRight,
    /// Sorts the rows under the header by the caret's column.
    SortAscending,
    SortDescending,
    Align(Align),
}

/// Why a caption or a label was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptionError {
    /// The block is no longer a table.
    NoTable,
    /// The caption holds a backslash or ends like attributes: read back, it would not be a caption.
    Caption,
    /// The label isn't `tbl:` and a name.
    Label,
    /// Another block has the label.
    Duplicate,
}

/// The start of a table's label.
pub const LABEL_PREFIX: &str = "tbl:";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Cell {
    text: String,
    spans: Vec<Span>,
}

impl Cell {
    /// Text from elsewhere, on lines of one cell.
    fn plain(text: &str) -> Cell {
        Cell {
            text: text
                .replace(ROW_SEP, &CELL_BREAK.to_string())
                .replace(CELL_SEP, " "),
            spans: Vec::new(),
        }
    }
}

/// A table taken apart. Never empty, and every row has `aligns.len()` cells.
#[derive(Debug)]
struct Grid {
    rows: Vec<Vec<Cell>>,
    aligns: Vec<Align>,
}

impl Grid {
    fn of(text: &str, marks: &[Span], aligns: &[Align]) -> Grid {
        let rows = cells(text, marks);
        let cols = rows.iter().map(Vec::len).max().unwrap_or(1);
        let mut g = Grid {
            rows,
            aligns: aligns.to_vec(),
        };
        g.fit(cols);
        g
    }

    fn cols(&self) -> usize {
        self.aligns.len()
    }

    /// Makes every row `cols` cells long.
    fn fit(&mut self, cols: usize) {
        self.aligns.resize(cols, Align::None);
        for r in &mut self.rows {
            r.resize(cols, Cell::default());
        }
    }

    fn insert_column(&mut self, at: usize) {
        self.aligns.insert(at, Align::None);
        for r in &mut self.rows {
            r.insert(at, Cell::default());
        }
    }

    /// The text and marks of the block, and the offset where cell `(row, col)` starts.
    fn join(&self, at: (usize, usize)) -> (String, Vec<Span>, usize) {
        let (mut text, mut marks) = (String::new(), Vec::new());
        let (mut n, mut start) = (0, 0);
        for (r, row) in self.rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                if (r, c) != (0, 0) {
                    text.push(if c == 0 { ROW_SEP } else { CELL_SEP });
                    n += 1;
                }
                if (r, c) == at {
                    start = n;
                }
                text.push_str(&cell.text);
                let shift = |s: &Span| Span::new(s.start + n, s.end + n, s.mark.clone());
                marks.extend(cell.spans.iter().map(shift));
                n += char_len(&cell.text);
            }
        }
        spans::normalize(&mut marks);
        (text, marks, start)
    }
}

/// A text with separators as cells, row by row.
fn cells(text: &str, marks: &[Span]) -> Vec<Vec<Cell>> {
    let chars: Vec<char> = text.chars().collect();
    table::grid(text)
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|c| Cell {
                    text: chars[c.clone()].iter().collect(),
                    spans: spans::extract(marks, c.start, c.end),
                })
                .collect()
        })
        .collect()
}

/// Where a table command applies.
struct Target {
    block: BlockId,
    /// Rows and columns the selection touches, the caret's among them.
    rows: RangeInclusive<usize>,
    cols: RangeInclusive<usize>,
    /// The caret's cell, and the caret's offset in it.
    row: usize,
    col: usize,
    offset: usize,
}

/// An empty table to insert: a header row and `rows - 1` rows under it.
pub fn new_table(rows: usize, cols: usize) -> NewBlock {
    let cols = cols.max(1);
    NewBlock::new(
        BlockKind::Table(Table {
            aligns: vec![Align::None; cols],
            ..Table::default()
        }),
        table::empty_text(rows, cols),
    )
}

fn as_table(b: &Block) -> Option<&Table> {
    match &b.kind {
        BlockKind::Table(t) => Some(t),
        _ => None,
    }
}

impl Editor {
    /// The table the caret is in, and the caret's row and column.
    pub fn table_cell(&self) -> Option<(BlockId, usize, usize)> {
        let head = self.selection().head;
        let b = self.doc().get(head.block)?;
        as_table(b)?;
        let (row, col) = table::cell_at(&b.text, head.offset);
        Some((b.id, row, col))
    }

    fn table_target(&self) -> Option<Target> {
        let (block, row, col) = self.table_cell()?;
        let sel = self.selection();
        let (r2, c2) = if sel.anchor.block == block {
            let b = self.doc().get(block)?;
            table::cell_at(&b.text, sel.anchor.offset)
        } else {
            (row, col)
        };
        Some(Target {
            block,
            rows: row.min(r2)..=row.max(r2),
            cols: col.min(c2)..=col.max(c2),
            row,
            col,
            offset: sel.head.offset - self.cell_bounds(sel.head).0,
        })
    }

    /// Runs a table command. Returns false (and does nothing) when the caret isn't in a table.
    pub fn table_action(&mut self, action: TableAction, now: f64) -> bool {
        let Some(t) = self.table_target() else {
            return false;
        };
        match action {
            TableAction::NextCell | TableAction::PreviousCell => {
                self.go_to_cell(&t, action == TableAction::NextCell, now);
            }
            TableAction::Align(a) => {
                self.edit(EditKind::Other, now, |ed| {
                    let mut grid = ed.grid(t.block)?;
                    if let Some(cols) = grid.aligns.get_mut(t.cols.clone()) {
                        cols.fill(a);
                    }
                    ed.put_grid(t.block, &grid, (t.row, t.col))?;
                    Ok(ed.selection())
                });
            }
            _ => {
                self.edit(EditKind::Other, now, |ed| {
                    let mut grid = ed.grid(t.block)?;
                    match change(&mut grid, action, &t) {
                        Some((row, col, offset)) => {
                            let start = ed.put_grid(t.block, &grid, (row, col))?;
                            Ok(Selection::caret(Pos::new(t.block, start + offset)))
                        }
                        None => ed.remove_table(t.block),
                    }
                });
            }
        }
        true
    }

    /// Moves to the end of the next or previous cell, adding a row after the last one.
    fn go_to_cell(&mut self, t: &Target, next: bool, now: f64) {
        let Some(b) = self.doc().get(t.block) else {
            return;
        };
        let cells: Vec<_> = table::grid(&b.text).into_iter().flatten().collect();
        let here = self.selection().head.offset;
        let at = cells.iter().rposition(|c| c.start <= here).unwrap_or(0);
        let to = if next {
            Some(at + 1)
        } else {
            at.checked_sub(1)
        };
        match to.map(|i| cells.get(i)) {
            Some(Some(c)) => {
                self.set_selection(Selection::caret(Pos::new(t.block, c.end)));
            }
            Some(None) => {
                self.edit(EditKind::Other, now, |ed| {
                    let mut grid = ed.grid(t.block)?;
                    grid.rows.push(vec![Cell::default(); grid.cols()]);
                    let start = ed.put_grid(t.block, &grid, (grid.rows.len() - 1, 0))?;
                    Ok(Selection::caret(Pos::new(t.block, start)))
                });
            }
            None => {}
        }
    }

    /// Enter in a table: down a row in the same column, or, from the last row, to the block after the table
    /// (a new paragraph when the table ends the document or its callout).
    pub(crate) fn table_newline(&mut self, caret: Pos) -> Result<Selection, OpError> {
        let b = self.block(caret.block)?;
        let (row, col) = table::cell_at(&b.text, caret.offset);
        if let Some(r) = table::grid(&b.text).get(row + 1) {
            let to = r.get(col).or(r.last()).map_or(caret.offset, |c| c.end);
            return Ok(Selection::caret(Pos::new(caret.block, to)));
        }
        let depth = b.depth;
        let idx = self
            .doc()
            .index_of(caret.block)
            .ok_or(OpError::NoSuchBlock(caret.block))?;
        if let Some(n) = self.doc().blocks().get(idx + 1)
            && n.depth >= depth
        {
            return Ok(Selection::caret(Pos::new(n.id, 0)));
        }
        let id = self.insert_paragraph(idx + 1, depth)?;
        Ok(Selection::caret(Pos::new(id, 0)))
    }

    fn insert_paragraph(&mut self, at: usize, depth: u8) -> Result<BlockId, OpError> {
        let id = self.new_block_id();
        self.run(Op::InsertBlock {
            at,
            id,
            block: NewBlock::new(BlockKind::Paragraph, "").depth(depth),
        })?;
        Ok(id)
    }

    /// Removes a table; the caret goes to the block after it, else to the end of the one before.
    fn remove_table(&mut self, block: BlockId) -> Result<Selection, OpError> {
        let idx = self
            .doc()
            .index_of(block)
            .ok_or(OpError::NoSuchBlock(block))?;
        if self.doc().len() == 1 {
            self.insert_paragraph(1, 0)?;
        }
        self.remove_op(idx)?;
        let blocks = self.doc().blocks();
        let to = match blocks.get(idx) {
            Some(b) => Pos::new(b.id, 0),
            None => {
                let b = self.doc().last();
                Pos::new(b.id, b.char_len())
            }
        };
        Ok(Selection::caret(to))
    }

    fn grid(&self, block: BlockId) -> Result<Grid, OpError> {
        let b = self.block(block)?;
        let t = as_table(b).ok_or(OpError::Mismatch)?;
        Ok(Grid::of(&b.text, &b.spans, &t.aligns))
    }

    /// Writes a changed grid back: only the text between the first and last difference. Returns the offset
    /// where cell `at` starts.
    fn put_grid(
        &mut self,
        block: BlockId,
        grid: &Grid,
        at: (usize, usize),
    ) -> Result<usize, OpError> {
        let (text, marks, start) = grid.join(at);
        let b = self.block(block)?;
        let mut kind = as_table(b).ok_or(OpError::Mismatch)?.clone();
        let old: Vec<char> = b.text.chars().collect();
        let new: Vec<char> = text.chars().collect();
        let shorter = old.len().min(new.len());
        let pre = (0..shorter).take_while(|&i| old[i] == new[i]).count();
        let post = (1..=shorter - pre)
            .take_while(|&i| old[old.len() - i] == new[new.len() - i])
            .count();
        self.delete_text(block, pre, old.len() - post)?;
        let to = new.len() - post;
        if pre < to {
            self.run(Op::InsertText {
                block,
                at: pre,
                text: new[pre..to].iter().collect(),
                spans: spans::extract(&marks, pre, to),
            })?;
        }
        self.set_spans_op(block, marks)?;
        kind.aligns.clone_from(&grid.aligns);
        self.set_kind_op(block, BlockKind::Table(kind))?;
        Ok(start)
    }

    /// Fills a table's cells from the caret's on, growing the grid to hold them all. The caret goes to the
    /// end of the last cell filled.
    fn fill_cells(&mut self, caret: Pos, pasted: Vec<Vec<Cell>>) -> Result<Pos, OpError> {
        let (row, col) = table::cell_at(&self.block(caret.block)?.text, caret.offset);
        let mut grid = self.grid(caret.block)?;
        let wide = pasted.iter().map(Vec::len).max().unwrap_or(0);
        let rows = grid.rows.len().max(row + pasted.len());
        grid.rows.resize(rows, Vec::new());
        grid.fit(grid.cols().max(col + wide));
        let (mut last, mut len) = ((row, col), 0);
        for (r, line) in pasted.into_iter().enumerate() {
            for (c, cell) in line.into_iter().enumerate() {
                last = (row + r, col + c);
                len = char_len(&cell.text);
                grid.rows[last.0][last.1] = cell;
            }
        }
        let start = self.put_grid(caret.block, &grid, last)?;
        Ok(Pos::new(caret.block, start + len))
    }

    /// Pastes tab-separated text into the cells from `caret` on. `None` when `caret` isn't in a table or the
    /// text has no tabs: it is inserted as text.
    pub(crate) fn paste_tabs(&mut self, caret: Pos, text: &str) -> Result<Option<Pos>, OpError> {
        if !text.contains(CELL_SEP) || as_table(self.block(caret.block)?).is_none() {
            return Ok(None);
        }
        let cells = tab_separated(text)
            .iter()
            .map(|row| row.iter().map(|c| Cell::plain(c)).collect())
            .collect();
        self.fill_cells(caret, cells).map(Some)
    }

    /// Pastes blocks into the cells from `caret` on: a table (or copied cells) gives its cells, anything
    /// else with it a row of its own. `None` when `caret` isn't in a table or `blocks` hold no cells.
    pub(crate) fn paste_cells(
        &mut self,
        caret: Pos,
        blocks: &[NewBlock],
    ) -> Result<Option<Pos>, OpError> {
        let has_cells = |b: &NewBlock| match b.kind {
            BlockKind::Table(_) => b.text.contains(table::is_sep),
            _ => b.kind.is_text() && b.text.contains(CELL_SEP),
        };
        if !blocks.iter().any(has_cells) || as_table(self.block(caret.block)?).is_none() {
            return Ok(None);
        }
        let mut rows = Vec::new();
        for b in blocks {
            if has_cells(b) {
                rows.extend(cells(&b.text, &b.spans));
            } else if !b.text.is_empty() {
                let spans = if b.kind.is_text() {
                    b.spans.clone()
                } else {
                    Vec::new()
                };
                rows.push(vec![Cell {
                    spans,
                    ..Cell::plain(&b.text)
                }]);
            }
        }
        self.fill_cells(caret, rows).map(Some)
    }

    /// Sets a table's caption (Markdown, one line) and label (`tbl:x`; the prefix is added when missing),
    /// as one undo step. Empty removes them.
    pub fn set_table_caption(
        &mut self,
        block: BlockId,
        caption: &str,
        label: &str,
        now: f64,
    ) -> Result<(), CaptionError> {
        let mut table = self
            .doc()
            .get(block)
            .and_then(as_table)
            .ok_or(CaptionError::NoTable)?
            .clone();
        let caption = caption.split_whitespace().collect::<Vec<_>>().join(" ");
        let changed = caption != table.caption;
        // A backslash before the label's braces would escape them.
        if caption.ends_with('\\') && (changed || !label.trim().is_empty())
            || changed && Attrs::split_trailing(&caption).is_some()
        {
            return Err(CaptionError::Caption);
        }
        let label = label.trim().trim_start_matches(['#', '@']);
        let id = if label.is_empty() {
            None
        } else if label.contains(':') {
            Some(label.to_owned())
        } else {
            Some(format!("{LABEL_PREFIX}{label}"))
        };
        if id != table.attrs.id
            && let Some(id) = &id
        {
            // A reference ends before final punctuation, so a label can't end with any.
            let name = id.strip_prefix(LABEL_PREFIX);
            if !name.is_some_and(|n| attrs::is_name(n) && n.ends_with(char::is_alphanumeric)) {
                return Err(CaptionError::Label);
            }
            let taken = |b: &Block| b.id != block && numbering::label_of(b).as_ref() == Some(id);
            if self.doc().blocks().iter().any(taken) {
                return Err(CaptionError::Duplicate);
            }
        }
        table.caption = caption;
        table.attrs.id = id;
        self.edit(EditKind::Other, now, |ed| {
            ed.set_kind_op(block, BlockKind::Table(table))?;
            Ok(ed.selection())
        });
        Ok(())
    }
}

/// Changes the grid. Returns the caret's new cell and its offset in it, or `None` when the table is gone.
fn change(grid: &mut Grid, action: TableAction, t: &Target) -> Option<(usize, usize, usize)> {
    let (rows, cols) = (grid.rows.len(), grid.cols());
    let (r0, r1) = (*t.rows.start(), (*t.rows.end()).min(rows - 1));
    let (c0, c1) = (*t.cols.start(), (*t.cols.end()).min(cols - 1));
    let end_of = |grid: &Grid, r: usize, c: usize| {
        let (r, c) = (r.min(grid.rows.len() - 1), c.min(grid.cols() - 1));
        Some((r, c, char_len(&grid.rows[r][c].text)))
    };
    let stay = Some((t.row, t.col, t.offset));
    match action {
        TableAction::RowAbove | TableAction::RowBelow => {
            let at = if action == TableAction::RowAbove {
                r0
            } else {
                r1 + 1
            };
            grid.rows.insert(at, vec![Cell::default(); cols]);
            Some((at, t.col, 0))
        }
        TableAction::ColumnLeft | TableAction::ColumnRight => {
            let at = if action == TableAction::ColumnLeft {
                c0
            } else {
                c1 + 1
            };
            grid.insert_column(at);
            Some((t.row, at, 0))
        }
        TableAction::DeleteRow => {
            grid.rows.drain(r0..=r1);
            if grid.rows.is_empty() {
                return None;
            }
            end_of(grid, r0, t.col)
        }
        TableAction::DeleteColumn => {
            if c1 + 1 - c0 == cols {
                return None;
            }
            grid.aligns.drain(c0..=c1);
            for r in &mut grid.rows {
                r.drain(c0..=c1);
            }
            end_of(grid, t.row, c0)
        }
        TableAction::MoveRowUp if r0 > 0 => {
            grid.rows[r0 - 1..=r1].rotate_left(1);
            Some((t.row - 1, t.col, t.offset))
        }
        TableAction::MoveRowDown if r1 + 1 < rows => {
            grid.rows[r0..=r1 + 1].rotate_right(1);
            Some((t.row + 1, t.col, t.offset))
        }
        TableAction::MoveColumnLeft if c0 > 0 => {
            grid.aligns[c0 - 1..=c1].rotate_left(1);
            for r in &mut grid.rows {
                r[c0 - 1..=c1].rotate_left(1);
            }
            Some((t.row, t.col - 1, t.offset))
        }
        TableAction::MoveColumnRight if c1 + 1 < cols => {
            grid.aligns[c0..=c1 + 1].rotate_right(1);
            for r in &mut grid.rows {
                r[c0..=c1 + 1].rotate_right(1);
            }
            Some((t.row, t.col + 1, t.offset))
        }
        TableAction::SortAscending | TableAction::SortDescending => {
            let down = action == TableAction::SortDescending;
            let body = std::mem::take(&mut grid.rows);
            let mut keyed: Vec<(usize, Key, Vec<Cell>)> = body
                .into_iter()
                .enumerate()
                .map(|(i, r)| (i, Key::of(&r[t.col].text), r))
                .collect();
            keyed[1..].sort_by(|a, b| a.1.cmp(&b.1, down));
            let row = keyed.iter().position(|(i, _, _)| *i == t.row);
            grid.rows = keyed.into_iter().map(|(_, _, r)| r).collect();
            Some((row.unwrap_or(t.row), t.col, t.offset))
        }
        _ => stay,
    }
}

/// What a cell sorts by.
#[derive(Debug, PartialEq)]
enum Key {
    Number(f64),
    Text(Vec<char>),
    Empty,
}

impl Key {
    fn of(text: &str) -> Key {
        let text = text.trim();
        if text.is_empty() {
            return Key::Empty;
        }
        match number(text) {
            Some(n) => Key::Number(n),
            None => Key::Text(text.chars().map(fold).collect()),
        }
    }

    /// Numbers before text; empty cells last, whichever the direction.
    fn cmp(&self, other: &Key, down: bool) -> Ordering {
        let order = match (self, other) {
            (Key::Empty, Key::Empty) => return Ordering::Equal,
            (Key::Empty, _) => return Ordering::Greater,
            (_, Key::Empty) => return Ordering::Less,
            (Key::Number(a), Key::Number(b)) => a.total_cmp(b),
            (Key::Number(_), Key::Text(_)) => Ordering::Less,
            (Key::Text(_), Key::Number(_)) => Ordering::Greater,
            (Key::Text(a), Key::Text(b)) => a.cmp(b),
        };
        if down { order.reverse() } else { order }
    }
}

/// The number a cell holds: `8.2`, `8,2`, `1 234,5`, `1,234.5`, `−3`, `12 %`, `1.5e-3`. A single comma or
/// point is a decimal one; when there are more, the last one is decimal only if it differs from the others.
fn number(text: &str) -> Option<f64> {
    let t = text.strip_suffix('%').unwrap_or(text);
    let t: String = t
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if c == '\u{2212}' { '-' } else { c })
        .collect();
    if !t.starts_with(|c: char| c.is_ascii_digit() || "+-.,".contains(c))
        || !t.contains(|c: char| c.is_ascii_digit())
    {
        return None;
    }
    let seps: Vec<(usize, char)> = t
        .char_indices()
        .filter(|(_, c)| matches!(c, '.' | ','))
        .collect();
    let decimal = match seps[..] {
        [] => None,
        [(i, _)] => Some(i),
        [.., (_, a), (i, b)] => (a != b).then_some(i),
    };
    let clean: String = t
        .char_indices()
        .filter_map(|(i, c)| match c {
            '.' | ',' if decimal == Some(i) => Some('.'),
            '.' | ',' => None,
            c => Some(c),
        })
        .collect();
    clean.parse().ok().filter(|n: &f64| n.is_finite())
}

/// Tab-separated text as rows of cells. As spreadsheets write it, a cell in double quotes can hold line
/// breaks and tabs, and a doubled quote stands for one.
fn tab_separated(text: &str) -> Vec<Vec<String>> {
    let mut rows = vec![Vec::new()];
    let mut rest = text.strip_suffix('\n').unwrap_or(text);
    loop {
        let (cell, after) = quoted(rest).unwrap_or_else(|| {
            let end = rest.find(table::is_sep).unwrap_or(rest.len());
            (rest[..end].to_owned(), &rest[end..])
        });
        if let Some(row) = rows.last_mut() {
            row.push(cell);
        }
        let mut chars = after.chars();
        match chars.next() {
            Some(ROW_SEP) => rows.push(Vec::new()),
            Some(_) => {}
            None => return rows,
        }
        rest = chars.as_str();
    }
}

/// A quoted cell at the start of `s`, when it needs its quotes, and what follows it.
fn quoted(s: &str) -> Option<(String, &str)> {
    let mut rest = s.strip_prefix('"')?;
    let mut out = String::new();
    loop {
        let end = rest.find('"')?;
        out.push_str(&rest[..end]);
        rest = &rest[end + 1..];
        match rest.strip_prefix('"') {
            Some(r) => {
                out.push('"');
                rest = r;
            }
            None => break,
        }
    }
    let needed = out.contains(|c| table::is_sep(c) || c == '"');
    (needed && (rest.is_empty() || rest.starts_with(table::is_sep))).then_some((out, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_with_either_decimal_sign() {
        for (text, n) in [
            ("8,2", 8.2),
            ("1 234,5", 1234.5),
            ("1,234,567", 1_234_567.0),
            ("1.234,5", 1234.5),
            ("\u{2212}3 %", -3.0),
            ("1.5e-3", 0.0015),
        ] {
            assert_eq!(number(text), Some(n), "{text}");
        }
        for text in ["-", "2 kg", "inf", "2026-07-01", "."] {
            assert_eq!(number(text), None, "{text}");
        }
    }

    #[test]
    fn quoted_cells_keep_their_line_breaks() {
        assert_eq!(
            tab_separated("a\t\"b\nc \"\"d\"\"\"\n\"e\" f\t\"g\"\n"),
            [["a", "b\nc \"d\""], ["\"e\" f", "\"g\""]]
        );
    }
}
