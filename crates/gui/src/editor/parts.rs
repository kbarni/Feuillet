//! How a block's text is laid out: one [`Part`] per galley (one for most blocks, one per cell in a table),
//! and the [`Map`] between offsets in the document and chars in the galley, which differ where an inline
//! element (a formula, a footnote reference, a wiki link…) is drawn as something else than its source.

use std::sync::Arc;

use egui::text::Galley;
use egui::{Rect, Vec2, pos2, vec2};
use feuillet_core::inline::Token;

use super::cell_image::CellPictures;
use super::math::MathPart;

/// An inline element drawn in its final form: chars `start..end` of the document's text take `shown` chars
/// of the galley, starting at `at`.
#[derive(Clone, Debug, PartialEq)]
pub struct Atom {
    pub start: usize,
    pub end: usize,
    pub at: usize,
    pub shown: usize,
    pub token: Token,
}

/// From document offsets to galley chars and back. Text outside atoms maps one to one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Map {
    /// Offset in the block of the part's first char.
    start: usize,
    atoms: Vec<Atom>,
    /// Chars of the galley before the text that aren't in the document ("Fig. 2 — ").
    lead: usize,
}

impl Map {
    pub fn new(start: usize, atoms: Vec<Atom>) -> Self {
        Self {
            start,
            atoms,
            lead: 0,
        }
    }

    /// The same text after `lead` chars that aren't in the document.
    pub fn after(self, lead: usize) -> Self {
        Self { lead, ..self }
    }

    /// Moves the part's place in the block by `by` chars.
    fn shift(&mut self, by: usize) {
        self.start += by;
        for a in &mut self.atoms {
            a.start += by;
            a.end += by;
        }
    }

    pub fn atoms(&self) -> &[Atom] {
        &self.atoms
    }

    /// The galley char for a document offset; inside an atom, the atom's start.
    pub fn shown(&self, offset: usize) -> usize {
        self.lead + self.shown_in_text(offset)
    }

    fn shown_in_text(&self, offset: usize) -> usize {
        match self.atoms.iter().rev().find(|a| a.start < offset) {
            Some(a) if offset < a.end => a.at,
            Some(a) => a.at + a.shown + (offset - a.end),
            None => offset.saturating_sub(self.start),
        }
    }

    /// The document offset for a galley char; inside an atom, its nearer end.
    pub fn offset(&self, shown: usize) -> usize {
        let shown = shown.saturating_sub(self.lead);
        match self.atoms.iter().rev().find(|a| a.at < shown) {
            Some(a) if shown < a.at + a.shown => {
                if (shown - a.at) * 2 < a.shown {
                    a.start
                } else {
                    a.end
                }
            }
            Some(a) => a.end + (shown - a.at - a.shown),
            None => self.start + shown,
        }
    }
}

/// A run of a block's text in its own galley.
#[derive(Clone, Debug)]
pub struct Part {
    /// The chars of the block's text it shows.
    pub start: usize,
    pub end: usize,
    /// Top-left corner of the galley, relative to the block's text corner.
    pub at: Vec2,
    /// The area the part answers to (a table cell with its padding), relative to the same corner.
    pub area: Rect,
    pub galley: Arc<Galley>,
    pub map: Map,
    /// The formulas drawn in it.
    pub math: MathPart,
    /// The pictures of a table cell.
    pub pictures: CellPictures,
}

impl Part {
    /// A part that is the whole of its area.
    pub fn new(start: usize, end: usize, at: Vec2, galley: Arc<Galley>, map: Map) -> Self {
        let area = Rect::from_min_size(at.to_pos2(), galley.size());
        Self {
            start,
            end,
            at,
            area,
            galley,
            map,
            math: MathPart::default(),
            pictures: CellPictures::default(),
        }
    }

    /// Moves the part `by` chars further in the block's text.
    pub fn shift(&mut self, by: usize) {
        self.start += by;
        self.end += by;
        self.map.shift(by);
    }

    /// Horizontal distance from `x` to the part.
    fn dx(&self, x: f32) -> f32 {
        (self.area.left() - x).max(x - self.area.right()).max(0.0)
    }
}

/// The part showing `offset`.
pub fn part_of(parts: &[Part], offset: usize) -> usize {
    parts.iter().rposition(|p| p.start <= offset).unwrap_or(0)
}

/// The part nearest to a point.
pub fn nearest(parts: &[Part], p: Vec2) -> usize {
    let p = pos2(p.x, p.y);
    let mut best = (f32::INFINITY, 0);
    for (i, part) in parts.iter().enumerate() {
        let d = part.area.distance_sq_to_pos(p);
        if d < best.0 {
            best = (d, i);
        }
    }
    best.1
}

/// The part above or below part `from`, or, when entering a block (`from` is `None`), its first or last
/// row of parts; the one closest to `x`.
pub fn vertical(parts: &[Part], from: Option<usize>, down: bool, x: f32) -> Option<usize> {
    let limit = from.map(|i| {
        let a = parts[i].area;
        if down { a.bottom() } else { a.top() }
    });
    let row = |p: &Part| if down { p.area.top() } else { -p.area.bottom() };
    parts
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            limit.is_none_or(|l| {
                if down {
                    p.area.top() >= l - 1.0
                } else {
                    p.area.bottom() <= l + 1.0
                }
            })
        })
        .min_by(|(_, a), (_, b)| row(a).total_cmp(&row(b)).then(a.dx(x).total_cmp(&b.dx(x))))
        .map(|(i, _)| i)
}

/// Selection rectangles for the document chars `from..to` of a part, relative to the block's text corner.
/// `newline` adds a sliver of that width after the last row, to show that the block break is selected.
pub fn selection_rects(part: &Part, from: usize, to: usize, newline: Option<f32>) -> Vec<Rect> {
    let (from, to) = (from.max(part.start), to.min(part.end));
    if from > to {
        return Vec::new();
    }
    let (from, to) = (part.map.shown(from), part.map.shown(to));
    let galley = &part.galley;
    let mut out = Vec::new();
    let mut start = 0;
    let last = galley.rows.len().saturating_sub(1);
    for (ri, row) in galley.rows.iter().enumerate() {
        let len = row.char_count_excluding_newline().0;
        let end = start + len;
        let (a, b) = (from.max(start), to.min(end));
        let extra = if ri == last {
            newline.unwrap_or(0.0)
        } else {
            0.0
        };
        if a < b || (a == b && extra > 0.0 && b == end) {
            let x = |i: usize| row.pos.x + row.x_offset(egui::text::CharIndex(i - start));
            let r = Rect::from_x_y_ranges(x(a)..=x(b) + extra, row.min_y()..=row.max_y());
            out.push(r.translate(vec2(part.at.x, part.at.y)));
        }
        start += row.char_count_including_newline().0;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_around_an_atom_map_both_ways() {
        // "ab[^12]cd" shown as "ab1cd", in a part starting at offset 10.
        let map = Map::new(
            10,
            vec![Atom {
                start: 12,
                end: 17,
                at: 2,
                shown: 1,
                token: Token::Footnote { label: "12".into() },
            }],
        );
        for (offset, shown) in [(10, 0), (12, 2), (17, 3), (19, 5)] {
            assert_eq!(map.shown(offset), shown);
            assert_eq!(map.offset(shown), offset);
        }
        // An offset inside the source is shown at the element.
        assert_eq!(map.shown(14), 2);
    }

    #[test]
    fn text_after_a_number_starts_after_it() {
        let map = Map::new(0, Vec::new()).after(9);
        assert_eq!((map.shown(0), map.shown(4)), (9, 13));
        assert_eq!((map.offset(3), map.offset(9), map.offset(13)), (0, 0, 4));
    }

    #[test]
    fn an_element_shown_as_nothing_keeps_the_offsets_after_it() {
        let map = Map::new(
            0,
            vec![Atom {
                start: 3,
                end: 8,
                at: 3,
                shown: 0,
                token: Token::Attrs(Default::default()),
            }],
        );
        assert_eq!(map.shown(8), 3);
        assert_eq!(map.offset(4), 9);
    }
}
