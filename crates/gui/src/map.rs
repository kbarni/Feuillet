//! The mind map (`Ctrl+M`), in place of the page: the document's headings and list items as cards, from the
//! centre on the left to the details on the right. The tree and what the commands do are in
//! [`feuillet_core::map`]; here are its drawing, the mouse and the keys.
//!
//! One card is always being written in, and holds the caret of the document: the page and the map are at the
//! same place. Arrows go to the next card from the edge of the text.

use std::sync::Arc;

use egui::text::{CCursor, CCursorRange, LayoutJob};
use egui::{
    CursorIcon, Event, EventFilter, Frame, Galley, Id, ImeEvent, Key, Margin, Modifiers, Pos2,
    Rect, Scene, Sense, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, Vec2, WidgetInfo,
};
use feuillet_core::map::{Idea, Map, Refused, Step};
use feuillet_core::{
    BlockId, BlockKind, Document, Editor, Family, Motion, Pos, Selection, Span, comments, inline,
    spans,
};

use crate::app::App;
use crate::commands::{self, Command, EguiCommand as _};
use crate::i18n::tr;
use crate::theme::Tokens;

/// The smallest the map can be shown; text is never drawn larger than its size.
const MIN_ZOOM: f32 = 0.2;
/// A map that fits at this size is shown whole when it opens.
const READABLE: f32 = 0.7;

/// What the cards were laid out for: a revision, a scale and the zoom of the text, and the tokens' colours.
type LaidFor = (u64, [f32; 2], crate::theme::Colours);

#[derive(Debug, Default)]
pub(crate) struct MapView {
    map: Option<(u64, Map)>,
    laid: Option<(LaidFor, Arc<Vec<Card>>)>,
    /// The part of the map on screen, and the size it is shown in; `None` before the first frame.
    view: Option<(Rect, Vec2)>,
    /// The centre has the keyboard, and isn't a block.
    centre: bool,
    /// The widget of the chosen card at the last frame.
    focused: Option<Id>,
    /// The text being composed with an input method, not in the document yet.
    composing: Option<String>,
    /// The chosen card's text at the last frame, to know where its first and last lines are.
    galley: Option<Arc<Galley>>,
    /// Bring the chosen card into view.
    reveal: bool,
    whole: bool,
    /// `Shift+Tab`: the keyboard goes to the buttons.
    to_buttons: bool,
}

/// An idea as drawn, in the map's own coordinates.
#[derive(Debug)]
struct Card {
    rect: Rect,
    /// Where its text starts.
    text: Pos2,
    galley: Arc<Galley>,
    /// The start of its text on the page.
    preview: Option<Arc<Galley>>,
    /// Which branch of the centre it is on; `None` for the centre.
    branch: Option<usize>,
}

/// An idea dragged to another.
struct Dragged(BlockId);

/// What a key does to the map.
enum Act {
    Run(Command),
    /// The caret goes to this idea, at the end of its text or at its start.
    Go(usize, bool),
    /// An empty idea goes away.
    Remove,
    Buttons,
    Close,
}

impl MapView {
    fn tree(&mut self, doc: &Document) -> &Map {
        let rev = doc.revision();
        if self.map.as_ref().is_some_and(|(r, _)| *r != rev) {
            self.map = None;
        }
        &self.map.get_or_insert_with(|| (rev, Map::of(doc))).1
    }

    /// The chosen idea: the one the document's caret is in.
    fn chosen(&mut self, doc: &Document, caret: BlockId) -> usize {
        let centre = self.centre;
        let map = self.tree(doc);
        if centre && map.ideas()[0].block.is_none() {
            return 0;
        }
        map.idea_at(doc, caret)
    }

    fn go(&mut self, ed: &mut Editor, n: usize, end: bool) {
        let block = self.tree(ed.doc()).ideas()[n].block;
        self.centre = block.is_none();
        self.reveal = true;
        if let Some(b) = block.and_then(|b| ed.doc().get(b)) {
            let at = if end { b.char_len() } else { 0 };
            ed.set_selection(Selection::caret(Pos::new(b.id, at)));
        }
    }

    /// Runs a command on the chosen idea. `None` for a command the map doesn't have.
    pub(crate) fn run(
        &mut self,
        ed: &mut Editor,
        cmd: Command,
        now: f64,
    ) -> Option<Result<(), Refused>> {
        let n = self.chosen(ed.doc(), ed.selection().head.block);
        let idea = self.tree(ed.doc()).ideas()[n].clone();
        let own = idea.block.and_then(|b| ed.doc().get(b));
        let kind = own.map(|b| b.kind.clone());
        // An empty idea takes its place before it is written: it moves, rather than getting others.
        let empty = own.is_some_and(|b| b.text.is_empty())
            && idea.parent.is_some()
            && idea.blocks.len() == 1;
        let step = |ed: &mut Editor, step| match idea.block {
            Some(b) => ed.move_idea(b, step, now),
            None => Err(Refused::Nowhere),
        };
        let turn = |ed: &mut Editor, to: BlockKind| match idea.block {
            Some(b) => ed.turn_idea(b, &to, now),
            None => Err(Refused::Nowhere),
        };
        let list = |ordered, checked| BlockKind::ListItem { ordered, checked };
        let done = match cmd {
            Command::IdeaBeside if empty => step(ed, Step::Out),
            Command::IdeaUnder if empty => step(ed, Step::In),
            // The empty document's only idea is its centre: it is written first.
            Command::IdeaBeside | Command::IdeaUnder if kind == Some(BlockKind::Paragraph) => {
                Ok(())
            }
            Command::IdeaBeside | Command::IdeaUnder => {
                let child = cmd == Command::IdeaUnder;
                ed.add_idea(idea.block, child, now).map(|_| ())
            }
            Command::IdeaIn => step(ed, Step::In),
            Command::IdeaOut => step(ed, Step::Out),
            Command::MoveUp | Command::MoveSectionUp => step(ed, Step::Up),
            Command::MoveDown | Command::MoveSectionDown => step(ed, Step::Down),
            Command::DeleteBlocks => match idea.block {
                Some(b) => ed.delete_idea(b, now),
                None => Err(Refused::Nowhere),
            },
            Command::ToggleChecked => match (idea.block, kind) {
                (
                    Some(b),
                    Some(BlockKind::ListItem {
                        checked: Some(_), ..
                    }),
                ) => {
                    ed.toggle_checked_block(b, now);
                    Ok(())
                }
                _ => turn(ed, list(false, Some(false))),
            },
            Command::BulletList => turn(ed, list(false, None)),
            Command::NumberedList => turn(ed, list(true, None)),
            Command::Checklist => turn(ed, list(false, Some(false))),
            Command::Heading(l) => turn(ed, BlockKind::Heading(l)),
            Command::Undo => {
                ed.undo();
                Ok(())
            }
            Command::Redo => {
                ed.redo();
                Ok(())
            }
            Command::LineBreak => {
                ed.line_break(now);
                Ok(())
            }
            _ if cmd.mark().is_some() => {
                if idea.block == Some(ed.selection().head.block) {
                    cmd.run(ed, now);
                }
                Ok(())
            }
            _ => return None,
        };
        if done.is_ok() {
            self.centre = false;
            self.reveal = true;
        }
        Some(done)
    }

    /// What a key does; `None` leaves it to the text.
    fn act(&mut self, ed: &Editor, key: Key, m: Modifiers) -> Option<Act> {
        let sel = ed.selection();
        let n = self.chosen(ed.doc(), sel.head.block);
        let galley = self.galley.clone();
        let ideas = self.tree(ed.doc()).ideas();
        let own = ideas[n].block.and_then(|b| ed.doc().get(b));
        if key == Key::Escape && m.is_none() {
            return Some(Act::Close);
        }
        if key == Key::Tab && m == Modifiers::SHIFT {
            return Some(Act::Buttons);
        }
        if let Some(cmd) = commands::for_map_key(key, m) {
            // The text's own.
            let text = matches!(cmd, Command::SelectAll | Command::Table(_));
            return (!text).then_some(Act::Run(cmd));
        }
        if !m.is_none() {
            return None;
        }
        let caret = sel.is_caret();
        let len = own.map_or(0, |b| b.char_len());
        let row = |offset| {
            let g = galley.as_ref()?;
            Some((g.layout_from_cursor(CCursor::new(offset)).row, g.rows.len()))
        };
        let row = own.and_then(|_| row(sel.head.offset));
        // The ideas as far from the centre, from top to bottom.
        let mut column = ideas.iter().enumerate();
        let level = |(i, idea): (usize, &Idea)| (idea.depth == ideas[n].depth).then_some(i);
        match key {
            Key::ArrowLeft if own.is_none() || (caret && sel.head.offset == 0) => {
                ideas[n].parent.map(|p| Act::Go(p, false))
            }
            Key::ArrowRight if own.is_none() || (caret && sel.head.offset == len) => {
                ideas[n].children.first().map(|c| Act::Go(*c, true))
            }
            Key::ArrowUp if row.is_none_or(|(r, _)| r == 0) => {
                let above = column.filter_map(level).take_while(|i| *i < n).last();
                above.map(|i| Act::Go(i, true))
            }
            Key::ArrowDown if row.is_none_or(|(r, rows)| r + 1 >= rows) => {
                let below = column.find_map(|c| level(c).filter(|i| *i > n));
                below.map(|i| Act::Go(i, true))
            }
            Key::Backspace
                if n > 0
                    && own.is_some_and(|b| b.text.is_empty())
                    && ideas[n].blocks.len() == 1 =>
            {
                Some(Act::Remove)
            }
            _ => None,
        }
    }
}

/// The widget where an idea is written.
fn text_id(block: Option<BlockId>) -> Id {
    Id::unique(("feuillet-idea", block))
}

/// Applies to a block the text its card has after a frame: `cursor` is where the caret is in it.
fn write(ed: &mut Editor, block: BlockId, new: &str, cursor: usize, now: f64) {
    let Some(b) = ed.doc().get(block) else { return };
    if b.text == new {
        return;
    }
    let old: Vec<char> = b.text.chars().collect();
    let text: Vec<char> = new.chars().collect();
    // What follows the caret didn't change; before it, what is the same stays, with its marks.
    let most = old.len().min(text.len().saturating_sub(cursor));
    let same = |(a, b): &(&char, &char)| a == b;
    let after = old.iter().rev().zip(text.iter().rev());
    let after = after.take(most).take_while(same).count();
    let most = old.len().min(text.len()) - after;
    let before = old.iter().zip(&text).take(most).take_while(same).count();
    if b.kind == BlockKind::Paragraph {
        // The empty document's first words are its title.
        ed.set_selection(Selection::caret(Pos::new(block, 0)));
        ed.set_kind(BlockKind::Heading(1), now);
    }
    let sel = Selection {
        anchor: Pos::new(block, before),
        head: Pos::new(block, old.len() - after),
    };
    if ed.selection() != sel {
        ed.set_selection(sel);
    }
    let typed: String = text[before..text.len() - after].iter().collect();
    // An idea is one block.
    let typed = typed.replace("\r\n", " ").replace(['\n', '\r'], " ");
    if typed.is_empty() {
        ed.delete_selection(now);
    } else {
        ed.type_text(&typed, now);
    }
}

fn job(text: &str, marks: &[Span], kind: &BlockKind, tokens: &Tokens) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = tokens.map_text_width;
    let len = text.chars().count();
    let mut cuts: Vec<usize> = marks.iter().flat_map(|s| [s.start, s.end]).collect();
    cuts.extend([0, len]);
    cuts.retain(|c| *c <= len);
    cuts.sort_unstable();
    cuts.dedup();
    let mut chars = text.chars();
    for w in cuts.windows(2) {
        let part: String = chars.by_ref().take(w[1] - w[0]).collect();
        job.append(
            &part,
            0.0,
            tokens.map_format(kind, &spans::marks_at(marks, w[0])),
        );
    }
    if text.is_empty() {
        job.append("", 0.0, tokens.map_format(kind, &[]));
    }
    job
}

/// The first words of an idea's text on the page, on two lines.
fn preview(doc: &Document, idea: &Idea, tokens: &Tokens) -> Option<LayoutJob> {
    let blocks = || idea.body.iter().map(|i| &doc.blocks()[*i]);
    let words = blocks()
        .filter(|b| b.kind.converts())
        .map(comments::without)
        .find(|t| !t.trim().is_empty());
    let text = match words {
        Some(t) => t.replace('\n', " "),
        // A table, a picture…
        None if blocks().any(|b| b.kind != BlockKind::Paragraph) => "…".to_owned(),
        None => return None,
    };
    let mut job = LayoutJob::simple(
        text,
        tokens.map_note_font(),
        tokens.muted,
        tokens.map_text_width,
    );
    job.wrap.max_rows = 2;
    Some(job)
}

fn checked(doc: &Document, idea: &Idea) -> Option<bool> {
    match doc.get(idea.block?)?.kind {
        BlockKind::ListItem { checked, .. } => checked,
        _ => None,
    }
}

/// Lays the ideas out: each to the right of the one it is under, in the middle of its own.
fn lay_out(ui: &Ui, doc: &Document, map: &Map, name: &str, tokens: &Tokens) -> Vec<Card> {
    let ideas = map.ideas();
    let pad = tokens.map_pad;
    let mut cards: Vec<Card> = Vec::with_capacity(ideas.len());
    for (i, idea) in ideas.iter().enumerate() {
        let job = match idea.block.and_then(|b| doc.get(b)) {
            Some(b) => {
                // The identifier other documents link to is hidden, as on the page.
                let chars: Vec<char> = b.text.chars().collect();
                let end = inline::trailing_block_id(&chars).map_or(chars.len(), |(at, _)| at);
                let text: String = chars[..end].iter().collect();
                job(&text, &b.spans, &b.kind, tokens)
            }
            None => job(name, &[], &BlockKind::Heading(1), tokens),
        };
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        let preview = preview(doc, idea, tokens).map(|j| ui.fonts_mut(|f| f.layout_job(j)));
        let mut size = galley.size();
        if let Some(p) = &preview {
            size = egui::vec2(size.x.max(p.size().x), size.y + p.size().y);
        }
        size.x = size.x.max(tokens.map_text_min);
        let mut text = pad;
        if checked(doc, idea).is_some() {
            text.x += tokens.map_check;
        }
        // Where they go comes next.
        cards.push(Card {
            rect: Rect::from_min_size(Pos2::ZERO, size + text + pad),
            text: text.to_pos2(),
            galley,
            preview,
            branch: match idea.parent {
                None => None,
                Some(0) => ideas[0].children.iter().position(|c| *c == i),
                Some(p) => cards[p].branch,
            },
        });
    }
    // The height of each idea with those under it, from the last ones back.
    let gap = tokens.map_gap;
    let mut heights: Vec<f32> = cards.iter().map(|c| c.rect.height()).collect();
    let under = |heights: &[f32], i: usize| {
        let all: f32 = ideas[i].children.iter().map(|c| heights[*c] + gap.y).sum();
        (all - gap.y).max(0.0)
    };
    for i in (0..ideas.len()).rev() {
        heights[i] = heights[i].max(under(&heights, i));
    }
    let mut tops = vec![0.0; ideas.len()];
    for (i, idea) in ideas.iter().enumerate() {
        let x = idea.parent.map_or(0.0, |p| cards[p].rect.right() + gap.x);
        let card = &mut cards[i];
        let y = tops[i] + (heights[i] - card.rect.height()) / 2.0;
        let by = egui::vec2(x, y);
        card.rect = card.rect.translate(by);
        card.text += by;
        let mut top = tops[i] + (heights[i] - under(&heights, i)) / 2.0;
        for c in &idea.children {
            tops[*c] = top;
            top += heights[*c] + gap.y;
        }
    }
    cards
}

impl App {
    /// Shows the map, or the page again.
    pub(crate) fn toggle_map(&mut self) {
        let open = self.map.is_some();
        self.show_the_page();
        if !open && self.has_doc() {
            self.map = Some(MapView::default());
            // At the start of a title, where a document opens, the arrows would first go through its text.
            let ed = &mut self.view.editor;
            let sel = ed.selection();
            if sel.is_caret() && sel.head.offset == 0 {
                ed.move_caret(Motion::BlockEnd, false);
            }
        }
        self.view.focus();
    }

    /// Runs a command on the map: from its keys, or from the palette, which opens it for the commands only
    /// the map has. False when the command is the page's.
    pub(crate) fn run_map_command(&mut self, cmd: Command, now: f64) -> bool {
        if self.map.is_none() && cmd.is_idea() {
            self.toggle_map();
        }
        let Some(map) = &mut self.map else {
            // No document: there is nothing to do it to.
            return cmd.is_idea();
        };
        let Some(done) = map.run(&mut self.view.editor, cmd, now) else {
            return false;
        };
        self.say_refused(done.err());
        true
    }

    /// Says why an idea didn't move, when it can be mended. At the edge of the map nothing is said, as for a
    /// block at the edge of the page.
    fn say_refused(&mut self, why: Option<Refused>) {
        let text = match why {
            Some(Refused::HasText) => {
                tr("This idea has text of its own, which a list item can't hold.")
            }
            Some(Refused::TooDeep) => {
                tr("Headings have six levels at most. Turn this idea into a list first.")
            }
            Some(Refused::Nowhere) | None => return,
        };
        self.set_notice(text.to_owned());
    }

    /// The keys the map takes before the text of the chosen card.
    fn map_keys(&mut self, ui: &Ui, now: f64) {
        let focused = self.map.as_ref().and_then(|m| m.focused);
        let composing = self.map.as_ref().is_some_and(|m| m.composing.is_some());
        let ime = ui.input(|i| i.events.iter().any(|e| matches!(e, Event::Ime(_))));
        if composing || ime || focused.is_none_or(|f| !ui.memory(|m| m.has_focus(f))) {
            return;
        }
        let events = ui.input_mut(|i| std::mem::take(&mut i.events));
        let mut kept: Vec<Event> = Vec::new();
        for e in events {
            let act = match (&e, &mut self.map) {
                (
                    Event::Key {
                        key,
                        modifiers,
                        pressed: true,
                        ..
                    },
                    Some(map),
                ) => map.act(&self.view.editor, *key, *modifiers),
                _ => None,
            };
            let Some(act) = act else {
                kept.push(e);
                continue;
            };
            // What was typed before the key, in the same frame, goes where the caret was.
            kept.retain(|k| {
                let Event::Text(t) = k else { return true };
                if let Some(map) = &mut self.map {
                    let ed = &mut self.view.editor;
                    let n = map.chosen(ed.doc(), ed.selection().head.block);
                    if map.tree(ed.doc()).ideas()[n].block == Some(ed.selection().head.block) {
                        ed.type_text(t, now);
                    }
                }
                false
            });
            match act {
                Act::Close => {
                    self.show_the_page();
                    self.view.focus();
                }
                Act::Buttons => {
                    if let Some(m) = &mut self.map {
                        m.to_buttons = true;
                    }
                }
                Act::Go(n, end) => {
                    if let Some(m) = &mut self.map {
                        m.go(&mut self.view.editor, n, end);
                    }
                }
                Act::Remove => {
                    self.run_map_command(Command::DeleteBlocks, now);
                }
                Act::Run(Command::PastePlain) => {
                    // Text is always pasted plain here.
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                }
                Act::Run(cmd) => {
                    if !self.run_map_command(cmd, now) {
                        // Finding, links, the assistant…: they are the page's.
                        self.show_the_page();
                        self.view.focus();
                        self.view.run_command(ui.ctx(), cmd, now);
                    }
                }
            }
        }
        ui.input_mut(|i| i.events = kept);
    }

    pub(crate) fn show_map(&mut self, ui: &mut Ui, tokens: &Tokens) {
        let now = ui.input(|i| i.time);
        self.use_typography();
        self.map_keys(ui, now);
        let Some(mut m) = self.map.take() else {
            // Closed by a key: the page is there on the next frame.
            ui.ctx().request_repaint();
            return;
        };
        let open = self.map_buttons(ui, &mut m);
        // What is open over the map keeps the keyboard.
        let free = !self.something_has_the_keyboard();
        let name = self.session.as_ref().map(|s| s.name());
        let name = name.map_or_else(|| tr("Mind map").to_owned(), |n| n.to_string());
        let refused = m.show(ui, &mut self.view.editor, &name, tokens, free, now);
        if open {
            self.map = Some(m);
        } else {
            self.view.focus();
            ui.ctx().request_repaint();
        }
        self.say_refused(refused);
    }

    /// The line above the map. False when the user goes back to the page.
    fn map_buttons(&self, ui: &mut Ui, m: &mut MapView) -> bool {
        let mut open = true;
        Frame::NONE
            .inner_margin(Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let keys = Command::MapView.shortcut_text(ui.ctx());
                    let back = format!("{} ({})", tr("Back to the page"), keys.unwrap_or_default());
                    let r = ui.button(back);
                    if std::mem::take(&mut m.to_buttons) {
                        r.request_focus();
                    }
                    open = !r.clicked();
                    m.whole |= ui.button(tr("Show the whole map")).clicked();
                    ui.weak(tr(
                        "Enter adds an idea beside, Tab one under it. Drag an idea onto another to move it.",
                    ));
                });
            });
        open
    }
}

impl MapView {
    /// Draws the map and lets the user write in it. `free`: nothing else needs the keyboard.
    fn show(
        &mut self,
        ui: &mut Ui,
        ed: &mut Editor,
        name: &str,
        tokens: &Tokens,
        free: bool,
        now: f64,
    ) -> Option<Refused> {
        let cards = self.cards(ui, ed.doc(), name, tokens);
        let chosen = self.chosen(ed.doc(), ed.selection().head.block);
        let map = self.tree(ed.doc()).clone();
        let id = text_id(map.ideas()[chosen].block);
        let holder = ui.memory(|m| m.focused());
        if free && self.focused != Some(id) && (holder.is_none() || holder == self.focused)
            || free && holder.is_none()
        {
            ui.memory_mut(|m| m.request_focus(id));
        }
        if self.focused != Some(id) {
            self.composing = None;
            self.focused = Some(id);
        }
        let mut view = self.place(ui, &cards, chosen);
        let mut dropped = None;
        let mut clicked = None;
        Scene::new()
            .zoom_range(MIN_ZOOM..=1.0)
            .max_inner_size(Vec2::ZERO)
            .show(ui, &mut view, |ui| {
                let tree = ui.scope_id().with("map");
                // The outline of the checkboxes: their fill alone is too close to the page.
                let line = Stroke::new(1.0, tokens.muted);
                ui.visuals_mut().widgets.inactive.bg_stroke = line;
                let screen = ui.ctx().layer_transform_to_global(ui.layer_id());
                let screen = screen.unwrap_or_default();
                ui.ctx().accesskit_node_builder(ui.unique_id(), |n| {
                    n.set_role(egui::accesskit::Role::Tree);
                    n.set_label(tr("Mind map"));
                    // egui gives the places of the cards on the map: this makes them places on the screen.
                    let (by, zoom) = (screen.translation, f64::from(screen.scaling));
                    let by = [f64::from(by.x), f64::from(by.y)];
                    n.set_transform(egui::accesskit::Affine::new([
                        zoom, 0.0, 0.0, zoom, by[0], by[1],
                    ]));
                });
                let branch = |c: &Card| match c.branch {
                    Some(b) => tokens.accent(Family::ALL[b % Family::ALL.len()]),
                    None => tokens.text,
                };
                let seen = ui.clip_rect();
                for (i, idea) in map.ideas().iter().enumerate() {
                    let Some(p) = idea.parent else { continue };
                    let (a, b) = (cards[p].rect.right_center(), cards[i].rect.left_center());
                    if seen.intersects(Rect::from_two_pos(a, b).expand(1.0)) {
                        let bend = egui::vec2(tokens.map_gap.x / 2.0, 0.0);
                        let stroke = Stroke::new(tokens.map_line, branch(&cards[i]));
                        ui.painter()
                            .add(egui::epaint::CubicBezierShape::from_points_stroke(
                                [a, a + bend, b - bend, b],
                                false,
                                egui::Color32::TRANSPARENT,
                                stroke,
                            ));
                    }
                }
                for (i, (idea, card)) in map.ideas().iter().zip(cards.iter()).enumerate() {
                    let on = i == chosen;
                    let sense = if idea.parent.is_some() {
                        Sense::click_and_drag()
                    } else {
                        Sense::click()
                    };
                    let r = ui.interact(card.rect, tree.with(("card", idea.block)), sense);
                    if let Some(b) = idea.block {
                        r.dnd_set_drag_payload(Dragged(b));
                    }
                    if r.clicked() || (r.has_focus() && !on) {
                        clicked = Some(i);
                    }
                    let target = r.dnd_hover_payload::<Dragged>().is_some() && !r.dragged();
                    if let Some(d) = r.dnd_release_payload::<Dragged>()
                        && Some(d.0) != idea.block
                    {
                        dropped = Some((d.0, idea.block));
                    }
                    if r.dragged() {
                        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                    }
                    if seen.intersects(card.rect) || on {
                        paint(
                            ui,
                            card,
                            branch(card),
                            on,
                            target,
                            idea.parent.is_none(),
                            tokens,
                        );
                    }
                    if let Some(mut done) = checked(ed.doc(), idea) {
                        let room = egui::vec2(tokens.map_check, card.galley.size().y);
                        let at = egui::pos2(card.rect.left() + tokens.map_pad.x, card.text.y);
                        let r = ui.put(
                            Rect::from_min_size(at, room),
                            egui::Checkbox::without_text(&mut done),
                        );
                        let text = card.galley.text().to_owned();
                        ui.ctx().accesskit_node_builder(r.id, |n| n.set_label(text));
                        if let Some(b) = idea.block.filter(|_| r.changed()) {
                            ed.toggle_checked_block(b, now);
                        }
                    }
                    let level = idea.depth + 1;
                    if !on {
                        let text = card.galley.text();
                        r.widget_info(|| WidgetInfo::labeled(egui::Role::TreeItem, true, text));
                        ui.ctx()
                            .accesskit_node_builder(r.id, |n| n.set_level(level));
                        if seen.intersects(card.rect) {
                            ui.painter()
                                .galley(card.text, Arc::clone(&card.galley), tokens.text);
                        }
                        continue;
                    }
                    match idea.block {
                        Some(b) => self.write_card(ui, ed, b, card, tokens, now),
                        None => {
                            // The document's name isn't written here.
                            let r = ui.interact(card.rect.shrink(1.0), id, Sense::click());
                            r.widget_info(|| {
                                WidgetInfo::labeled(egui::Role::TreeItem, true, card.galley.text())
                            });
                            ui.memory_mut(|m| m.set_focus_lock_filter(id, KEYS));
                            ui.painter()
                                .galley(card.text, Arc::clone(&card.galley), tokens.text);
                        }
                    }
                    ui.ctx().accesskit_node_builder(id, |n| {
                        n.set_level(level);
                        n.set_selected(true);
                    });
                }
            });
        if let Some((_, size)) = &self.view {
            self.view = Some((view, *size));
        }
        if let Some(n) = clicked.filter(|n| *n != chosen && dropped.is_none()) {
            self.go(ed, n, true);
            ui.memory_mut(|m| m.request_focus(text_id(map.ideas()[n].block)));
            ui.ctx().request_repaint();
        }
        let (block, under) = dropped?;
        ui.ctx().request_repaint();
        match ed.put_idea(block, under, now) {
            Ok(()) => {
                let n = self.tree(ed.doc()).idea_at(ed.doc(), block);
                self.go(ed, n, true);
                None
            }
            Err(e) => Some(e),
        }
    }

    fn cards(&mut self, ui: &Ui, doc: &Document, name: &str, tokens: &Tokens) -> Arc<Vec<Card>> {
        let scale = [ui.ctx().pixels_per_point(), tokens.zoom];
        let key = (doc.revision(), scale, tokens.colours);
        if let Some((laid, cards)) = &self.laid
            && *laid == key
        {
            return Arc::clone(cards);
        }
        // The cards move when their size changes: the chosen one stays in view.
        self.reveal |= self.laid.as_ref().is_some_and(|l| l.0.1 != scale);
        let cards = Arc::new(lay_out(ui, doc, self.tree(doc), name, tokens));
        self.laid = Some((key, Arc::clone(&cards)));
        cards
    }

    /// The part of the map to show: the same as before, moved to have the chosen card in it.
    fn place(&mut self, ui: &Ui, cards: &[Card], chosen: usize) -> Rect {
        let size = ui.available_size_before_wrap().max(Vec2::splat(1.0));
        let card = cards[chosen].rect;
        let margin = Vec2::splat(margin_in(size));
        let first = self.view.is_none();
        if first || std::mem::take(&mut self.whole) {
            let all = cards.iter().fold(card, |all, c| all.union(c.rect));
            let fit = (size / (all.size() + 2.0 * margin)).min_elem().min(1.0);
            let view = if !first || fit >= READABLE {
                Rect::from_center_size(all.center(), size / fit.max(MIN_ZOOM))
            } else {
                Rect::from_center_size(card.center(), size)
            };
            self.reveal = false;
            self.view = Some((view, size));
            return view;
        }
        let (mut view, before) = self.view.unwrap_or((card, size));
        if before != size {
            // The window or the sidebar changed: the zoom stays.
            view = Rect::from_center_size(view.center(), view.size() * (size / before));
        }
        if std::mem::take(&mut self.reveal) {
            let inner = view.shrink2(margin.min(view.size() / 4.0));
            let by = |low: f32, high: f32, from: f32, to: f32| {
                // A card larger than the window shows its start.
                (high - to).max(0.0).min(low - from) + (low - from).min(0.0)
            };
            view = view.translate(egui::vec2(
                by(card.left(), card.right(), inner.left(), inner.right()),
                by(card.top(), card.bottom(), inner.top(), inner.bottom()),
            ));
        }
        self.view = Some((view, size));
        view
    }

    /// The chosen card's text, being written.
    fn write_card(
        &mut self,
        ui: &mut Ui,
        ed: &mut Editor,
        block: BlockId,
        card: &Card,
        tokens: &Tokens,
        now: f64,
    ) {
        let Some(b) = ed.doc().get(block) else { return };
        let id = text_id(Some(block));
        let (kind, marks, len) = (b.kind.clone(), b.spans.clone(), b.char_len());
        let sel = ed.selection();
        // The caret can be in the text under the heading: it stays there until something is done here.
        let (anchor, head) = if sel.head.block == block && sel.anchor.block == block {
            (sel.anchor.offset, sel.head.offset)
        } else {
            (len, len)
        };
        // Read first: the text takes these events. Without one, a composition goes on.
        let mut composing = self.composing.is_some();
        ui.input(|i| {
            for e in &i.events {
                if let Event::Ime(e) = e {
                    composing = matches!(e, ImeEvent::Preedit { text, .. } if !text.is_empty());
                }
            }
        });
        let mut text = self.composing.take().unwrap_or_else(|| {
            let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            let range = CCursorRange::two(CCursor::new(anchor), CCursor::new(head));
            state.cursor.set_char_range(Some(range));
            state.store(ui.ctx(), id);
            b.text.clone()
        });
        let place = Rect::from_min_max(card.text, card.rect.max - tokens.map_pad);
        let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, _: f32| {
            ui.fonts_mut(|f| f.layout_job(job(text.as_str(), &marks, &kind, tokens)))
        };
        let out = ui
            .scope_builder(UiBuilder::new().max_rect(place), |ui| {
                TextEdit::multiline(&mut text)
                    .id(id)
                    .frame(Frame::NONE)
                    .margin(Margin::ZERO)
                    .desired_rows(1)
                    .desired_width(place.width())
                    .hint_text(tr("New idea"))
                    .event_filter(KEYS)
                    .layouter(&mut layouter)
                    .show(ui)
            })
            .inner;
        ui.ctx()
            .accesskit_node_builder(id, |n| n.set_label(tr("Idea")));
        self.galley = Some(Arc::clone(&out.galley));
        let Some(range) = out.cursor_range else {
            return;
        };
        let (a, h) = (range.secondary.index.into(), range.primary.index.into());
        if composing {
            self.composing = Some(text);
        } else if text != ed_text(ed, block) {
            write(ed, block, &text, h, now);
            self.reveal = true;
            ui.ctx().request_repaint();
        } else if (a, h) != (anchor, head) {
            ed.set_selection(Selection {
                anchor: Pos::new(block, a),
                head: Pos::new(block, h),
            });
        }
    }
}

fn ed_text(ed: &Editor, block: BlockId) -> &str {
    ed.doc().get(block).map_or("", |b| b.text.as_str())
}

/// The keys the chosen card keeps for itself.
const KEYS: EventFilter = EventFilter {
    tab: true,
    horizontal_arrows: true,
    vertical_arrows: true,
    escape: true,
};

/// Room kept around the chosen card and the whole map.
fn margin_in(size: Vec2) -> f32 {
    (size.min_elem() / 10.0).min(40.0)
}

fn paint(
    ui: &Ui,
    card: &Card,
    colour: egui::Color32,
    on: bool,
    target: bool,
    centre: bool,
    tokens: &Tokens,
) {
    let fill = if centre {
        tokens.code_bg
    } else {
        tokens.page_bg
    };
    let stroke = if on || target {
        Stroke::new(tokens.map_line * 1.75, tokens.picture_ring)
    } else {
        Stroke::new(1.0, colour)
    };
    let p = ui.painter();
    p.rect(
        card.rect,
        tokens.map_radius,
        fill,
        stroke,
        StrokeKind::Inside,
    );
    if let Some(preview) = &card.preview {
        let at = egui::pos2(
            card.text.x,
            card.rect.bottom() - tokens.map_pad.y - preview.size().y,
        );
        p.galley(at, Arc::clone(preview), tokens.muted);
    }
}
