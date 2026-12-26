//! Pictures in table cells. A table goes through a Markdown reader that keeps only a picture's description,
//! so each picture is replaced by a marker (its number between two private-use characters) before, and put
//! in its place in the flow after, as formulas are (see [`crate::math`]). Merged cells, which that reader
//! doesn't know either, go the same way: the table is read without them, with a marker in its first cell.

use std::sync::Arc;

use craft_flow::{Cell, FBlock, FTable, Flow, Img, Inline};
use feuillet_core::{Area, BlockKind, Mark, NewBlock, Table, spans, table, table_edit};

use crate::flow::pictures;
use crate::images::TEXT_WIDTH;
use crate::refs::replace;

const OPEN: char = '\u{e9a4}';
const CLOSE: char = '\u{e9a5}';
const MERGED: char = '\u{e9a6}';
const MERGED_END: char = '\u{e9a7}';
/// The room around the content of a cell, both sides together, in points.
const PADDING: f32 = 12.0;

/// The pictures found in the tables of a document.
#[derive(Default)]
pub struct Cells {
    /// Each with the path the document gives it, in the order of their numbers.
    pictures: Vec<(Img, String)>,
    /// The tables with merged cells, in the order of their numbers.
    merged: Vec<Table>,
    /// How many couldn't be loaded.
    pub missing: usize,
}

impl Cells {
    /// Takes the merged cells out of a table: see [`Cells::place`].
    pub fn split(&mut self, b: &mut NewBlock) {
        let BlockKind::Table(t) = &b.kind else { return };
        if t.merged.is_empty() {
            return;
        }
        let marker = format!("{MERGED}{}{MERGED_END}", self.merged.len());
        self.merged.push(t.clone());
        *b = table_edit::unmerged(b);
        replace(b, 0, 0, &marker);
    }

    /// Puts markers in place of a table's pictures, and the description of those that can't be loaded.
    pub fn extract(&mut self, b: &mut NewBlock, load: &dyn Fn(&str) -> Option<Vec<u8>>) {
        let cols = table::grid(&b.text).first().map_or(1, Vec::len).max(1);
        // Every column can hold a picture and the table still fits the page.
        let room = TEXT_WIDTH / cols as f32 - PADDING;
        // From the end, so the positions before stay right.
        for p in pictures(&b.text, &b.spans, load).into_iter().rev() {
            let with = match p.img {
                Some(mut img) => {
                    let scale = (room / img.w).min(1.0);
                    img.w *= scale;
                    img.h *= scale;
                    self.pictures.push((img, p.dest));
                    format!("{OPEN}{}{CLOSE}", self.pictures.len() - 1)
                }
                None => {
                    self.missing += 1;
                    p.alt
                }
            };
            replace(b, p.start, p.end, &with);
            let to = p.start + with.chars().count();
            b.spans = spans::with_mark(&b.spans, p.start, to, &Mark::Raw, false);
        }
    }

    /// Turns the markers in a flow into the pictures, and gives tables their merged cells back.
    pub fn place(&self, flow: &mut Flow) {
        if !self.merged.is_empty() {
            for b in &mut flow.blocks {
                if let FBlock::Table(t) = b
                    && let Some(n) = taken_marker(t)
                    && let Some(table) = self.merged.get(n)
                {
                    merge(t, table);
                }
            }
        }
        if self.pictures.is_empty() {
            return;
        }
        crate::math::replace(&mut flow.blocks, &mut |i| {
            let Inline::Text(text, fmt) = i else {
                return vec![i];
            };
            let mut out = Vec::new();
            let mut rest = text.as_str();
            while let Some((before, after)) = rest.split_once(OPEN) {
                let Some((marker, after)) = after.split_once(CLOSE) else {
                    break;
                };
                let Some((img, _)) = marker
                    .parse()
                    .ok()
                    .and_then(|n: usize| self.pictures.get(n))
                else {
                    break;
                };
                if !before.is_empty() {
                    out.push(Inline::Text(before.to_owned(), fmt.clone()));
                }
                out.push(Inline::Image(img.clone()));
                rest = after;
            }
            if !rest.is_empty() {
                out.push(Inline::Text(rest.to_owned(), fmt));
            }
            out
        });
    }

    /// Each picture's bytes and the path the document gives it.
    pub fn sources(&self) -> impl Iterator<Item = (Arc<Vec<u8>>, String)> + '_ {
        let source = |(img, dest): &(Img, String)| (img.data.clone(), dest.clone());
        self.pictures.iter().map(source)
    }
}

/// The number in the marker of a table's first cell, which is taken out.
fn taken_marker(t: &mut FTable) -> Option<usize> {
    let FBlock::Para(p) = t.rows.first_mut()?.first_mut()?.blocks.first_mut()? else {
        return None;
    };
    p.inlines.iter_mut().find_map(|i| {
        let Inline::Text(text, _) = i else {
            return None;
        };
        let (before, rest) = text.split_once(MERGED)?;
        let (n, after) = rest.split_once(MERGED_END)?;
        let n = n.parse().ok()?;
        *text = format!("{before}{after}");
        Some(n)
    })
}

/// Merges the cells of `t`, which has one for each place. The library's way: a cell over several columns
/// takes the place of all of them, and one over several rows has a covered cell in each row below.
fn merge(t: &mut FTable, table: &Table) {
    let header = table.header_rows();
    for (r, row) in t.rows.iter_mut().enumerate() {
        let cells = std::mem::take(row).into_iter().enumerate();
        for (c, cell) in cells {
            let area: Area = table.area_at(r, c);
            if area.col != c {
                continue;
            }
            row.push(Cell {
                colspan: area.cols as u32,
                rowspan: if area.row == r { area.rows as u32 } else { 1 },
                covered: area.row != r,
                header: r < header,
                ..cell
            });
        }
    }
}
