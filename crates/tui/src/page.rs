//! The page: the editor, how it is laid out in the window, and what keys and the mouse do in the text.
//! Everything that changes the document goes through [`Editor`]'s commands.

use feuillet_interop::bibliography::Bibliography;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use feuillet_core::find::Match;
use feuillet_core::i18n::tr;
use feuillet_core::inline::{self, Found, Token, Wiki};
use feuillet_core::keymap::Command;
use feuillet_core::numbering::{Numbers, label_of};
use feuillet_core::{
    Block, BlockId, BlockKind, Editor, Family, Mark, Motion, NewBlock, Pos, Selection, anchors,
    footnotes, table, text,
};
use feuillet_store::index::is_attachment;
use feuillet_store::session::Page as Shows;
use feuillet_store::{Index, index::Doc};

use crate::complete::Popup;
use crate::layout::{Line, Place, Seg, Shared, lay_out};
use crate::pictures::Pictures;

/// The page is never wider than this: long lines are hard to read.
const MAX_WIDTH: usize = 90;

/// What the page asks the app to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// Open what a wiki link points to.
    Follow(Wiki),
    /// Open an address in the browser.
    Url(String),
    /// Create the document a link names, without leaving this one.
    Create(String),
    /// Ask for a picture, in place of the text typed between these places.
    Picture(Option<(Pos, Pos)>),
    /// Ask for the document's bibliography.
    Bibliography,
    /// Ask for the text of a footnote.
    Note(String),
    /// Put this on the clipboard.
    Copy(String),
}

/// One line of the laid out document.
#[derive(Clone, Debug)]
pub struct Row {
    /// The number of its block.
    pub block: usize,
    /// The callouts it is in, from the outside; `None` for a footnote's text.
    pub bars: Rc<[Option<Family>]>,
    /// The block's lines, and which one this is; `None` between two blocks.
    line: Option<(Rc<Vec<Line>>, usize)>,
}

impl Row {
    pub fn line(&self) -> Option<&Line> {
        self.line.as_ref().and_then(|(l, i)| l.get(*i))
    }

    fn segs(&self) -> &[Seg] {
        self.line().map_or(&[], |l| &l.segs)
    }

    /// The column where the block's lines start.
    pub fn indent(&self) -> usize {
        self.bars.len() * 2
    }

    /// Whether the block's text ends on this line.
    pub fn is_last(&self) -> bool {
        self.line
            .as_ref()
            .is_some_and(|(l, i)| l[*i + 1..].iter().all(|l| l.segs.is_empty()))
    }
}

type LayoutKey = (u64, u64, Place);

#[derive(Debug)]
pub struct Page {
    pub editor: Editor,
    /// Callouts the reader folded or opened since the file was read. Never saved.
    folds: HashMap<BlockId, bool>,
    /// The size of the page on screen, in columns and lines.
    size: (usize, usize),
    /// The first line shown.
    pub scroll: usize,
    /// The caret must be on screen.
    pub follow_caret: bool,
    /// The caret's line goes to the middle when it is followed.
    pub typewriter: bool,
    /// The same, once.
    centre: bool,
    /// No key may change the document (the Markdown source).
    pub read_only: bool,
    /// The column up and down go back to.
    goal: Option<usize>,
    cache: HashMap<BlockId, (LayoutKey, Rc<Vec<Line>>)>,
    rows: Vec<Row>,
    numbers: Numbers,
    numbered: Option<u64>,
    /// Counts changes in what blocks show besides their own text.
    env: u64,
    index: Option<Arc<Index>>,
    path: Option<PathBuf>,
    bibliography: Arc<Bibliography>,
    pub pictures: Pictures,
    /// The state of the pictures the blocks were laid out for.
    pictured: u64,
    pub popup: Option<Popup>,
    pub request: Option<Request>,
    /// Something to tell the user.
    pub notice: Option<String>,
    /// What was copied here: its text, and the blocks it stands for.
    last_copy: Option<(String, Vec<NewBlock>)>,
    /// Matches of the search, and the one the user is on.
    pub matches: Vec<Match>,
    pub current_match: Option<usize>,
    /// What a drag of the mouse extends.
    drag: Option<(Pos, Pos)>,
}

impl Shows for Page {
    fn editor(&self) -> &Editor {
        &self.editor
    }

    fn replace_document(&mut self, blocks: Vec<NewBlock>, front_matter: Option<String>, now: f64) {
        self.editor.replace_document(blocks, front_matter, now);
        self.popup = None;
        self.drag = None;
        self.goal = None;
    }
}

/// What goes between two blocks: list items and quotes stay together.
fn tight(a: &Block, b: &Block) -> bool {
    matches!(
        (&a.kind, &b.kind),
        (BlockKind::ListItem { .. }, BlockKind::ListItem { .. })
            | (BlockKind::Quote, BlockKind::Quote)
    )
}

impl Page {
    pub fn new(editor: Editor) -> Self {
        Self {
            editor,
            folds: HashMap::new(),
            size: (80, 24),
            scroll: 0,
            follow_caret: true,
            typewriter: false,
            centre: false,
            read_only: false,
            goal: None,
            cache: HashMap::new(),
            rows: Vec::new(),
            numbers: Numbers::default(),
            numbered: None,
            env: 0,
            index: None,
            path: None,
            bibliography: Arc::default(),
            pictures: Pictures::default(),
            pictured: 0,
            popup: None,
            request: None,
            notice: None,
            last_copy: None,
            matches: Vec::new(),
            current_match: None,
            drag: None,
        }
    }

    /// Tells the page about the document's bibliography, as of now.
    pub(crate) fn set_bibliography(&mut self, now: &Arc<Bibliography>) {
        if !Arc::ptr_eq(&self.bibliography, now) {
            self.bibliography = Arc::clone(now);
            self.env += 1;
            self.update_popup();
        }
    }

    pub(crate) fn bibliography(&self) -> &Bibliography {
        &self.bibliography
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// The columns the text has.
    pub fn width(&self) -> usize {
        self.size.0
    }

    pub fn numbers(&self) -> &Numbers {
        &self.numbers
    }

    pub fn index(&self) -> Option<&Arc<Index>> {
        self.index.as_ref()
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Tells the page about the library and the open document's file.
    pub fn set_links(&mut self, index: Option<&Arc<Index>>, path: Option<&Path>) {
        let same = match (&self.index, index) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same || self.path() != path {
            self.index = index.cloned();
            self.path = path.map(Path::to_path_buf);
            self.env += 1;
        }
    }

    /// The document `target` names, and whether it is the open one.
    pub fn resolve(&self, target: &str) -> Option<(&Arc<Doc>, bool)> {
        let d = self.index.as_ref()?.resolve(target, self.path())?;
        Some((d, Some(d.path.as_path()) == self.path()))
    }

    // ---- layout ---------------------------------------------------------------------------------------

    pub fn is_folded(&self, b: &Block) -> bool {
        match b.kind {
            BlockKind::Callout { folded, .. } => {
                let changed = self.folds.get(&b.id).copied();
                changed.unwrap_or(folded == Some(true))
            }
            _ => false,
        }
    }

    /// Lays the document out for a window of `size` (columns, lines), and scrolls to the caret if it
    /// moved.
    pub fn lay_out(&mut self, size: (usize, usize)) {
        self.size = (size.0.clamp(10, MAX_WIDTH), size.1.max(1));
        self.relayout();
        if std::mem::take(&mut self.follow_caret)
            && let Some((row, _)) = self.caret_row()
        {
            let height = self.size.1;
            let most = height.saturating_sub(1) / 2;
            let centre = self.typewriter || std::mem::take(&mut self.centre);
            let margin = if centre { most } else { 2.min(most) };
            let lowest = row.saturating_sub(margin);
            let highest = (row + margin + 1).saturating_sub(height);
            self.scroll = self.scroll.min(lowest).max(highest);
        }
        self.scroll = self.scroll.min(self.rows.len().saturating_sub(1));
    }

    /// The caret is never in a folded callout: it opens.
    fn show_caret(&mut self) {
        let doc = self.editor.doc();
        let mut at = doc.index_of(self.editor.selection().head.block);
        let mut open = Vec::new();
        while let Some(i) = at.and_then(|i| doc.container_of(i)) {
            let b = &doc.blocks()[i];
            if self.is_folded(b) {
                open.push(b.id);
            }
            at = Some(i);
        }
        self.folds.extend(open.into_iter().map(|id| (id, false)));
    }

    fn relayout(&mut self) {
        self.show_caret();
        let revision = self.editor.doc().revision();
        if self.numbered != Some(revision) {
            self.numbered = Some(revision);
            let numbers = Numbers::of(self.editor.doc());
            if numbers != self.numbers {
                self.numbers = numbers;
                self.env += 1;
            }
        }
        if self.pictured != self.pictures.rev() {
            self.pictured = self.pictures.rev();
            self.env += 1;
        }
        let doc = self.editor.doc();
        if self.cache.len() > 2 * doc.len() + 100 {
            self.cache.retain(|id, _| doc.get(*id).is_some());
        }
        let missing = |w: &Wiki| {
            let Some(index) = &self.index else {
                return false;
            };
            if w.target.is_empty() || w.embed || is_attachment(&w.target) {
                return false;
            }
            match (index.resolve(&w.target, self.path.as_deref()), &w.anchor) {
                (None, _) => true,
                (Some(d), Some(a)) if Some(&d.path) != self.path.as_ref() => {
                    index.complete && anchors::find(&d.anchors, a).is_none()
                }
                _ => false,
            }
        };
        let page = Shared {
            numbers: &self.numbers,
            missing: &missing,
            pictures: &self.pictures,
            bibliography: &self.bibliography,
        };
        let sel = self.editor.selection();
        let mut rows: Vec<Row> = Vec::with_capacity(self.rows.len());
        let mut bars: Vec<Option<Family>> = Vec::new();
        let mut hidden: Option<u8> = None;
        // The last number at each level of the list the block is in.
        let mut counts: Vec<Option<usize>> = Vec::new();
        let mut before: Option<(&Block, usize)> = None;
        for (i, b) in doc.blocks().iter().enumerate() {
            let ordinal = match &b.kind {
                BlockKind::ListItem { ordered, checked } => {
                    let level = usize::from(b.indent);
                    counts.resize(level + 1, None);
                    counts[level] =
                        (*ordered && checked.is_none()).then(|| counts[level].map_or(1, |n| n + 1));
                    counts[level]
                }
                _ => {
                    counts.clear();
                    None
                }
            };
            if hidden.is_some_and(|d| b.depth > d) {
                continue;
            }
            let folded = self.is_folded(b);
            hidden = folded.then_some(b.depth);
            bars.truncate(usize::from(b.depth));
            match &b.kind {
                BlockKind::Callout { kind, .. } => bars.push(Some(Family::of(kind))),
                BlockKind::FootnoteDef { .. } => bars.push(None),
                _ => {}
            }
            // A note's own line has its number where its text's margin is.
            let own = match b.kind {
                BlockKind::FootnoteDef { .. } => &bars[..bars.len() - 1],
                _ => &bars[..],
            };
            let here: Rc<[Option<Family>]> = own.into();
            if let Some((a, shared)) = before
                && !(tight(a, b) && a.depth == b.depth)
            {
                rows.push(Row {
                    block: i,
                    bars: here[..shared.min(here.len()).min(usize::from(b.depth))].into(),
                    line: None,
                });
            }
            before = Some((b, bars.len()));
            let caret = sel.head.block == b.id;
            let on_token = |f: &Found| f.start <= sel.head.offset && sel.head.offset <= f.end;
            let place = Place {
                width: self.size.0.saturating_sub(2 * here.len()).max(8),
                ordinal,
                reveal: (caret && inline::tokens(b).iter().any(on_token))
                    .then_some(sel.head.offset),
                folded,
                hint: caret && sel.is_caret(),
            };
            let key = (b.rev, self.env, place);
            let lines = match self.cache.get(&b.id) {
                Some((k, lines)) if *k == key => Rc::clone(lines),
                _ => {
                    let lines = Rc::new(lay_out(b, &key.2, &page));
                    self.cache.insert(b.id, (key, Rc::clone(&lines)));
                    lines
                }
            };
            rows.extend((0..lines.len()).map(|k| Row {
                block: i,
                bars: Rc::clone(&here),
                line: Some((Rc::clone(&lines), k)),
            }));
        }
        self.rows = rows;
    }

    // ---- places ---------------------------------------------------------------------------------------

    /// The line and the part of it that show a position.
    fn place_of(&self, pos: Pos) -> Option<(usize, &Seg)> {
        let block = self.editor.doc().index_of(pos.block)?;
        let from = self.rows.partition_point(|r| r.block < block);
        let rows = self.rows[from..].iter().enumerate();
        rows.take_while(|(_, r)| r.block == block)
            .flat_map(|(i, r)| r.segs().iter().map(move |s| (from + i, s)))
            .filter(|(_, s)| s.start <= pos.offset && pos.offset <= s.end)
            // At a wrap, the caret is at the start of the next line.
            .last()
    }

    fn caret_row(&self) -> Option<(usize, usize)> {
        let (row, seg) = self.place_of(self.editor.selection().head)?;
        Some((row, self.column(row, seg, self.editor.selection().head)))
    }

    fn column(&self, row: usize, seg: &Seg, pos: Pos) -> usize {
        self.rows[row].indent() + seg.column(pos.offset)
    }

    /// Where a position is on the page: column and line on screen, if it is there.
    pub fn on_screen(&self, pos: Pos) -> Option<(usize, usize)> {
        let (row, seg) = self.place_of(pos)?;
        let y = row.checked_sub(self.scroll)?;
        (y < self.size.1).then(|| (self.column(row, seg, pos), y))
    }

    /// The part of a line nearest to a column, and the position there.
    fn nearest(&self, row: usize, x: usize, fits: impl Fn(&Seg) -> bool) -> Option<Pos> {
        let r = self.rows.get(row)?;
        let x = x.saturating_sub(r.indent());
        let away = |s: &Seg| s.x.saturating_sub(x).max(x.saturating_sub(s.x + s.width()));
        let seg = r
            .segs()
            .iter()
            .filter(|s| fits(s))
            .min_by_key(|s| away(s))?;
        let id = self.editor.doc().blocks().get(r.block)?.id;
        Some(Pos::new(id, seg.offset_at(x)))
    }

    /// The position under a place on screen.
    pub fn hit(&self, x: usize, y: usize) -> Option<Pos> {
        let row = (self.scroll + y).min(self.rows.len().checked_sub(1)?);
        let below = row..self.rows.len();
        let mut near = (0..=row).rev().chain(below);
        near.find_map(|r| self.nearest(r, x, |_| true))
    }

    /// The position `lines` lines away from the caret, in the same column. Past the first or last line:
    /// the start or the end of the document.
    fn vertical(&mut self, down: bool, lines: usize) -> Option<Pos> {
        self.relayout();
        let head = self.editor.selection().head;
        let (row, x) = self.caret_row()?;
        let x = *self.goal.get_or_insert(x);
        // In a table, stay in the column.
        let cell = self.editor.doc().get(head.block).and_then(|b| {
            let BlockKind::Table(t) = &b.kind else {
                return None;
            };
            Some((b, t, t.place_of(&b.text, head.offset).col))
        });
        let from = self.rows[row].block;
        let at = |r: usize| {
            self.nearest(r, x, |s| match cell {
                Some((b, t, column)) if self.rows[r].block == from => {
                    let a = t.place_of(&b.text, s.start);
                    (a.col..a.right()).contains(&column)
                }
                _ => true,
            })
        };
        let last = self.rows.len() - 1;
        let found = if down {
            let to = (row + lines).min(last);
            (to..=last)
                .find_map(at)
                .or_else(|| (row + 1..to).rev().find_map(at))
        } else {
            let to = row.saturating_sub(lines);
            let above = (row > 0).then(|| (0..=to).rev().find_map(at)).flatten();
            above.or_else(|| (to..row).find_map(at))
        };
        let motion = if down {
            Motion::DocEnd
        } else {
            Motion::DocStart
        };
        Some(found.unwrap_or_else(|| self.editor.motion_target(head, motion)))
    }

    fn line_edge(&mut self, end: bool) -> Option<Pos> {
        self.relayout();
        let head = self.editor.selection().head;
        let (_, seg) = self.place_of(head)?;
        Some(Pos::new(
            head.block,
            if end { seg.last() } else { seg.start },
        ))
    }

    // ---- input ----------------------------------------------------------------------------------------

    pub fn after_edit(&mut self) {
        self.goal = None;
        self.follow_caret = true;
    }

    pub fn in_table(&self) -> bool {
        self.editor.table_cell().is_some()
    }

    /// Text from the keyboard.
    pub fn type_text(&mut self, t: &str, now: f64) {
        if t == "#" {
            self.complete_before_hash(now);
        }
        self.editor.type_text(t, now);
        self.after_edit();
        self.open_popup(t);
    }

    /// A key that no command has. Returns whether the page uses it.
    pub fn key(&mut self, k: &KeyEvent, now: f64) -> bool {
        let shift = k.modifiers.contains(KeyModifiers::SHIFT);
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let word = ctrl || k.modifiers.contains(KeyModifiers::ALT);
        let page = self.size.1.saturating_sub(2).max(1);
        let sel = self.editor.selection();
        let leaves = !shift && !self.read_only && self.leaves_source();
        let ed = &mut self.editor;
        let mut goal = None;
        let to = match k.code {
            KeyCode::Left => Some(if word { Motion::WordLeft } else { Motion::Left }),
            KeyCode::Right => Some(if word {
                Motion::WordRight
            } else {
                Motion::Right
            }),
            KeyCode::Home if ctrl => Some(Motion::DocStart),
            KeyCode::End if ctrl => Some(Motion::DocEnd),
            _ => None,
        };
        if let Some(motion) = to {
            ed.move_caret(motion, shift);
            self.after_edit();
            return true;
        }
        let head = match k.code {
            KeyCode::Down if leaves => {
                self.editor.leave_source(now);
                None
            }
            KeyCode::Up | KeyCode::Down => {
                let to = self.vertical(k.code == KeyCode::Down, 1);
                goal = self.goal;
                to
            }
            KeyCode::PageUp | KeyCode::PageDown => {
                let to = self.vertical(k.code == KeyCode::PageDown, page);
                goal = self.goal;
                to
            }
            KeyCode::Home | KeyCode::End => self.line_edge(k.code == KeyCode::End),
            KeyCode::Backspace => {
                ed.delete_backward(word, now);
                None
            }
            KeyCode::Delete => {
                ed.delete_forward(word, now);
                None
            }
            KeyCode::Enter => {
                // In a footnote's mark: its text.
                let mark = footnotes::reference_at(ed.doc(), sel.head)
                    .filter(|(a, b, _)| *a < sel.head.offset && sel.head.offset < *b);
                match mark {
                    Some((_, _, label)) => self.request = Some(Request::Note(label)),
                    None => ed.newline(now),
                }
                None
            }
            KeyCode::Esc => {
                ed.set_selection(Selection::caret(sel.head));
                None
            }
            _ => return false,
        };
        if let Some(head) = head {
            let anchor = if shift { sel.anchor } else { head };
            self.editor.set_selection(Selection { anchor, head });
        }
        self.after_edit();
        self.goal = goal;
        true
    }

    /// Down at the very end, in source: there is no other way to go on after it.
    fn leaves_source(&self) -> bool {
        let sel = self.editor.selection();
        let last = self.editor.doc().last();
        sel.is_caret() && last.kind.is_source() && sel.head == Pos::new(last.id, last.char_len())
    }

    // ---- the mouse ------------------------------------------------------------------------------------

    /// A press: `clicks` in a row select a word, then a block.
    pub fn press(&mut self, x: usize, y: usize, clicks: usize, extend: bool, now: f64) {
        let Some(hit) = self.hit(x, y) else { return };
        if clicks == 1 && !extend && self.press_marker(x, y, now) {
            return;
        }
        let (a, b) = self.unit(hit, clicks);
        let sel = if extend {
            Selection {
                anchor: self.editor.selection().anchor,
                head: hit,
            }
        } else {
            Selection { anchor: a, head: b }
        };
        self.editor.set_selection(sel);
        self.drag = Some((sel.anchor, if clicks == 1 { sel.anchor } else { b }));
        self.goal = None;
        self.popup = None;
    }

    /// The character, word or block at a position.
    fn unit(&self, hit: Pos, clicks: usize) -> (Pos, Pos) {
        let (first, last) = self.editor.cell_bounds(hit);
        let (a, b) = match clicks {
            0 | 1 => (hit.offset, hit.offset),
            2 => {
                let t = self.editor.doc().get(hit.block).map_or("", |b| &b.text);
                let (a, b) = text::word_at(t, hit.offset);
                (a.max(first), b.min(last))
            }
            _ => (first, last),
        };
        (Pos::new(hit.block, a), Pos::new(hit.block, b))
    }

    /// A click on a checklist's box or a toggle's arrow.
    fn press_marker(&mut self, x: usize, y: usize, now: f64) -> bool {
        let Some(row) = self.rows.get(self.scroll + y) else {
            return false;
        };
        let doc = self.editor.doc();
        let Some(b) = doc.blocks().get(row.block) else {
            return false;
        };
        let x = x.wrapping_sub(row.indent());
        let on = row.line().is_some_and(|l| {
            let mut decos = l.deco.iter();
            decos.any(|d| (d.x..d.x + 2).contains(&x))
        });
        let (id, folded) = (b.id, self.is_folded(b));
        match b.kind {
            BlockKind::ListItem {
                checked: Some(_), ..
            } if on => self.editor.toggle_checked_block(id, now),
            BlockKind::Callout {
                folded: Some(_), ..
            } if on => self.fold(id, !folded),
            _ => return false,
        }
        true
    }

    pub fn drag_to(&mut self, x: usize, y: usize) {
        let (Some((start, end)), Some(hit)) = (self.drag, self.hit(x, y)) else {
            return;
        };
        let doc = self.editor.doc();
        let before = hit.cmp_in(&start, doc).is_some_and(|o| o.is_lt());
        let anchor = if before { end } else { start };
        // The word or block pressed on stays selected.
        let inside = !before && hit.cmp_in(&end, doc).is_some_and(|o| o.is_lt());
        let head = if inside { end } else { hit };
        self.editor.set_selection(Selection { anchor, head });
    }

    pub fn release(&mut self) {
        self.drag = None;
    }

    pub fn scroll_by(&mut self, lines: isize) {
        let most = self.rows.len().saturating_sub(1);
        self.scroll = self.scroll.saturating_add_signed(lines).min(most);
        self.follow_caret = false;
    }

    // ---- the clipboard --------------------------------------------------------------------------------

    /// The selection, for the clipboard. Pasted back here, it keeps everything.
    pub fn copy(&mut self) -> Option<String> {
        if self.editor.selection().is_caret() {
            return None;
        }
        let blocks = self.editor.selected_fragment();
        let text = feuillet_md::clipboard_text(&blocks);
        self.last_copy = Some((text.clone(), blocks));
        Some(text)
    }

    /// Pastes text: what was copied here comes back exactly, other text is read as Markdown. Plain
    /// paragraphs, or a paste with `plain` set, are inserted as typed.
    pub fn paste(&mut self, s: &str, plain: bool, now: f64) {
        // Terminals send a line end as the Enter key does.
        let s = &s.replace("\r\n", "\n").replace('\r', "\n");
        self.popup = None;
        self.after_edit();
        let cells = s.contains(table::CELL_SEP) && self.in_table();
        let fragment = match &self.last_copy {
            _ if plain => None,
            Some((text, blocks)) if text == s => Some(blocks.clone()),
            _ if cells => None,
            _ => {
                let doc = feuillet_md::read(s);
                let simple = |b: &Block| b.kind == BlockKind::Paragraph && b.spans.is_empty();
                let formatted = doc.front_matter.is_none() && !doc.blocks().iter().all(simple);
                formatted.then(|| doc.blocks().iter().map(NewBlock::from).collect())
            }
        };
        match fragment {
            Some(blocks) => self.editor.insert_fragment(&blocks, now),
            None => self.editor.insert_text(s, now),
        }
    }

    // ---- going places ---------------------------------------------------------------------------------

    /// Shows the caret in the middle of the window, or as near as the start of the document lets it.
    pub fn centre_caret(&mut self) {
        self.follow_caret = true;
        self.centre = true;
    }

    /// Shows the page from this line, or from where the caret is on screen if `follow`.
    pub fn stay_at(&mut self, scroll: usize, follow: bool) {
        self.scroll = scroll;
        self.follow_caret = follow;
        self.centre = false;
    }

    pub fn go_to(&mut self, pos: Pos) {
        self.editor.set_selection(Selection::caret(pos));
        self.after_edit();
    }

    /// Goes to a block, showing what follows it.
    pub fn go_to_block(&mut self, block: BlockId) {
        self.go_to(Pos::new(block, 0));
        self.relayout();
        if let Some((row, _)) = self.caret_row() {
            self.scroll = row.saturating_sub(2);
        }
    }

    /// Selects chars `start..end` of block number `block`, as far as they exist.
    pub fn go_to_range(&mut self, block: usize, start: usize, end: usize) {
        let doc = self.editor.doc();
        let Some(b) = doc.blocks().get(block.min(doc.len() - 1)) else {
            return;
        };
        let at = |o: usize| Pos::new(b.id, o.min(b.char_len()));
        let (anchor, head) = (at(start), at(end));
        self.editor.set_selection(Selection { anchor, head });
        self.after_edit();
    }

    /// Goes to a heading or named block. False when there is none by that name.
    pub fn go_to_anchor(&mut self, anchor: &str) -> bool {
        let doc = self.editor.doc();
        let found = anchors::find(&anchors::anchors(doc), anchor);
        let Some(id) = found.and_then(|i| doc.blocks().get(i)).map(|b| b.id) else {
            return false;
        };
        self.go_to_block(id);
        true
    }

    /// Selects a match of the search.
    pub fn select_match(&mut self, m: Match) {
        self.editor.set_selection(Selection {
            anchor: Pos::new(m.block, m.start),
            head: Pos::new(m.block, m.end),
        });
        self.after_edit();
    }

    // ---- commands -------------------------------------------------------------------------------------

    /// Folds or opens a callout.
    fn fold(&mut self, id: BlockId, folded: bool) {
        let doc = self.editor.doc();
        let Some(i) = doc.index_of(id) else { return };
        let inside = i + 1..doc.group(i).end;
        let sel = self.editor.selection();
        let hides = |p: Pos| doc.index_of(p.block).is_some_and(|k| inside.contains(&k));
        if folded && (hides(sel.head) || hides(sel.anchor)) {
            let title = Pos::new(id, doc.blocks()[i].char_len());
            self.go_to(title);
        }
        self.folds.insert(id, folded);
    }

    fn toggle_fold(&mut self) {
        let doc = self.editor.doc();
        let mut at = doc.index_of(self.editor.selection().head.block);
        while let Some(i) = at {
            let b = &doc.blocks()[i];
            if matches!(
                b.kind,
                BlockKind::Callout {
                    folded: Some(_),
                    ..
                }
            ) {
                let (id, folded) = (b.id, self.is_folded(b));
                self.fold(id, !folded);
                self.follow_caret = true;
                return;
            }
            at = doc.container_of(i);
        }
        self.say(tr("The caret isn't in a toggle."));
    }

    pub fn say(&mut self, what: &str) {
        self.notice = Some(what.to_owned());
    }

    /// Runs a command on the document. The app has run its own already.
    pub fn run(&mut self, cmd: Command, now: f64) {
        self.popup = None;
        let caret = self.editor.selection().head;
        match cmd {
            Command::ToggleFold => self.toggle_fold(),
            Command::ToggleCollapsible => match self.editor.callout_of(caret.block) {
                Some(id) => {
                    let kind = self.editor.doc().get(id).map(|b| &b.kind);
                    let toggle = matches!(
                        kind,
                        Some(BlockKind::Callout {
                            folded: Some(_),
                            ..
                        })
                    );
                    self.editor.set_collapsible(id, !toggle, now);
                    self.folds.remove(&id);
                }
                None => self.say(tr("The caret isn't in a callout.")),
            },
            Command::CopyCode => match self.editor.doc().get(caret.block) {
                Some(b) if matches!(b.kind, BlockKind::Code { .. }) => {
                    self.request = Some(Request::Copy(b.text.clone()));
                }
                _ => self.say(tr("The caret isn't in a code block.")),
            },
            Command::InsertCitation => self.insert_citation(now),
            Command::InsertImage => self.request = Some(Request::Picture(None)),
            Command::Footnote => match self.editor.insert_footnote(now) {
                Some(at) => self.edit_note(at),
                None => self.say(tr("A footnote can't go here.")),
            },
            Command::Comment => {
                if !self.editor.insert_comment(now) {
                    self.say(tr("A note can't go here."));
                }
            }
            Command::EditFootnote => self.edit_note(caret),
            Command::FollowFootnote => self.follow_footnote(caret),
            Command::DeleteUnusedFootnotes => {
                let n = self.editor.delete_unused_footnotes(now);
                self.notice = Some(match n {
                    0 => tr("Every footnote is used.").to_owned(),
                    n => format!("{} {n}", tr("Unused footnotes deleted:")),
                });
            }
            Command::FollowLink => self.follow_link(caret),
            Command::CopyBlockLink => self.copy_block_link(now),
            Command::Table(a) if let Some(why) = self.editor.table_refusal(a) => {
                self.notice = Some(why.to_owned());
            }
            Command::Table(_) if !cmd.run(&mut self.editor, now) => {
                self.say(tr(
                    "This works in a table: put the caret in one of its cells first.",
                ));
            }
            Command::Table(_) => {}
            _ => {
                cmd.run(&mut self.editor, now);
            }
        }
        self.after_edit();
    }

    fn edit_note(&mut self, at: Pos) {
        match footnotes::reference_at(self.editor.doc(), at) {
            Some((_, _, label)) => self.request = Some(Request::Note(label)),
            None => self.say(tr("The caret isn't on a footnote reference.")),
        }
    }

    fn follow_footnote(&mut self, at: Pos) {
        let doc = self.editor.doc();
        let to = if let Some((_, _, label)) = footnotes::reference_at(doc, at) {
            match footnotes::definition(doc, &label) {
                Some(b) => Pos::new(b.id, b.char_len()),
                None => {
                    self.request = Some(Request::Note(label));
                    return;
                }
            }
        } else if let Some(label) = footnotes::note_of(doc, at.block) {
            let Some(start) = footnotes::reference(doc, label) else {
                self.say(tr("Nothing in the text refers to this note."));
                return;
            };
            let end = footnotes::reference_at(doc, start).map_or(start.offset, |(_, e, _)| e);
            Pos::new(start.block, end)
        } else {
            self.say(tr("The caret isn't on a footnote."));
            return;
        };
        self.go_to(to);
    }

    /// Follows the link at a position.
    pub fn follow_link(&mut self, at: Pos) {
        let doc = self.editor.doc();
        let token = doc.get(at.block).and_then(|b| {
            inline::tokens(b).into_iter().find(|f| {
                matches!(
                    f.token,
                    Token::Wiki(_) | Token::Ref { .. } | Token::Footnote { .. }
                ) && f.start <= at.offset
                    && at.offset <= f.end
            })
        });
        match token.map(|f| f.token) {
            Some(Token::Wiki(w)) => self.request = Some(Request::Follow(w)),
            Some(Token::Footnote { .. }) => self.follow_footnote(at),
            Some(Token::Ref { label }) => {
                let mut blocks = doc.blocks().iter();
                match blocks.find(|b| label_of(b).as_deref() == Some(label.as_str())) {
                    Some(b) => {
                        let anchor = b.id;
                        self.go_to_block(anchor);
                    }
                    None => {
                        let what = tr("Nothing in this document has the label");
                        self.notice = Some(format!("{what} {label}."));
                    }
                }
            }
            _ => match self.editor.link_at(at) {
                Some((_, _, url)) if !url.is_empty() => self.request = Some(Request::Url(url)),
                _ => self.say(tr("Put the caret on a link to follow it.")),
            },
        }
    }

    fn copy_block_link(&mut self, now: f64) {
        let name = self.path().and_then(|p| {
            let known = self.index().and_then(|i| i.link_name(p, None));
            known.or_else(|| Some(p.file_stem()?.to_str()?.to_owned()))
        });
        let Some(name) = name else {
            self.say(tr(
                "Only a document with a file can be linked to; this one has none.",
            ));
            return;
        };
        let block = self.editor.selection().head.block;
        match self.editor.link_anchor(block, now) {
            Some(anchor) => self.request = Some(Request::Copy(format!("[[{name}#{anchor}]]"))),
            None => self.say(tr(
                "Links lead to headings, paragraphs and list items with text, not to this block.",
            )),
        }
    }

    /// The address of the link at the caret, to change it.
    pub fn link_url(&self) -> String {
        let at = self.editor.selection().head;
        self.editor
            .link_at(at)
            .map(|(_, _, url)| url)
            .unwrap_or_default()
    }

    /// Puts a link on the selection `sel`; an empty address removes it. At a caret outside any link, the
    /// address itself is inserted.
    pub fn set_link(&mut self, url: &str, sel: Selection, now: f64) {
        let url = url.trim();
        self.editor.set_selection(sel);
        if url.is_empty() {
            self.editor.set_link(None, now);
        } else if sel.is_caret() && self.editor.link_at(sel.head).is_none() {
            let start = self.editor.selection().head;
            self.editor.insert_text(url, now);
            let head = self.editor.selection().head;
            let anchor = start;
            self.editor.set_selection(Selection { anchor, head });
            self.editor.set_link(Some(url.to_owned()), now);
            self.editor.set_selection(Selection::caret(head));
        } else {
            self.editor.set_link(Some(url.to_owned()), now);
        }
        self.after_edit();
    }

    /// Whether the text at a position is code or a link, where `[[` and `/` are only text.
    pub(crate) fn is_literal(b: &Block, i: usize) -> bool {
        let marks = feuillet_core::spans::marks_at(&b.spans, i);
        marks
            .iter()
            .any(|m| matches!(m, Mark::Code | Mark::Link(_)))
    }
}
