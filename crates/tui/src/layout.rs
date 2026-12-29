//! Lays a block out in lines of terminal cells. Every glyph knows which characters of the block's text it
//! stands for, so the caret, the mouse and highlights all go through the same table. An inline element
//! (a link, a formula) is drawn in its final form, and as its source while the caret is on it.

use std::ops::Range;

use feuillet_core::i18n::tr;
use feuillet_core::inline::{self, Found, Token, Wiki};
use feuillet_core::labels::shown;
use feuillet_core::numbering::{Numbers, label_of};
use feuillet_core::table::{self, Align, Area, CELL_BREAK, Table};
use feuillet_core::{Block, BlockKind, Family, Mark, code};
use feuillet_interop::bibliography::{Bibliography, Shown, text_of};
use unicode_segmentation::UnicodeSegmentation as _;
use unicode_width::UnicodeWidthStr as _;

use crate::pictures::{Frame, Pictures};
use crate::theme::Look;

/// Columns a tab takes in source.
const TAB: usize = 4;

/// What a glyph shows: nearly always one character.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sym {
    Char(char),
    Cluster(Box<str>),
}

/// A character as the reader sees it, over the chars `start..end` of the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Glyph {
    pub sym: Sym,
    pub width: u8,
    /// Ends its line.
    line_break: bool,
    pub start: usize,
    pub end: usize,
    pub look: Look,
}

/// A run of text on one line: the whole line, or one cell's part of it in a table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seg {
    /// The column it starts at.
    pub x: usize,
    pub start: usize,
    pub end: usize,
    pub glyphs: Vec<Glyph>,
    /// The text goes on in the next line without a break in the document.
    pub wrapped: bool,
}

/// Something drawn that isn't in the text: a bullet, a border.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deco {
    pub x: usize,
    pub text: String,
    pub look: Look,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub segs: Vec<Seg>,
    pub deco: Vec<Deco>,
}

/// What a block's layout depends on, besides the block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub width: usize,
    /// The number of a numbered item.
    pub ordinal: Option<usize>,
    /// Chars whose inline element shows its source: where the caret is.
    pub reveal: Option<usize>,
    pub folded: bool,
    /// The caret is in it: an empty block says what can be typed.
    pub hint: bool,
}

impl Seg {
    /// The column of a position in the text.
    pub fn column(&self, offset: usize) -> usize {
        let before = self.glyphs.iter().take_while(|g| g.start < offset);
        self.x + before.map(|g| usize::from(g.width)).sum::<usize>()
    }

    /// The position nearest to a column.
    pub fn offset_at(&self, x: usize) -> usize {
        let mut at = self.x;
        for g in &self.glyphs {
            let w = usize::from(g.width);
            if x < at + w {
                return if x - at.min(x) < w.div_ceil(2) {
                    g.start
                } else {
                    g.end
                };
            }
            at += w;
        }
        self.last()
    }

    /// The last position that is drawn on this line: the end of a wrapped line is the start of the next.
    pub fn last(&self) -> usize {
        match self.glyphs.last() {
            Some(g) if self.wrapped => g.start.max(self.start),
            _ => self.end,
        }
    }

    pub fn width(&self) -> usize {
        self.glyphs.iter().map(|g| usize::from(g.width)).sum()
    }
}

fn deco(x: usize, text: impl Into<String>, look: Look) -> Deco {
    Deco {
        x,
        text: text.into(),
        look,
    }
}

/// The columns a text takes.
pub fn width(text: &str) -> usize {
    text.width()
}

fn look_of(mark: &Mark) -> Look {
    match mark {
        Mark::Bold => Look::BOLD,
        Mark::Italic => Look::ITALIC,
        Mark::Underline => Look::UNDERLINE,
        Mark::Strike => Look::STRIKE,
        Mark::Code => Look::CODE,
        Mark::Highlight => Look::HIGHLIGHT,
        Mark::Link(_) => Look::LINK,
        Mark::Raw => Look::WEAK,
    }
}

/// The glyphs of `text`. `at` gives the chars and the look of the one numbered `i` in it.
fn push_glyphs(
    out: &mut Vec<Glyph>,
    text: &str,
    at: impl Fn(usize, usize) -> (usize, usize, Look),
) {
    let mut i = 0;
    for g in text.graphemes(true) {
        let n = g.chars().count();
        let (start, end, look) = at(i, n);
        i += n;
        let mut chars = g.chars();
        let first = chars.next().unwrap_or(' ');
        let line_break = matches!(first, '\n' | '\r' | CELL_BREAK);
        let (sym, width) = if line_break {
            (Sym::Char(' '), 0)
        } else if first == '\t' {
            (Sym::Char(' '), TAB)
        } else if first.is_control() {
            // Never sent to the terminal: it would obey it.
            (Sym::Char('\u{fffd}'), 1)
        } else if chars.next().is_none() {
            (Sym::Char(first), g.width())
        } else {
            (Sym::Cluster(g.into()), g.width())
        };
        out.push(Glyph {
            sym,
            width: u8::try_from(width).unwrap_or(2),
            line_break,
            start,
            end,
            look,
        });
    }
}

/// The glyphs of a block's text, inline elements in their final form.
fn glyphs(b: &Block, base: Look, place: &Place, page: &Shared<'_>) -> Vec<Glyph> {
    let chars: Vec<char> = b.text.chars().collect();
    let mut looks = vec![base; chars.len()];
    for s in &b.spans {
        for l in &mut looks[s.start.min(chars.len())..s.end.min(chars.len())] {
            *l |= look_of(&s.mark);
        }
    }
    let mut out = Vec::with_capacity(chars.len());
    let plain = |out: &mut Vec<Glyph>, range: Range<usize>| {
        let text: String = chars[range.clone()].iter().collect();
        push_glyphs(out, &text, |i, n| {
            let s = range.start + i;
            (s, s + n, looks[s])
        });
    };
    let mut done = 0;
    let revealed = |f: &Found| place.reveal.is_some_and(|c| f.start <= c && c <= f.end);
    for f in inline::tokens(b) {
        if f.start < done || revealed(&f) {
            continue;
        }
        if matches!(&f.token, Token::Cite { source } if page.bibliography.shown(source).is_none()) {
            // The text as it is, with its own marks.
            continue;
        }
        plain(&mut out, done..f.start);
        let mut look = base;
        for s in b
            .spans
            .iter()
            .filter(|s| s.start <= f.start && f.end <= s.end)
        {
            if s.mark != Mark::Raw {
                look |= look_of(&s.mark);
            }
        }
        let mut text = shown(&f.token, page.numbers);
        look |= match &f.token {
            Token::Math { .. } => Look::MATH,
            Token::Footnote { .. } => {
                text = format!("[{text}]");
                Look::NOTE_NUMBER
            }
            Token::Wiki(w) if (page.missing)(w) => Look::MISSING,
            Token::Ref { label } if page.numbers.target(label).is_none() => Look::MISSING,
            Token::Wiki(_) | Token::Ref { .. } => Look::LINK,
            Token::Cite { source } => {
                let shown = page.bibliography.shown(source);
                text = text_of(source, shown).to_owned();
                match shown {
                    Some(Shown::Text(_)) => Look::LINK,
                    Some(Shown::Raised(_)) => {
                        text = format!("[{text}]");
                        Look::NOTE_NUMBER
                    }
                    Some(Shown::Unknown) => Look::MISSING,
                    None => base,
                }
            }
            Token::Comment { .. } => {
                text = format!("‹{text}›");
                Look::WEAK | Look::ITALIC
            }
            Token::Image { .. } | Token::Attrs(_) | Token::BlockId(_) => Look::WEAK,
        };
        push_glyphs(&mut out, &text, |_, _| (f.start, f.end, look));
        done = f.end;
    }
    plain(&mut out, done..chars.len());
    out
}

/// Breaks glyphs into lines at most `width` columns wide: after a space or a hyphen, or anywhere with
/// `anywhere` (source) and in a word longer than a line. `range` is what the glyphs are the text of.
fn wrap(
    glyphs: Vec<Glyph>,
    range: Range<usize>,
    x: usize,
    width: usize,
    anywhere: bool,
) -> Vec<Seg> {
    let width = width.max(2);
    let mut lines = Vec::new();
    let mut line = |start, end, glyphs, wrapped| {
        lines.push(Seg {
            x,
            start,
            end,
            glyphs,
            wrapped,
        });
    };
    let mut start = range.start;
    let mut cur: Vec<Glyph> = Vec::new();
    let mut used = 0;
    // How many glyphs of the line can stay if it is broken.
    let mut can_break = 0;
    for mut g in glyphs {
        if g.line_break {
            line(start, g.start, std::mem::take(&mut cur), false);
            (start, used, can_break) = (g.end, 0, 0);
            continue;
        }
        let space = g.sym == Sym::Char(' ') && !anywhere;
        if used + usize::from(g.width) > width && !cur.is_empty() {
            if space {
                // It hangs at the end of the line.
                g.width = 0;
            } else {
                let keep = if can_break > 0 { can_break } else { cur.len() };
                let rest = cur.split_off(keep);
                let next = rest.first().map_or(g.start, |r| r.start);
                line(start, next, std::mem::replace(&mut cur, rest), true);
                (start, can_break) = (next, 0);
                used = cur.iter().map(|g| usize::from(g.width)).sum();
            }
        }
        used += usize::from(g.width);
        let hyphen = g.sym == Sym::Char('-') && cur.last().is_some_and(is_letter);
        cur.push(g);
        if space || hyphen {
            can_break = cur.len();
        }
    }
    line(start, range.end, cur, false);
    lines
}

fn is_letter(g: &Glyph) -> bool {
    matches!(g.sym, Sym::Char(c) if c.is_alphanumeric())
}

/// What the layouts of a document's blocks share.
#[derive(Clone, Copy)]
pub struct Shared<'a> {
    pub numbers: &'a Numbers,
    /// Whether a link is known to lead nowhere.
    pub missing: &'a dyn Fn(&Wiki) -> bool,
    /// The frames of the pictures.
    pub pictures: &'a Pictures,
    /// What the citations show.
    pub bibliography: &'a Bibliography,
}

/// The name of a callout's kind: "Warning".
pub fn kind_name(kind: &str) -> String {
    let family = Family::of(kind);
    if kind.eq_ignore_ascii_case(family.key()) {
        return family_name(family).to_owned();
    }
    let mut chars = kind.chars();
    let first = chars.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(chars).collect()
}

fn family_name(f: Family) -> &'static str {
    match f {
        Family::Note => tr("Note"),
        Family::Info => tr("Info"),
        Family::Tip => tr("Tip"),
        Family::Warning => tr("Warning"),
        Family::Danger => tr("Danger"),
        Family::Success => tr("Success"),
        Family::Question => tr("Question"),
        Family::Quote => tr("Quote"),
        Family::Example => tr("Example"),
        Family::Abstract => tr("Abstract"),
    }
}

/// The lines of a block; at least one, with a place for the caret.
pub fn lay_out(b: &Block, place: &Place, page: &Shared<'_>) -> Vec<Line> {
    let len = b.char_len();
    // The lines of the text after a marker on the first one.
    let text = |base: Look, marker: Vec<Deco>, indent: usize| {
        let glyphs = glyphs(b, base, place, page);
        let wide = place.width.saturating_sub(indent);
        let segs = wrap(glyphs, 0..len, indent, wide, false);
        let mut lines: Vec<Line> = segs.into_iter().map(one).collect();
        lines[0].deco = marker;
        lines
    };
    let hint = |lines: &mut Vec<Line>, x: usize, what: &str| {
        if len == 0 {
            lines[0].deco.push(deco(x, what, Look::WEAK));
        }
    };
    match &b.kind {
        BlockKind::Paragraph => {
            let mut lines = text(Look::PLAIN, vec![], 0);
            if place.hint {
                hint(&mut lines, 1, tr("Type / for headings, lists, tables…"));
            }
            // A picture embedded alone in a paragraph.
            framed(page.pictures.frame(b, place.width), lines, place.width)
        }
        BlockKind::Heading(level) => {
            let look = match level {
                1 => Look::TITLE,
                2 => Look::HEADING,
                _ => Look::HEADING | Look::ITALIC,
            };
            let mut lines = text(look, vec![], 0);
            hint(&mut lines, 1, &format!("{} {level}", tr("Heading")));
            lines
        }
        BlockKind::ListItem { checked, .. } => {
            let level = usize::from(b.indent);
            let marker = match (checked, place.ordinal) {
                (Some(true), _) => "☑".to_owned(),
                (Some(false), _) => "☐".to_owned(),
                (None, Some(n)) => format!("{n}."),
                (None, None) => ["•", "◦", "▪"][level % 3].to_owned(),
            };
            let done = *checked == Some(true);
            let look = if done { Look::WEAK } else { Look::PLAIN };
            // A narrow window keeps some room for the text.
            let x = (level * 3).min(place.width / 2);
            let indent = x + width(&marker) + 1;
            text(look, vec![deco(x, marker, Look::PLAIN)], indent)
        }
        BlockKind::Quote => {
            let mut lines = text(Look::ITALIC, vec![], 2);
            for l in &mut lines {
                l.deco.push(deco(0, "│", Look::WEAK));
            }
            lines
        }
        BlockKind::Divider => vec![Line {
            segs: vec![empty_seg(0, 0)],
            deco: vec![deco(0, "─".repeat(place.width), Look::WEAK)],
        }],
        BlockKind::Callout { kind, folded } => {
            let fold = match folded {
                Some(_) if place.folded => "▸ ",
                Some(_) => "▾ ",
                None => "",
            };
            let name = format!("{fold}{}:", kind_name(kind));
            let indent = width(&name) + 1;
            text(Look::BOLD, vec![deco(0, name, Look::BOLD)], indent)
        }
        BlockKind::FootnoteDef { label } => {
            let n = page.numbers.footnote(label);
            let marker = format!("[{}]", n.map_or_else(|| label.clone(), |n| n.to_string()));
            let indent = width(&marker) + 1;
            text(
                Look::PLAIN,
                vec![deco(0, marker, Look::NOTE_NUMBER)],
                indent,
            )
        }
        BlockKind::Code { info } => {
            let language = code::language(info);
            let name = if language.is_empty() {
                tr("code")
            } else {
                language
            };
            source(b, name.to_owned(), Look::CODE, place)
        }
        BlockKind::Math { .. } => {
            let mut name = tr("formula (LaTeX)").to_owned();
            if let Some(n) = label_of(b).and_then(|l| page.numbers.shown(&l)) {
                name = format!("{name}, {n}");
            }
            source(b, name, Look::MATH, place)
        }
        BlockKind::Raw => source(b, tr("Markdown source").to_owned(), Look::WEAK, place),
        BlockKind::Image { url, .. } => {
            let frame = page.pictures.frame(b, place.width);
            // Without a frame, a sign says it is a picture.
            let mut name = if frame.is_some() { "" } else { "▣ " }.to_owned();
            if let Some(p) = page.numbers.caption_prefix(b, true) {
                name.push_str(&p);
            }
            let indent = width(&name);
            let mut lines = text(Look::ITALIC, vec![deco(0, name, Look::PLAIN)], indent);
            hint(&mut lines, indent + 1, tr("Write a caption"));
            let file = if url.is_empty() {
                tr("no picture file")
            } else {
                url
            };
            // The name is in the frame, unless it is too long for it.
            let named = |f: &Frame| width(&f.name) + 4 <= f.width;
            if !frame.as_ref().is_some_and(named) {
                lines.push(Line {
                    segs: vec![],
                    deco: vec![deco(2, file, Look::WEAK)],
                });
            }
            framed(frame, lines, place.width)
        }
        BlockKind::Table(t) => table_lines(b, t, place, page),
    }
}

/// `lines` under the frame of a picture, which has the name of its file in the middle.
fn framed(frame: Option<Frame>, mut lines: Vec<Line>, room: usize) -> Vec<Line> {
    let Some(f) = frame else { return lines };
    // The caption is in the middle under it.
    for l in &mut lines {
        let texts = l.segs.iter().map(|s| s.x + s.width() + 1);
        let decos = l.deco.iter().map(|d| d.x + width(&d.text));
        let wide = texts.chain(decos).max().unwrap_or(0);
        let middle = (f.x + f.width / 2).saturating_sub(wide / 2);
        let shift = middle.min(room.saturating_sub(wide));
        l.segs.iter_mut().for_each(|s| s.x += shift);
        l.deco.iter_mut().for_each(|d| d.x += shift);
    }
    let inside = f.width.saturating_sub(2);
    let name = shortened(&f.name, inside.saturating_sub(2));
    let left = (inside - width(&name)) / 2;
    let right = inside - width(&name) - left;
    let border = |left: &str, right: &str| format!("{left}{}{right}", "─".repeat(inside));
    let row = |i: usize| match i {
        0 => border("┌", "┐"),
        i if i + 1 == f.height => border("└", "┘"),
        i if i == f.height / 2 => format!("│{}{name}{}│", " ".repeat(left), " ".repeat(right)),
        _ => format!("│{}│", " ".repeat(inside)),
    };
    let rows = (0..f.height).map(|i| Line {
        segs: vec![],
        deco: vec![deco(f.x, row(i), Look::WEAK)],
    });
    rows.chain(lines).collect()
}

/// The start of a text in at most `room` columns, with an ellipsis if some of it is left out.
fn shortened(text: &str, room: usize) -> String {
    if width(text) <= room {
        return text.to_owned();
    }
    let mut out = String::new();
    for g in text.graphemes(true) {
        if width(&out) + width(g) + 1 > room {
            break;
        }
        out.push_str(g);
    }
    if room > 0 {
        out.push('…');
    }
    out
}

fn one(seg: Seg) -> Line {
    Line {
        segs: vec![seg],
        deco: vec![],
    }
}

fn empty_seg(x: usize, at: usize) -> Seg {
    Seg {
        x,
        start: at,
        end: at,
        glyphs: vec![],
        wrapped: false,
    }
}

/// Source, with a frame that says what it is.
fn source(b: &Block, name: String, look: Look, place: &Place) -> Vec<Line> {
    let mut all = Vec::with_capacity(b.text.len());
    push_glyphs(&mut all, &b.text, |i, n| (i, i + n, look));
    let wide = place.width.saturating_sub(2);
    let mut lines = vec![Line {
        segs: vec![],
        deco: vec![deco(0, format!("┌ {name}"), Look::WEAK)],
    }];
    for seg in wrap(all, 0..b.char_len(), 2, wide, true) {
        lines.push(Line {
            deco: vec![deco(0, "│", Look::WEAK)],
            ..one(seg)
        });
    }
    lines.push(Line {
        segs: vec![],
        deco: vec![deco(0, "└", Look::WEAK)],
    });
    lines
}

/// Column widths that fit in `room`: the widest columns give way first, none below its `least`. Nothing if
/// they can't.
fn fit(mut widths: Vec<usize>, least: &[usize], room: usize) -> Option<Vec<usize>> {
    while widths.iter().sum::<usize>() > room {
        let wide = widths.iter_mut().zip(least).filter(|(w, l)| **w > **l);
        *wide.max_by_key(|(w, _)| **w)?.0 -= 1;
    }
    Some(widths)
}

/// A column narrower than this isn't readable: the cells go under each other.
const MIN_COLUMN: usize = 4;

fn table_lines(b: &Block, t: &Table, place: &Place, page: &Shared<'_>) -> Vec<Line> {
    let grid = table::grid(&b.text);
    let places = t.places(&grid);
    let all_places = || places.iter().flatten();
    let columns = all_places().map(Area::right).max().unwrap_or(1);
    let header = t.header_rows();
    let all = glyphs(b, Look::PLAIN, place, page);
    let cell = |r: &Range<usize>, head: bool| -> Vec<Glyph> {
        let inside = all.iter().filter(|g| g.start >= r.start && g.end <= r.end);
        inside
            .cloned()
            .map(|mut g| {
                if head {
                    g.look |= Look::BOLD;
                }
                g
            })
            .collect()
    };
    let mut out = Vec::new();
    let mut caption = page
        .numbers
        .caption_prefix(b, !t.caption.is_empty())
        .unwrap_or_default();
    caption.push_str(&t.caption);
    if !caption.is_empty() {
        out.push(Line {
            segs: vec![],
            deco: vec![deco(0, caption, Look::ITALIC)],
        });
    }
    let room = place.width.saturating_sub(3 * columns + 1);
    if room < columns * MIN_COLUMN {
        return stacked(out, (&grid, &places), header, place, cell);
    }
    // What each column needs: for its widest cell, and for its numbers, which stay whole to be read.
    let chars: Vec<char> = b.text.chars().collect();
    let mut natural = vec![MIN_COLUMN; columns];
    let mut least = vec![MIN_COLUMN; columns];
    let mut cells: Vec<(&Area, &Range<usize>)> = all_places().zip(grid.iter().flatten()).collect();
    cells.sort_by_key(|(a, _)| a.cols);
    for (a, r) in cells {
        let lines = wrap(cell(r, false), r.clone(), 0, usize::MAX, false);
        let line = lines.iter().map(Seg::width).max().unwrap_or(0);
        let words = chars[r.clone()].split(|c| c.is_whitespace());
        let numbers = words.filter(|w| table::is_number(w.iter().copied()));
        let number = numbers.map(<[char]>::len).max().unwrap_or(0);
        for (sizes, need) in [(&mut natural, line), (&mut least, number)] {
            // One more, for the caret after the text. A wide cell also has the room between its columns.
            let have = sizes[a.col..a.right()].iter().sum::<usize>() + 3 * (a.cols - 1);
            sizes[a.right() - 1] += (need + 1).saturating_sub(have);
        }
    }
    let Some(widths) = fit(natural, &least, room) else {
        return stacked(out, (&grid, &places), header, place, cell);
    };
    // Whether there is a bar on the left of column `c` in row `r`.
    let bar = |r: usize, c: usize| c == 0 || c == columns || t.area_at(r, c).col == c;
    let border = |above: Option<usize>, below: Option<usize>| {
        let mut line = String::new();
        for c in 0..=columns {
            let up = above.is_some_and(|r| bar(r, c));
            let down = below.is_some_and(|r| bar(r, c));
            line.push(match (up, down) {
                _ if c == 0 && above.is_none() => '┌',
                _ if c == 0 && below.is_none() => '└',
                _ if c == 0 => '├',
                _ if c == columns && above.is_none() => '┐',
                _ if c == columns && below.is_none() => '┘',
                _ if c == columns => '┤',
                (true, true) => '┼',
                (true, false) => '┴',
                (false, true) => '┬',
                (false, false) => '─',
            });
            line.push_str(&"─".repeat(widths.get(c).map_or(0, |w| w + 2)));
        }
        Line {
            segs: vec![],
            deco: vec![deco(0, line, Look::WEAK)],
        }
    };
    let mut starts = vec![0];
    for w in &widths {
        starts.push(starts[starts.len() - 1] + w + 3);
    }
    out.push(border(None, Some(0)));
    for (i, row) in grid.iter().enumerate() {
        let mut lines = vec![Line::default()];
        for (r, a) in row.iter().zip(&places[i]) {
            let (x, w) = (starts[a.col] + 2, starts[a.right()] - starts[a.col] - 3);
            for (k, mut seg) in wrap(cell(r, i < header), r.clone(), x, w, false)
                .into_iter()
                .enumerate()
            {
                let spare = w.saturating_sub(seg.width());
                seg.x += match t.aligns.get(a.col) {
                    Some(Align::Center) => spare / 2,
                    Some(Align::Right) => spare,
                    _ => 0,
                };
                if lines.len() <= k {
                    lines.push(Line::default());
                }
                lines[k].segs.push(seg);
            }
        }
        for l in &mut lines {
            for (_, x) in starts.iter().enumerate().filter(|(c, _)| bar(i, *c)) {
                l.deco.push(deco(*x, "│", Look::WEAK));
            }
        }
        out.extend(lines);
        if i + 1 == header && grid.len() > header {
            out.push(border(Some(i), Some(i + 1)));
        }
    }
    out.push(border(Some(grid.len() - 1), None));
    out
}

/// A table too wide for the page: a line for each cell, with its row and column.
fn stacked(
    mut out: Vec<Line>,
    (grid, places): (&[Vec<Range<usize>>], &[Vec<Area>]),
    header: usize,
    place: &Place,
    cell: impl Fn(&Range<usize>, bool) -> Vec<Glyph>,
) -> Vec<Line> {
    for (i, row) in grid.iter().enumerate() {
        for (r, a) in row.iter().zip(&places[i]) {
            let name = format!("{}·{} │", i + 1, a.col + 1);
            let x = width(&name).max(7) + 1;
            let name = format!("{name:>7}");
            let wide = place.width.saturating_sub(x);
            for (k, seg) in wrap(cell(r, i < header), r.clone(), x, wide, false)
                .into_iter()
                .enumerate()
            {
                let mut line = one(seg);
                if k == 0 {
                    line.deco.push(deco(0, name.clone(), Look::WEAK));
                }
                out.push(line);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use feuillet_core::Document;

    fn lines(md: &str, width: usize, reveal: Option<usize>) -> (Document, Vec<Line>) {
        let doc = feuillet_md::read(md);
        let numbers = Numbers::of(&doc);
        let place = Place {
            width,
            ordinal: None,
            reveal,
            folded: false,
            hint: false,
        };
        let page = Shared {
            numbers: &numbers,
            missing: &|_| false,
            pictures: &Pictures::default(),
            bibliography: &Bibliography::default(),
        };
        let lines = lay_out(&doc.blocks()[0], &place, &page);
        (doc, lines)
    }

    fn text(seg: &Seg) -> String {
        let one = |g: &Glyph| match &g.sym {
            Sym::Char(c) => c.to_string(),
            Sym::Cluster(s) => s.to_string(),
        };
        seg.glyphs.iter().map(one).collect()
    }

    #[test]
    fn wrapped_lines_cover_the_text_and_fit() {
        for (md, width) in [
            (
                "Un été, l'élève lisait des livres d'aventures près du lac.",
                12,
            ),
            ("anticonstitutionnellement long", 8),
            ("日本語の文章を折り返す", 7),
        ] {
            let (doc, lines) = lines(md, width, None);
            let mut at = 0;
            for l in &lines {
                let seg = &l.segs[0];
                assert_eq!(seg.start, at);
                assert!(seg.width() <= width, "{:?}", text(seg));
                at = seg.end;
            }
            assert_eq!(at, doc.blocks()[0].char_len());
            assert!(lines.len() > 1);
        }
    }

    #[test]
    fn a_place_on_screen_leads_back_to_its_character() {
        let (doc, lines) = lines(
            "Un **été** 日本 e\u{301}t [[Note|lien]] fin et la suite",
            14,
            None,
        );
        let links = inline::tokens(&doc.blocks()[0]);
        for l in &lines {
            let seg = &l.segs[0];
            for g in seg.glyphs.iter().filter(|g| g.width > 0) {
                // Inside a link there is no place to go to.
                if links.iter().all(|f| g.start != f.start) {
                    assert_eq!(seg.offset_at(seg.column(g.start)), g.start);
                }
            }
        }
    }

    #[test]
    fn a_link_shows_its_source_only_under_the_caret() {
        let md = "Voir [[Note|le lien]] ici";
        let all = |l: Vec<Line>| l.iter().map(|l| text(&l.segs[0])).collect::<String>();
        assert_eq!(all(lines(md, 60, None).1), "Voir le lien ici");
        assert_eq!(all(lines(md, 60, Some(8)).1), md);
    }

    #[test]
    fn control_characters_never_reach_the_terminal() {
        let (_, lines) = lines("a\u{1b}[31mb\u{7}", 40, None);
        assert!(!text(&lines[0].segs[0]).contains(char::is_control));
    }

    #[test]
    fn tables_fit_the_page_and_every_cell_has_its_place() {
        let md =
            "| Un nom assez long | b |\n|---|--:|\n| une cellule avec beaucoup de texte | 2 |\n";
        for width in [80, 30, 12] {
            let (doc, lines) = lines(md, width, None);
            let segs = || lines.iter().flat_map(|l| &l.segs);
            for r in table::grid(&doc.blocks()[0].text).into_iter().flatten() {
                assert!(segs().any(|s| s.start == r.start), "start at {width}");
                assert!(segs().any(|s| s.end == r.end), "end at {width}");
            }
            assert!(segs().all(|s| s.x + s.width() <= width));
        }
    }
}
