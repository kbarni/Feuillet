//! The block editor widget. Each block is laid out as its own galley; this widget owns the caret and the
//! selection for the whole document, so a selection can span blocks. Edits go through
//! [`feuillet_core::Editor`] commands only (CLAUDE.md, rule 12).

mod layout;

use std::sync::Arc;

use egui::text::{CCursor, CharIndex, Galley};
use egui::{
    Event, EventFilter, ImeEvent, Key, Modifiers, Pos2, Rect, Role, ScrollArea, Sense, Stroke, Ui,
    Vec2, WidgetInfo, pos2, vec2,
};
use feuillet_core::{BlockKind, Editor, Motion, Pos, Selection, text};

use crate::i18n::tr;
use crate::theme::Tokens;
use layout::{Layout, Marker, Placed};

/// Two presses closer than this (seconds) and this distance (points) count as a double or triple click.
const MULTI_CLICK_TIME: f64 = 0.4;
const MULTI_CLICK_DIST: f32 = 6.0;

#[derive(Clone, Copy, Debug)]
enum DragMode {
    Char,
    /// Extends by whole words; the word first double-clicked stays selected.
    Word {
        start: Pos,
        end: Pos,
    },
    /// Extends by whole blocks.
    Block {
        start: Pos,
        end: Pos,
    },
}

/// Counters for the status bar, to check that only visible blocks are painted.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub laid_out: usize,
    pub painted: usize,
}

#[derive(Debug)]
pub struct EditorView {
    pub editor: Editor,
    layout: Layout,
    /// Screen position of the document's top-left corner in the last frame.
    origin: Pos2,
    /// Text being composed by the input method, shown at the caret but not yet in the document.
    preedit: Option<String>,
    /// Preferred x (document coordinates) for repeated up/down moves.
    h_pos: Option<f32>,
    scroll_to_caret: bool,
    drag: Option<DragMode>,
    last_press: Option<(f64, Pos2, u8)>,
    focus_requested: bool,
    viewport_height: f32,
    /// At a soft wrap, the same offset is both the end of one row and the start of the next. The caret is
    /// drawn at the start of the next row, except at this position (after End, or a click past a row's end).
    end_of_row: Option<Pos>,
    /// Last seen (selection, document revision, composing), and when it last changed: the caret stays
    /// solid while the user is active and blinks after.
    activity: (Selection, u64, bool),
    last_activity: f64,
    pub stats: Stats,
}

impl EditorView {
    pub fn new(editor: Editor) -> Self {
        let editor_sel = editor.selection();
        Self {
            editor,
            layout: Layout::default(),
            origin: Pos2::ZERO,
            preedit: None,
            h_pos: None,
            scroll_to_caret: false,
            drag: None,
            last_press: None,
            focus_requested: false,
            viewport_height: 600.0,
            end_of_row: None,
            activity: (editor_sel, 0, false),
            last_activity: 0.0,
            stats: Stats::default(),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, tokens: &Tokens) {
        let id = ui.make_persistent_id("feuillet-editor");
        ScrollArea::vertical()
            .auto_shrink(false)
            .show_viewport(ui, |ui, viewport| {
                self.viewport_height = viewport.height();
                let full_w = ui.available_width();
                let width = (full_w - 2.0 * tokens.page_margin).clamp(120.0, tokens.page_width);
                let left = ((full_w - width) / 2.0).max(tokens.page_margin.min(full_w / 2.0));

                self.relayout(ui, width, tokens);
                let total = vec2(
                    full_w,
                    self.layout.height() + tokens.page_margin + viewport.height() * 0.4,
                );
                let (rect, _) = ui.allocate_exact_size(total, Sense::hover());
                let response = ui.interact(rect, id, Sense::click_and_drag());
                self.origin = rect.min + vec2(left, tokens.page_margin);
                // Accessibility nodes register before the text runs that refer to them.
                response.widget_info(|| {
                    WidgetInfo::labeled(Role::MultilineTextInput, true, tr("Document"))
                });
                if response.contains_pointer() || self.drag.is_some() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
                }

                if !self.focus_requested {
                    response.request_focus();
                    self.focus_requested = true;
                }
                if response.has_focus() {
                    ui.memory_mut(|m| {
                        m.set_focus_lock_filter(
                            id,
                            EventFilter {
                                tab: true,
                                horizontal_arrows: true,
                                vertical_arrows: true,
                                escape: false,
                            },
                        );
                    });
                    self.handle_keyboard(ui, width, tokens);
                }
                self.handle_pointer(ui, &response, width, tokens);
                self.relayout(ui, width, tokens);

                self.paint(ui, viewport, tokens);

                let caret = self
                    .caret_rect(self.editor.selection().head)
                    .map(|r| r.translate(self.origin.to_vec2()));
                if let Some(caret) = caret {
                    if response.has_focus() && self.caret_visible(ui, tokens) {
                        ui.painter().rect_filled(
                            Rect::from_min_size(
                                caret.min,
                                vec2(tokens.caret_width, caret.height()),
                            ),
                            0.0,
                            tokens.caret,
                        );
                    }
                    if response.has_focus() {
                        // Report the caret every frame, blinking or not: without it the IME turns off.
                        let to_global = ui
                            .ctx()
                            .layer_transform_to_global(ui.layer_id())
                            .unwrap_or_default();
                        ui.output_mut(|o| {
                            o.ime = Some(egui::output::IMEOutput {
                                purpose: egui::IMEPurpose::Normal,
                                rect: to_global * ui.clip_rect(),
                                cursor_rect: to_global * caret,
                                should_interrupt_composition: false,
                            });
                        });
                    }
                    if self.scroll_to_caret {
                        ui.scroll_to_rect(caret.expand2(vec2(0.0, 24.0)), None);
                    }
                }
                self.scroll_to_caret = false;
                self.expose_accessibility(ui, id, viewport, tokens);
            });
    }

    /// Whether the caret is in the "on" phase of its blink, scheduling the repaint for the next change.
    fn caret_visible(&mut self, ui: &Ui, tokens: &Tokens) -> bool {
        let now = ui.input(|i| i.time);
        let state = (
            self.editor.selection(),
            self.editor.doc().revision(),
            self.preedit.is_some(),
        );
        if state != self.activity {
            self.activity = state;
            self.last_activity = now;
        }
        let window_focused = ui.input(|i| i.viewport().focused).unwrap_or(true);
        if !tokens.caret_blink || !window_focused {
            return true;
        }
        let (on, off) = (f64::from(tokens.caret_on), f64::from(tokens.caret_off));
        // Solid for a moment after any activity, then blink.
        let phase = (now - self.last_activity) % (on + off);
        let (visible, wait) = if phase < on {
            (true, on - phase)
        } else {
            (false, on + off - phase)
        };
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(wait.max(0.01)));
        visible
    }

    fn relayout(&mut self, ui: &Ui, width: f32, tokens: &Tokens) {
        let preedit = self
            .preedit
            .as_deref()
            .map(|p| (self.editor.selection().head, p));
        self.stats.laid_out =
            self.layout
                .update(ui.ctx(), self.editor.doc(), width, tokens, preedit);
    }

    /// Words in the document, kept up to date by the layout pass.
    pub fn word_count(&self) -> usize {
        self.layout.words()
    }

    /// Where a document position is on screen (the caret's top), as of the last frame. Used by tests and,
    /// later, the automation interface.
    pub fn screen_pos(&self, pos: Pos) -> Option<Pos2> {
        self.caret_rect(pos)
            .map(|r| r.left_center() + self.origin.to_vec2())
    }

    // ---- geometry -------------------------------------------------------------------------------------

    fn placed(&self, pos: Pos) -> Option<(usize, &Placed)> {
        let i = self.editor.doc().index_of(pos.block)?;
        self.layout.blocks().get(i).map(|p| (i, p))
    }

    /// The caret rectangle for `pos`, in document coordinates.
    fn caret_rect(&self, pos: Pos) -> Option<Rect> {
        let (_, p) = self.placed(pos)?;
        let mut offset = pos.offset;
        if p.has_preedit
            && let Some(pre) = &self.preedit
        {
            offset += text::char_len(pre);
        }
        let mut cc = self.cc(pos);
        cc.index = CharIndex(offset);
        let r = p.galley.pos_from_cursor(cc);
        Some(r.translate(vec2(p.x, p.top)))
    }

    /// The galley cursor for a position, with its row affinity (see [`EditorView::end_of_row`]).
    fn cc(&self, pos: Pos) -> CCursor {
        CCursor {
            index: CharIndex(pos.offset),
            prefer_next_row: self.end_of_row != Some(pos),
        }
    }

    /// Remembers that the caret at `pos` belongs to the end of the earlier row, when `prefer_next_row` is
    /// false.
    fn set_affinity(&mut self, pos: Pos, prefer_next_row: bool) {
        self.end_of_row = (!prefer_next_row).then_some(pos);
    }

    /// The document position under a point in document coordinates.
    fn hit(&self, local: Pos2) -> Pos {
        self.hit_affine(local).0
    }

    /// Like [`EditorView::hit`], also returning the row affinity of the hit.
    fn hit_affine(&self, local: Pos2) -> (Pos, bool) {
        let blocks = self.layout.blocks();
        let i = blocks
            .partition_point(|b| b.top + b.height < local.y)
            .min(blocks.len().saturating_sub(1));
        match blocks.get(i) {
            Some(b) => {
                let c = b
                    .galley
                    .cursor_from_pos(vec2(local.x - b.x, local.y - b.top));
                (Pos::new(b.id, c.index.0), c.prefer_next_row)
            }
            None => (self.editor.selection().head, true),
        }
    }

    /// Up or down one visual line, crossing into the next block at the same x.
    fn vertical(&self, pos: Pos, down: bool) -> (Pos, Option<f32>, bool) {
        let Some((i, p)) = self.placed(pos) else {
            return (pos, None, true);
        };
        let cc = self.cc(pos);
        let row = p.galley.layout_from_cursor(cc).row;
        let x = self
            .h_pos
            .unwrap_or_else(|| p.x + p.galley.pos_from_cursor(cc).center().x);
        let blocks = self.layout.blocks();
        let inside = if down {
            row + 1 < p.galley.rows.len()
        } else {
            row > 0
        };
        if inside {
            let (nc, _) = if down {
                p.galley.cursor_down_one_row(&cc, Some(x - p.x))
            } else {
                p.galley.cursor_up_one_row(&cc, Some(x - p.x))
            };
            return (Pos::new(p.id, nc.index.0), Some(x), nc.prefer_next_row);
        }
        let next = if down {
            blocks.get(i + 1)
        } else {
            i.checked_sub(1).and_then(|j| blocks.get(j))
        };
        match next {
            Some(n) => {
                let r = if down {
                    n.galley.rows.first()
                } else {
                    n.galley.rows.last()
                };
                let y = r.map_or(0.0, |r| (r.min_y() + r.max_y()) / 2.0);
                let nc = n.galley.cursor_from_pos(vec2(x - n.x, y));
                (Pos::new(n.id, nc.index.0), Some(x), nc.prefer_next_row)
            }
            // Past the first or last line: go to the start or end of the document.
            None => {
                let motion = if down {
                    Motion::DocEnd
                } else {
                    Motion::DocStart
                };
                (self.editor.motion_target(pos, motion), Some(x), true)
            }
        }
    }

    /// Start or end of the visual line (wrapped row) the position is on.
    fn line_edge(&self, pos: Pos, end: bool) -> Pos {
        let Some((_, p)) = self.placed(pos) else {
            return pos;
        };
        let row = p.galley.layout_from_cursor(self.cc(pos)).row;
        let start: usize = p.galley.rows[..row]
            .iter()
            .map(|r| r.char_count_including_newline().0)
            .sum();
        let offset = if end {
            start + p.galley.rows[row].char_count_excluding_newline().0
        } else {
            start
        };
        Pos::new(p.id, offset)
    }

    fn page(&self, pos: Pos, down: bool) -> Pos {
        let Some(r) = self.caret_rect(pos) else {
            return pos;
        };
        let dy = self.viewport_height * 0.9 * if down { 1.0 } else { -1.0 };
        let x = self.h_pos.unwrap_or(r.center().x);
        self.hit(pos2(x, r.center().y + dy))
    }

    // ---- input ----------------------------------------------------------------------------------------

    fn handle_keyboard(&mut self, ui: &Ui, width: f32, tokens: &Tokens) {
        let now = ui.input(|i| i.time);
        let events = ui.input(|i| i.events.clone());
        for event in events {
            match event {
                Event::Text(t) if self.preedit.is_none() => {
                    if !t.chars().all(char::is_control) {
                        self.editor.insert_text(&t, now);
                        self.after_edit();
                    }
                }
                Event::Copy => self.copy(ui),
                Event::Cut => {
                    self.copy(ui);
                    self.editor.delete_selection(now);
                    self.after_edit();
                }
                Event::Paste(s) => {
                    self.editor.insert_text(&s, now);
                    self.after_edit();
                }
                Event::Ime(ImeEvent::Preedit { text, .. }) => {
                    if text.is_empty() {
                        self.preedit = None;
                    } else {
                        if self.preedit.is_none() && !self.editor.selection().is_caret() {
                            self.editor.delete_selection(now);
                        }
                        self.preedit = Some(text);
                    }
                    self.scroll_to_caret = true;
                }
                Event::Ime(ImeEvent::Commit(t)) => {
                    self.preedit = None;
                    if !t.is_empty() && t != "\n" && t != "\r" {
                        self.editor.insert_text(&t, now);
                        self.after_edit();
                    }
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } if self.preedit.is_none() => {
                    // Vertical moves need the layout of the current text.
                    self.relayout(ui, width, tokens);
                    self.key(ui, key, modifiers, now);
                }
                _ => {}
            }
        }
    }

    fn after_edit(&mut self) {
        self.h_pos = None;
        self.scroll_to_caret = true;
    }

    fn copy(&self, ui: &Ui) {
        if !self.editor.selection().is_caret() {
            ui.ctx().copy_text(self.editor.selected_text());
        }
    }

    fn key(&mut self, ui: &Ui, key: Key, m: Modifiers, now: f64) {
        let ed = &mut self.editor;
        let word = m.ctrl || m.alt;
        let mut keep_h = false;
        let mut affinity = true;
        match key {
            Key::ArrowLeft => {
                ed.move_caret(if word { Motion::WordLeft } else { Motion::Left }, m.shift)
            }
            Key::ArrowRight => ed.move_caret(
                if word {
                    Motion::WordRight
                } else {
                    Motion::Right
                },
                m.shift,
            ),
            Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown => {
                let sel = self.editor.selection();
                let (head, h, next_row) = match key {
                    Key::ArrowUp => self.vertical(sel.head, false),
                    Key::ArrowDown => self.vertical(sel.head, true),
                    Key::PageUp => (self.page(sel.head, false), self.h_pos, true),
                    _ => (self.page(sel.head, true), self.h_pos, true),
                };
                affinity = next_row;
                let anchor = if m.shift { sel.anchor } else { head };
                self.editor.set_selection(Selection { anchor, head });
                self.h_pos = h;
                keep_h = true;
            }
            Key::Home | Key::End => {
                let sel = ed.selection();
                let head = if m.command {
                    ed.motion_target(
                        sel.head,
                        if key == Key::Home {
                            Motion::DocStart
                        } else {
                            Motion::DocEnd
                        },
                    )
                } else {
                    affinity = key != Key::End;
                    self.line_edge(sel.head, key == Key::End)
                };
                let anchor = if m.shift { sel.anchor } else { head };
                self.editor.set_selection(Selection { anchor, head });
            }
            Key::Backspace => ed.delete_backward(word, now),
            Key::Delete => ed.delete_forward(word, now),
            Key::Enter => ed.newline(now),
            Key::Escape => ed.set_selection(Selection::caret(ed.selection().head)),
            Key::A if m.command => ed.select_all(),
            Key::Z if m.command && m.shift => ed.redo(),
            Key::Z if m.command => ed.undo(),
            Key::Y if m.command => ed.redo(),
            Key::Num0 if m.command && m.alt => ed.set_kind(BlockKind::Paragraph, now),
            Key::Num1 if m.command && m.alt => ed.set_kind(BlockKind::Heading(1), now),
            Key::Num2 if m.command && m.alt => ed.set_kind(BlockKind::Heading(2), now),
            Key::Num3 if m.command && m.alt => ed.set_kind(BlockKind::Heading(3), now),
            _ => return,
        }
        if !keep_h {
            self.h_pos = None;
        }
        self.set_affinity(self.editor.selection().head, affinity);
        self.scroll_to_caret = true;
        ui.ctx().request_repaint();
    }

    fn handle_pointer(&mut self, ui: &Ui, response: &egui::Response, width: f32, tokens: &Tokens) {
        let (pressed, down, pos, time, mods) = ui.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.interact_pos(),
                i.time,
                i.modifiers,
            )
        });
        let Some(pos) = pos else { return };
        let origin = self.origin.to_vec2();
        let to_local = |p: Pos2| p - origin;

        if pressed && response.contains_pointer() {
            response.request_focus();
            if self.preedit.take().is_some() {
                ui.memory_mut(|m| m.interrupt_ime());
            }
            self.relayout(ui, width, tokens);
            let count = match self.last_press {
                Some((t, p, n))
                    if time - t < MULTI_CLICK_TIME && p.distance(pos) < MULTI_CLICK_DIST =>
                {
                    n % 3 + 1
                }
                _ => 1,
            };
            self.last_press = Some((time, pos, count));
            let (hit, next_row) = self.hit_affine(to_local(pos));
            self.set_affinity(hit, next_row);
            let sel = self.editor.selection();
            let (new, mode) = match count {
                2 => {
                    let t = self
                        .editor
                        .doc()
                        .get(hit.block)
                        .map_or("", |b| b.text.as_str());
                    let (a, b) = text::word_at(t, hit.offset);
                    let (s, e) = (Pos::new(hit.block, a), Pos::new(hit.block, b));
                    (
                        Selection { anchor: s, head: e },
                        DragMode::Word { start: s, end: e },
                    )
                }
                3 => {
                    let len = self.editor.doc().get(hit.block).map_or(0, |b| b.char_len());
                    let (s, e) = (Pos::new(hit.block, 0), Pos::new(hit.block, len));
                    (
                        Selection { anchor: s, head: e },
                        DragMode::Block { start: s, end: e },
                    )
                }
                _ if mods.shift => (
                    Selection {
                        anchor: sel.anchor,
                        head: hit,
                    },
                    DragMode::Char,
                ),
                _ => (Selection::caret(hit), DragMode::Char),
            };
            self.editor.set_selection(new);
            self.drag = Some(mode);
            self.h_pos = None;
        } else if down && let Some(mode) = self.drag {
            let (hit, next_row) = self.hit_affine(to_local(pos));
            self.set_affinity(hit, next_row);
            let doc = self.editor.doc();
            let sel = match mode {
                DragMode::Char => Selection {
                    anchor: self.editor.selection().anchor,
                    head: hit,
                },
                DragMode::Word { start, end } | DragMode::Block { start, end } => {
                    let forward = hit.cmp_in(&start, doc).is_some_and(|o| o.is_ge());
                    let t = doc.get(hit.block).map_or("", |b| b.text.as_str());
                    let (a, b) = match mode {
                        DragMode::Word { .. } => text::word_at(t, hit.offset),
                        _ => (0, text::char_len(t)),
                    };
                    if forward {
                        Selection {
                            anchor: start,
                            head: Pos::new(hit.block, b),
                        }
                    } else {
                        Selection {
                            anchor: end,
                            head: Pos::new(hit.block, a),
                        }
                    }
                }
            };
            if sel != self.editor.selection() {
                self.editor.set_selection(sel);
            }
            // Scroll while dragging above or below the visible area.
            let clip = ui.clip_rect();
            let dy = if pos.y < clip.top() {
                clip.top() - pos.y
            } else if pos.y > clip.bottom() {
                clip.bottom() - pos.y
            } else {
                0.0
            };
            if dy != 0.0 {
                ui.scroll_with_delta(vec2(0.0, dy * 0.3));
                ui.ctx().request_repaint();
            }
        } else if !down {
            self.drag = None;
        }
    }

    // ---- accessibility --------------------------------------------------------------------------------

    /// Exposes the visible blocks (and the blocks holding the selection's ends) to assistive technology:
    /// one node per block with its role, the text as rows of text runs, and the selection on the editor
    /// node. Does nothing when AccessKit is off.
    fn expose_accessibility(&self, ui: &mut Ui, id: egui::Id, viewport: Rect, tokens: &Tokens) {
        let ctx = ui.ctx().clone();
        if ctx.accesskit_node_builder(id, |_| ()).is_none() {
            return;
        }
        let doc = self.editor.doc();
        let blocks = self.layout.blocks();
        let sel = self.editor.selection();
        let top = viewport.top() - tokens.page_margin;
        let bottom = viewport.bottom() - tokens.page_margin;
        let first = blocks.partition_point(|b| b.top + b.height < top);
        let mut shown: Vec<usize> = (first..blocks.len())
            .take_while(|&i| blocks[i].top <= bottom)
            .collect();
        shown.extend(doc.index_of(sel.anchor.block));
        shown.extend(doc.index_of(sel.head.block));
        shown.sort_unstable();
        shown.dedup();

        let a11y = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(ui.max_rect())
                .accessibility_parent(id),
        );
        let origin = self.origin.to_vec2();
        for i in shown {
            let (Some(p), Some(block)) = (blocks.get(i), doc.blocks().get(i)) else {
                continue;
            };
            let at = pos2(p.x, p.top) + origin;
            let node = block_node_id(id, p.id);
            let r = a11y.interact(
                Rect::from_min_size(at, p.galley.size()),
                node,
                Sense::hover(),
            );
            let role = match block.kind {
                BlockKind::Paragraph => Role::Paragraph,
                BlockKind::Heading(_) => Role::Heading,
                BlockKind::ListItem { .. } => Role::ListItem,
                BlockKind::Quote => Role::Blockquote,
            };
            r.widget_info(|| WidgetInfo::new(role));
            ctx.accesskit_node_builder(node, |n| match block.kind {
                // AccessKit levels are zero-based.
                BlockKind::Heading(level) => n.set_level(usize::from(level.saturating_sub(1))),
                BlockKind::ListItem {
                    checked: Some(c), ..
                } => n.set_toggled(if c {
                    egui::accesskit::Toggled::True
                } else {
                    egui::accesskit::Toggled::False
                }),
                _ => {}
            });
            egui::text_selection::accesskit_text::update_accesskit_for_text_widget(
                &ctx,
                node,
                None,
                egui::emath::TSTransform::from_translation(at.to_vec2()),
                &p.galley,
            );
        }
        let anchor = self.text_position(id, sel.anchor);
        let focus = self.text_position(id, sel.head);
        if let (Some(anchor), Some(focus)) = (anchor, focus) {
            ctx.accesskit_node_builder(id, |n| {
                n.set_text_selection(egui::accesskit::TextSelection { anchor, focus });
            });
        }
    }

    /// A document position as an AccessKit text position: the text run node (row, and 255-char chunk of
    /// it, as egui splits long rows) and the char index in it.
    fn text_position(&self, editor: egui::Id, pos: Pos) -> Option<egui::accesskit::TextPosition> {
        const RUN: usize = 255; // egui's MAX_CHARS_PER_TEXT_RUN
        let (_, p) = self.placed(pos)?;
        let lc = p.galley.layout_from_cursor(self.cc(pos));
        let col = lc.column.0;
        let chunk = if col > 0 && col.is_multiple_of(RUN) {
            col / RUN - 1
        } else {
            col / RUN
        };
        Some(egui::accesskit::TextPosition {
            node: block_node_id(editor, p.id)
                .with(lc.row)
                .with(chunk)
                .accesskit_id(),
            character_index: col - chunk * RUN,
        })
    }

    // ---- painting -------------------------------------------------------------------------------------

    fn paint(&mut self, ui: &Ui, viewport: Rect, tokens: &Tokens) {
        let painter = ui.painter();
        painter.rect_filled(ui.clip_rect(), 0.0, tokens.page_bg);
        // Viewport is in content coordinates; the document starts `page_margin` below the content top.
        let top = viewport.top() - tokens.page_margin;
        let bottom = viewport.bottom() - tokens.page_margin;
        let blocks = self.layout.blocks();
        let first = blocks.partition_point(|b| b.top + b.height < top);
        let sel = self.editor.selection();
        let doc = self.editor.doc();
        let origin = self.origin.to_vec2();
        let mut painted = 0;
        for (i, b) in blocks.iter().enumerate().skip(first) {
            if b.top > bottom {
                break;
            }
            painted += 1;
            let at = pos2(b.x, b.top) + origin;
            if let Some((from, to, nl)) = sel.range_in_block(doc, i) {
                for r in selection_rects(&b.galley, from, to, nl, tokens.body_size * 0.35) {
                    painter.rect_filled(r.translate(at.to_vec2()), 0.0, tokens.selection);
                }
            }
            paint_marker(painter, b, at, tokens);
            painter.galley(at, Arc::clone(&b.galley), tokens.text);
        }
        self.stats.painted = painted;
    }
}

/// Selection rectangles for chars `from..to` of a galley, in galley coordinates. `newline` adds a sliver
/// after the last row to show that the block break is selected too.
fn selection_rects(
    galley: &Galley,
    from: usize,
    to: usize,
    newline: bool,
    nl_width: f32,
) -> Vec<Rect> {
    let mut out = Vec::new();
    let mut start = 0;
    let last = galley.rows.len().saturating_sub(1);
    for (ri, row) in galley.rows.iter().enumerate() {
        let len = row.char_count_excluding_newline().0;
        let end = start + len;
        let (a, b) = (from.max(start), to.min(end));
        let extra = if newline && ri == last { nl_width } else { 0.0 };
        if a < b || (a == b && extra > 0.0 && b == end) {
            let x0 = row.pos.x + row.x_offset(CharIndex(a - start));
            let x1 = row.pos.x + row.x_offset(CharIndex(b - start)) + extra;
            out.push(Rect::from_x_y_ranges(x0..=x1, row.min_y()..=row.max_y()));
        }
        start += row.char_count_including_newline().0;
    }
    out
}

fn paint_marker(painter: &egui::Painter, b: &Placed, at: Pos2, tokens: &Tokens) {
    let row_h = b
        .galley
        .rows
        .first()
        .map_or(tokens.body_size, |r| r.max_y() - r.min_y());
    let mid_y = at.y + row_h / 2.0;
    let x = at.x - b.indent;
    match &b.marker {
        Marker::None => {}
        Marker::Bullet => {
            painter.circle_filled(pos2(x + b.indent * 0.45, mid_y), 2.6, tokens.marker);
        }
        Marker::Number(n) => {
            painter.text(
                pos2(at.x - 6.0, mid_y),
                egui::Align2::RIGHT_CENTER,
                format!("{n}."),
                tokens.font(&BlockKind::Paragraph),
                tokens.marker,
            );
        }
        Marker::Check(checked) => {
            let side = tokens.body_size * 0.85;
            let r = Rect::from_center_size(pos2(x + b.indent * 0.42, mid_y), Vec2::splat(side));
            painter.rect_stroke(
                r,
                3.0,
                Stroke::new(1.4, tokens.marker),
                egui::StrokeKind::Inside,
            );
            if *checked {
                let pts = vec![
                    pos2(r.left() + side * 0.22, r.center().y),
                    pos2(r.left() + side * 0.42, r.bottom() - side * 0.25),
                    pos2(r.right() - side * 0.2, r.top() + side * 0.25),
                ];
                painter.add(egui::Shape::line(pts, Stroke::new(1.8, tokens.marker)));
            }
        }
        Marker::QuoteBar => {
            let r = Rect::from_x_y_ranges(x..=x + 3.0, at.y..=at.y + b.height);
            painter.rect_filled(r, 1.5, tokens.quote_bar);
        }
    }
}

/// The accessibility node id of a block inside the editor.
fn block_node_id(editor: egui::Id, block: feuillet_core::BlockId) -> egui::Id {
    editor.with(("block", block.0))
}
