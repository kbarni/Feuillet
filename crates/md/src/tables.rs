//! GFM tables, with a Pandoc caption line below (`: Caption {#tbl:x}`). Those with merged cells are in
//! [`crate::grid`].

use comrak::nodes::{AstNode, NodeValue, TableAlignment};
use feuillet_core::table::{self, Align, CELL_SEP, ROW_SEP, Table};
use feuillet_core::{Attrs, BlockKind, NewBlock, Span, spans};

use crate::parse::{InlineWriter, Source};
use crate::write::cell;

/// Reads a table node. `None` when writing it back would change what it holds (more cells in a row than
/// columns, source the cells can't keep…): it stays raw.
pub fn read<'a>(node: &'a AstNode<'a>, src: &Source<'_>) -> Option<NewBlock> {
    let NodeValue::Table(info) = node.data().value.clone() else {
        return None;
    };
    let pos = node.data().sourcepos;
    let source = src.lines(pos.start.line, pos.end.line);
    let cols = info.num_columns;
    // GFM drops the cells of a row past the last column.
    if cols == 0 || source.split('\n').any(|l| pipes(l) > cols + 1) {
        return None;
    }
    let mut text = String::new();
    let mut marks: Vec<Span> = Vec::new();
    let mut len = 0;
    for (r, row) in node.children().enumerate() {
        if r > 0 {
            text.push(ROW_SEP);
            len += 1;
        }
        let cells: Vec<_> = row.children().collect();
        for c in 0..cols {
            if c > 0 {
                text.push(CELL_SEP);
                len += 1;
            }
            let Some(cell) = cells.get(c) else { continue };
            let (t, s) = read_cell(cell, src);
            marks.extend(
                s.into_iter()
                    .map(|s| Span::new(s.start + len, s.end + len, s.mark)),
            );
            len += t.chars().count();
            text.push_str(&t);
        }
    }
    spans::normalize(&mut marks);
    let aligns = info
        .alignments
        .iter()
        .map(|a| match a {
            TableAlignment::None => Align::None,
            TableAlignment::Left => Align::Left,
            TableAlignment::Center => Align::Center,
            TableAlignment::Right => Align::Right,
        })
        .collect();
    let block = NewBlock::new(
        BlockKind::Table(Table {
            aligns,
            ..Table::default()
        }),
        text,
    )
    .spans(marks);
    Some(block)
}

/// Unescaped pipes of a row, counting the ones at the edges even when left out.
fn pipes(line: &str) -> usize {
    let line = line.trim();
    let mut escaped = false;
    let mut n = 0;
    let mut last = false;
    for c in line.chars() {
        last = c == '|' && !escaped;
        n += usize::from(last);
        escaped = c == '\\' && !escaped;
    }
    n + usize::from(!line.starts_with('|')) + usize::from(!last)
}

fn read_cell<'a>(cell: &'a AstNode<'a>, src: &Source<'_>) -> (String, Vec<Span>) {
    let mut w = InlineWriter::for_cell();
    for child in cell.children() {
        w.node(child, src);
    }
    let text = w.text.replace([CELL_SEP, ROW_SEP], " ");
    let mut marks = w.spans;
    spans::normalize(&mut marks);
    (text, marks)
}

/// The caption line under a table: `: Caption {#tbl:x}`.
pub fn read_caption(source: &str) -> Option<(String, Attrs)> {
    let t = source.strip_prefix(':')?;
    if !t.starts_with([' ', '\t']) || t.trim().is_empty() || t.contains('\n') {
        return None;
    }
    // A backslash is kept as written, as in the formula `$\mu$`; just before braces it escapes them.
    let split = Attrs::split_trailing(t.trim()).filter(|(text, _)| !text.ends_with('\\'));
    Some(match split {
        Some((text, attrs)) => (text.to_owned(), attrs),
        None => (t.trim().to_owned(), Attrs::default()),
    })
}

/// Writes a table with its caption: a GFM one, or a grid when it has merged cells.
pub fn write(t: &Table, text: &str, marks: &[Span]) -> String {
    let mut out = if t.merged.is_empty() {
        pipe_table(t, text, marks)
    } else {
        crate::grid::write(t, text, marks)
    };
    let caption = t.caption.replace('\n', " ");
    let caption = caption.trim();
    if !caption.is_empty() || !t.attrs.is_empty() {
        out.push_str("\n\n:");
        for part in [caption, &t.attrs.to_string()] {
            if !part.is_empty() {
                out.push(' ');
                out.push_str(part);
            }
        }
    }
    out
}

/// A GFM table: columns padded to the same width, so the source reads as a table too.
fn pipe_table(t: &Table, text: &str, marks: &[Span]) -> String {
    let chars: Vec<char> = text.chars().collect();
    let rows: Vec<Vec<String>> = table::grid(text)
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|c| {
                    let t: String = chars[c.clone()].iter().collect();
                    cell(&t, &spans::extract(marks, c.start, c.end))
                })
                .collect()
        })
        .collect();
    let cols = rows
        .iter()
        .map(Vec::len)
        .max()
        .unwrap_or(1)
        .max(t.aligns.len());
    let width = |s: &str| s.chars().count();
    let widths: Vec<usize> = (0..cols)
        .map(|c| {
            rows.iter()
                .filter_map(|r| r.get(c))
                .map(|s| width(s))
                .max()
                .unwrap_or(0)
                .max(1)
        })
        .collect();
    let mut out = String::new();
    for (i, row) in rows.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push('|');
        for (c, w) in widths.iter().enumerate() {
            let s = row.get(c).map_or("", String::as_str);
            out.push(' ');
            out.push_str(s);
            out.push_str(&" ".repeat(w - width(s)));
            out.push_str(" |");
        }
        if i == 0 {
            out.push_str("\n|");
            for (c, w) in widths.iter().enumerate() {
                let (l, r) = match t.aligns.get(c).copied().unwrap_or_default() {
                    Align::None => ("-", "-"),
                    Align::Left => (":", "-"),
                    Align::Center => (":", ":"),
                    Align::Right => ("-", ":"),
                };
                out.push_str(l);
                out.push_str(&"-".repeat(*w));
                out.push_str(r);
                out.push('|');
            }
        }
    }
    out
}
