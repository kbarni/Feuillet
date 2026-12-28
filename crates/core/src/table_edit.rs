//! Commands that change a table's grid. Each one reads the table into cells, changes those, and writes back
//! the text that differs, so it is one undo step and marks stay with their cell. The grid stays rectangular:
//! here a merged cell is where it starts, and the places it covers are empty cells.

use std::cmp::Ordering;

use crate::attrs::{self, Attrs};
use crate::editor::Editor;
use crate::find::fold;
use crate::history::EditKind;
use crate::i18n::tr;
use crate::id::BlockId;
use crate::model::{Block, BlockKind, NewBlock};
use crate::numbering;
use crate::ops::{Op, OpError};
use crate::selection::{Pos, Selection};
use crate::spans::{self, Span};
use crate::table::{self, Align, Area, CELL_BREAK, CELL_SEP, ROW_SEP, Table};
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
    /// Makes one cell of those between the two ends of the selection, with the text of all of them.
    MergeCells,
    /// Undoes the merged cells the selection touches; the text stays in the first cell of each.
    SplitCells,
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
    merged: Vec<Area>,
}

impl Grid {
    fn of(text: &str, marks: &[Span], t: &Table) -> Grid {
        let mut rows = cells(text, marks);
        let places = t.places(&rows);
        let cols = places.iter().flatten().map(Area::right).max().unwrap_or(1);
        if !t.merged.is_empty() {
            for (row, places) in rows.iter_mut().zip(&places) {
                let mut wide = vec![Cell::default(); cols];
                for (cell, place) in std::mem::take(row).into_iter().zip(places) {
                    wide[place.col] = cell;
                }
                *row = wide;
            }
        }
        let mut g = Grid {
            rows,
            aligns: t.aligns.clone(),
            merged: t.merged.clone(),
        };
        g.fit(cols);
        g
    }

    /// The place of the cell at `(row, col)`, which may start before.
    fn area_at(&self, row: usize, col: usize) -> Area {
        let merged = self.merged.iter().find(|a| a.contains(row, col));
        merged.copied().unwrap_or(Area::cell(row, col))
    }

    /// `area` with the whole of the merged cells it touches.
    fn whole(&self, mut area: Area) -> Area {
        loop {
            let touched = self.merged.iter().filter(|a| a.overlaps(&area));
            let wider = touched.fold(area, |all, a| all.union(a));
            if wider == area {
                return area;
            }
            area = wider;
        }
    }

    /// The rows `from..to`, and those tied to them by merged cells.
    fn row_group(&self, from: usize, to: usize) -> (usize, usize) {
        let all = |row, rows| Area {
            row,
            col: 0,
            rows,
            cols: self.cols(),
        };
        let a = self.whole(all(from, to - from));
        (a.row, a.bottom())
    }

    fn column_group(&self, from: usize, to: usize) -> (usize, usize) {
        let all = |col, cols| Area {
            row: 0,
            col,
            rows: self.rows.len(),
            cols,
        };
        let a = self.whole(all(from, to - from));
        (a.col, a.right())
    }

    fn insert_row(&mut self, at: usize) {
        self.rows.insert(at, vec![Cell::default(); self.cols()]);
        for a in &mut self.merged {
            if a.row >= at {
                a.row += 1;
            } else if a.bottom() > at {
                a.rows += 1;
            }
        }
    }

    /// Deletes the rows `from..to`. The text of a merged cell that goes on after them stays in it.
    fn delete_rows(&mut self, from: usize, to: usize) {
        for a in std::mem::take(&mut self.merged) {
            if a.row >= from && a.row < to && a.bottom() > to {
                self.rows[to][a.col] = std::mem::take(&mut self.rows[a.row][a.col]);
            }
            if let Some((row, rows)) = left_of(a.row, a.bottom(), from, to) {
                self.merged.push(Area { row, rows, ..a });
            }
        }
        self.rows.drain(from..to);
    }

    /// Deletes the columns `from..to`, in the same way.
    fn delete_columns(&mut self, from: usize, to: usize) {
        for a in std::mem::take(&mut self.merged) {
            if a.col >= from && a.col < to && a.right() > to {
                let row = &mut self.rows[a.row];
                row[to] = std::mem::take(&mut row[a.col]);
            }
            if let Some((col, cols)) = left_of(a.col, a.right(), from, to) {
                self.merged.push(Area { col, cols, ..a });
            }
        }
        self.aligns.drain(from..to);
        for r in &mut self.rows {
            r.drain(from..to);
        }
    }

    /// Exchanges the rows `a..b` and `b..c`, which no merged cell ties together.
    fn swap_rows(&mut self, a: usize, b: usize, c: usize) {
        self.rows[a..c].rotate_left(b - a);
        for m in &mut self.merged {
            m.row = swapped(m.row, a, b, c);
        }
    }

    fn swap_columns(&mut self, a: usize, b: usize, c: usize) {
        self.aligns[a..c].rotate_left(b - a);
        for r in &mut self.rows {
            r[a..c].rotate_left(b - a);
        }
        for m in &mut self.merged {
            m.col = swapped(m.col, a, b, c);
        }
    }

    /// Makes one cell of `area`. Returns where the text of the cell at `(row, col)` starts in it.
    fn merge(&mut self, area: Area, (row, col): (usize, usize)) -> usize {
        let mut all = Cell::default();
        let mut found = 0;
        let rows = self.rows.iter_mut().enumerate();
        for (r, cells) in rows.take(area.bottom()).skip(area.row) {
            let cells = cells.iter_mut().enumerate();
            for (c, cell) in cells.take(area.right()).skip(area.col) {
                let cell = std::mem::take(cell);
                if !cell.text.is_empty() && !all.text.is_empty() {
                    all.text.push(CELL_BREAK);
                }
                let n = char_len(&all.text);
                if (r, c) == (row, col) {
                    found = n;
                }
                let shift = |s: Span| Span::new(s.start + n, s.end + n, s.mark);
                all.spans.extend(cell.spans.into_iter().map(shift));
                all.text.push_str(&cell.text);
            }
        }
        self.rows[area.row][area.col] = all;
        self.merged.retain(|a| !a.overlaps(&area));
        self.merged.push(area);
        found
    }

    /// Puts the merged cells in order and takes out the rows and columns where no cell starts: nobody can
    /// see them, and they have no form in a file. Returns the place of the cell that was at `at`.
    fn tidy(&mut self, at: (usize, usize)) -> (usize, usize) {
        let start = self.area_at(at.0, at.1);
        let (mut row, mut col) = (start.row, start.col);
        if self.merged.is_empty() {
            return (row, col);
        }
        for r in (1..self.rows.len()).rev() {
            if (0..self.cols()).all(|c| self.area_at(r, c).row < r) {
                self.delete_rows(r, r + 1);
                row -= usize::from(row > r);
            }
        }
        for c in (1..self.cols()).rev() {
            if (0..self.rows.len()).all(|r| self.area_at(r, c).col < c) {
                self.delete_columns(c, c + 1);
                col -= usize::from(col > c);
            }
        }
        self.merged.retain(Area::is_merged);
        self.merged.sort_by_key(|a| (a.row, a.col));
        (row, col)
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
        for a in &mut self.merged {
            if a.col >= at {
                a.col += 1;
            } else if a.right() > at {
                a.cols += 1;
            }
        }
    }

    /// The text and marks of the block, and the offset where cell `(row, col)` starts.
    fn join(&self, at: (usize, usize)) -> (String, Vec<Span>, usize) {
        let (mut text, mut marks) = (String::new(), Vec::new());
        let (mut n, mut start) = (0, 0);
        for (r, row) in self.rows.iter().enumerate() {
            let mut first = true;
            for (c, cell) in row.iter().enumerate() {
                let area = self.area_at(r, c);
                if (area.row, area.col) != (r, c) {
                    continue;
                }
                if (r, c) != (0, 0) {
                    text.push(if first { ROW_SEP } else { CELL_SEP });
                    n += 1;
                }
                first = false;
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

/// What is left of `start..end` (as a start and a length) without `from..to`; `None` for nothing.
fn left_of(start: usize, end: usize, from: usize, to: usize) -> Option<(usize, usize)> {
    let after = |x: usize| {
        if x <= from {
            x
        } else {
            x.max(to) - (to - from)
        }
    };
    let (a, b) = (after(start), after(end));
    (a < b).then_some((a, b - a))
}

/// Where `x` goes when `a..b` and `b..c` are exchanged.
fn swapped(x: usize, a: usize, b: usize, c: usize) -> usize {
    if (a..b).contains(&x) {
        x + (c - b)
    } else if (b..c).contains(&x) {
        x - (b - a)
    } else {
        x
    }
}

/// A table block from its cells, each a text and its marks. Every row has a cell for every column; those a
/// merged cell of `t` covers are left out.
pub fn table_of(rows: Vec<Vec<(String, Vec<Span>)>>, mut t: Table) -> NewBlock {
    let cell = |(text, spans)| Cell { text, spans };
    let row = |r: Vec<_>| r.into_iter().map(cell).collect();
    let mut grid = Grid {
        rows: rows.into_iter().map(row).collect(),
        aligns: std::mem::take(&mut t.aligns),
        merged: Vec::new(),
    };
    if grid.rows.is_empty() {
        grid.rows.push(Vec::new());
    }
    let cols = grid.rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
    grid.fit(cols);
    for a in t.merged {
        let inside = a.bottom() <= grid.rows.len() && a.right() <= cols;
        if inside && a.is_merged() && !grid.merged.iter().any(|b| b.overlaps(&a)) {
            grid.merged.push(a);
        }
    }
    grid.tidy((0, 0));
    let (text, spans, _) = grid.join((0, 0));
    (t.aligns, t.merged) = (grid.aligns, grid.merged);
    NewBlock::new(BlockKind::Table(t), text).spans(spans)
}

/// A table without its merged cells: their text is in the first of the cells they covered.
pub fn unmerged(b: &NewBlock) -> NewBlock {
    let mut b = b.clone();
    if let BlockKind::Table(t) = &mut b.kind
        && !t.merged.is_empty()
    {
        let mut grid = Grid::of(&b.text, &b.spans, t);
        grid.merged.clear();
        t.merged.clear();
        (b.text, b.spans, _) = grid.join((0, 0));
    }
    b
}

/// Part of a table with merged cells as text, for copying: with every column of its rows, so that what is
/// pasted elsewhere stays under its header.
pub(crate) fn part_as_text(b: &NewBlock, from: (usize, usize), to: (usize, usize)) -> NewBlock {
    let mut out = NewBlock::new(BlockKind::Paragraph, "");
    let BlockKind::Table(t) = &b.kind else {
        return out;
    };
    let mut grid = Grid::of(&b.text, &b.spans, t);
    grid.merged.clear();
    grid.rows.truncate(to.0 + 1);
    if let Some(last) = grid.rows.last_mut() {
        last.truncate(to.1 + 1);
    }
    grid.rows.drain(..from.0);
    if let Some(first) = grid.rows.first_mut() {
        first.drain(..from.1.min(first.len()));
    }
    (out.text, out.spans, _) = grid.join((0, 0));
    out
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
    area: Area,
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
        let a = as_table(b)?.place_of(&b.text, head.offset);
        Some((b.id, a.row, a.col))
    }

    /// The table the caret is in, and the rows and columns its commands act on: from one end of the
    /// selection to the other, with the whole of the merged cells between them.
    pub fn table_area(&self) -> Option<(BlockId, Area)> {
        let sel = self.selection();
        let b = self.doc().get(sel.head.block)?;
        let t = as_table(b)?;
        let head = t.place_of(&b.text, sel.head.offset);
        let anchor = if sel.anchor.block == b.id {
            t.place_of(&b.text, sel.anchor.offset)
        } else {
            head
        };
        let area = head.union(&anchor);
        if t.merged.is_empty() {
            return Some((b.id, area));
        }
        Some((b.id, Grid::of(&b.text, &b.spans, t).whole(area)))
    }

    /// Why a table command would do nothing here, for the user; `None` when it works.
    pub fn table_refusal(&self, action: TableAction) -> Option<&'static str> {
        let (block, area) = self.table_area()?;
        let t = as_table(self.doc().get(block)?)?;
        match action {
            TableAction::MergeCells if !area.is_merged() || t.merged.contains(&area) => {
                Some(tr("Select from one cell to another to merge them."))
            }
            TableAction::SplitCells if !t.merged.iter().any(|a| a.overlaps(&area)) => {
                Some(tr("There is no merged cell here."))
            }
            _ => None,
        }
    }

    fn table_target(&self) -> Option<Target> {
        let (block, row, col) = self.table_cell()?;
        let (_, area) = self.table_area()?;
        let head = self.selection().head;
        Some(Target {
            block,
            area,
            row,
            col,
            offset: head.offset - self.cell_bounds(head).0,
        })
    }

    /// Runs a table command. Returns false (and does nothing) when the caret isn't in a table.
    pub fn table_action(&mut self, action: TableAction, now: f64) -> bool {
        let Some(t) = self.table_target() else {
            return false;
        };
        match action {
            _ if self.table_refusal(action).is_some() => {}
            TableAction::NextCell | TableAction::PreviousCell => {
                self.go_to_cell(&t, action == TableAction::NextCell, now);
            }
            TableAction::Align(a) => {
                self.edit(EditKind::Other, now, |ed| {
                    let mut grid = ed.grid(t.block)?;
                    if let Some(cols) = grid.aligns.get_mut(t.area.col..t.area.right()) {
                        cols.fill(a);
                    }
                    ed.put_grid(t.block, &mut grid, (t.row, t.col))?;
                    Ok(ed.selection())
                });
            }
            _ => {
                self.edit(EditKind::Other, now, |ed| {
                    let mut grid = ed.grid(t.block)?;
                    match change(&mut grid, action, &t) {
                        Some((row, col, offset)) => {
                            let start = ed.put_grid(t.block, &mut grid, (row, col))?;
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
                    let last = (grid.rows.len() - 1, 0);
                    let start = ed.put_grid(t.block, &mut grid, last)?;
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
        let t = as_table(b).ok_or(OpError::Mismatch)?;
        let here = t.place_of(&b.text, caret.offset);
        let grid = table::grid(&b.text);
        if here.bottom() < grid.len() {
            let places = t.places(&grid).into_iter().flatten();
            let below = places
                .zip(grid.iter().flatten())
                .find(|(a, _)| a.contains(here.bottom(), here.col));
            let to = below.map_or(caret.offset, |(_, c)| c.end);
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
        Ok(Grid::of(&b.text, &b.spans, t))
    }

    /// Writes a changed grid back: only the text between the first and last difference. Returns the offset
    /// where cell `at` starts.
    fn put_grid(
        &mut self,
        block: BlockId,
        grid: &mut Grid,
        at: (usize, usize),
    ) -> Result<usize, OpError> {
        let at = grid.tidy(at);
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
        kind.merged.clone_from(&grid.merged);
        self.set_kind_op(block, BlockKind::Table(kind))?;
        Ok(start)
    }

    /// Fills a table's cells from the caret's on, growing the grid to hold them all. The caret goes to the
    /// end of the last cell filled.
    fn fill_cells(&mut self, caret: Pos, pasted: Vec<Vec<Cell>>) -> Result<Pos, OpError> {
        let b = self.block(caret.block)?;
        let t = as_table(b).ok_or(OpError::Mismatch)?;
        let Area { row, col, .. } = t.place_of(&b.text, caret.offset);
        let mut grid = self.grid(caret.block)?;
        let wide = pasted.iter().map(Vec::len).max().unwrap_or(0);
        let rows = grid.rows.len().max(row + pasted.len());
        grid.rows.resize(rows, Vec::new());
        grid.fit(grid.cols().max(col + wide));
        // Each pasted cell needs a place of its own.
        let area = Area {
            row,
            col,
            rows: pasted.len(),
            cols: wide,
        };
        grid.merged.retain(|a| !a.overlaps(&area));
        let (mut last, mut len) = ((row, col), 0);
        for (r, line) in pasted.into_iter().enumerate() {
            for (c, cell) in line.into_iter().enumerate() {
                last = (row + r, col + c);
                len = char_len(&cell.text);
                grid.rows[last.0][last.1] = cell;
            }
        }
        let start = self.put_grid(caret.block, &mut grid, last)?;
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
            if let (true, BlockKind::Table(t)) = (has_cells(b), &b.kind) {
                rows.extend(Grid::of(&b.text, &b.spans, t).rows);
            } else if has_cells(b) {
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
    let (r0, r1) = (t.area.row, t.area.bottom().min(rows));
    let (c0, c1) = (t.area.col, t.area.right().min(cols));
    let end_of = |grid: &Grid, r: usize, c: usize| {
        let a = grid.area_at(r.min(grid.rows.len() - 1), c.min(grid.cols() - 1));
        let text = &grid.rows[a.row][a.col].text;
        Some((a.row, a.col, char_len(text)))
    };
    let stay = Some((t.row, t.col, t.offset));
    match action {
        TableAction::RowAbove | TableAction::RowBelow => {
            let at = if action == TableAction::RowAbove {
                r0
            } else {
                r1
            };
            grid.insert_row(at);
            Some((at, t.col, 0))
        }
        TableAction::ColumnLeft | TableAction::ColumnRight => {
            let at = if action == TableAction::ColumnLeft {
                c0
            } else {
                c1
            };
            grid.insert_column(at);
            Some((t.row, at, 0))
        }
        TableAction::DeleteRow => {
            if r1 - r0 == rows {
                return None;
            }
            grid.delete_rows(r0, r1);
            end_of(grid, r0, t.col)
        }
        TableAction::DeleteColumn => {
            if c1 - c0 == cols {
                return None;
            }
            grid.delete_columns(c0, c1);
            end_of(grid, t.row, c0)
        }
        TableAction::MoveRowUp | TableAction::MoveRowDown => {
            let (from, to) = grid.row_group(r0, r1);
            let (a, b, c) = if action == TableAction::MoveRowUp && from > 0 {
                (grid.row_group(from - 1, from).0, from, to)
            } else if action == TableAction::MoveRowDown && to < rows {
                (from, to, grid.row_group(to, to + 1).1)
            } else {
                return stay;
            };
            grid.swap_rows(a, b, c);
            Some((swapped(t.row, a, b, c), t.col, t.offset))
        }
        TableAction::MoveColumnLeft | TableAction::MoveColumnRight => {
            let (from, to) = grid.column_group(c0, c1);
            let (a, b, c) = if action == TableAction::MoveColumnLeft && from > 0 {
                (grid.column_group(from - 1, from).0, from, to)
            } else if action == TableAction::MoveColumnRight && to < cols {
                (from, to, grid.column_group(to, to + 1).1)
            } else {
                return stay;
            };
            grid.swap_columns(a, b, c);
            Some((t.row, swapped(t.col, a, b, c), t.offset))
        }
        TableAction::SortAscending | TableAction::SortDescending => {
            let row = sort(grid, t.col, action == TableAction::SortDescending);
            Some((row(t.row), t.col, t.offset))
        }
        TableAction::MergeCells => {
            let start = grid.merge(t.area, (t.row, t.col));
            Some((r0, c0, start + t.offset))
        }
        TableAction::SplitCells => {
            grid.merged.retain(|a| !a.overlaps(&t.area));
            stay
        }
        _ => stay,
    }
}

/// Sorts the rows under the header by a column. Rows that share a merged cell stay together, and are sorted
/// by the first of them. Returns where each row went.
fn sort(grid: &mut Grid, col: usize, down: bool) -> impl Fn(usize) -> usize + use<> {
    let mut groups: Vec<(Key, usize, usize)> = Vec::new();
    let mut at = grid.row_group(0, 1).1;
    let mut order: Vec<usize> = (0..at).collect();
    while at < grid.rows.len() {
        let (_, end) = grid.row_group(at, at + 1);
        let a = grid.area_at(at, col);
        groups.push((Key::of(&grid.rows[a.row][a.col].text), at, end));
        at = end;
    }
    groups.sort_by(|a, b| a.0.cmp(&b.0, down));
    order.extend(groups.iter().flat_map(|(_, from, to)| *from..*to));
    let mut to = vec![0; order.len()];
    for (new, old) in order.iter().enumerate() {
        to[*old] = new;
    }
    let mut rows = std::mem::take(&mut grid.rows);
    grid.rows = order
        .iter()
        .map(|old| std::mem::take(&mut rows[*old]))
        .collect();
    for a in &mut grid.merged {
        a.row = to[a.row];
    }
    move |row| to.get(row).copied().unwrap_or(row)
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
