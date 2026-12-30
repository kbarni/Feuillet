//! The block editor widget. Each block is laid out as its own galley; this widget owns the caret and the
//! selection for the whole document, so a selection can span blocks. Edits go through
//! [`feuillet_core::Editor`] commands only (CLAUDE.md, rule 12).

mod callout;
mod cell_image;
mod code;
mod complete;
mod find;
mod footnote;
mod formula;
mod handles;
pub mod highlight;
mod image;
mod layout;
mod links;
mod math;
mod parts;
mod picker;
mod pictures;
mod spelling;
mod svg;
mod table;
mod widgets;

use std::path::Path;
use std::sync::Arc;

use egui::text::{CCursor, CharIndex};
use egui::{
    Area, Event, EventFilter, Frame, ImeEvent, Key, Modifiers, Order, Pos2, Rect, RichText, Role,
    ScrollArea, Sense, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use feuillet_core::inline;
use feuillet_core::slash::{self, SlashEntry};
use feuillet_core::{BlockId, BlockKind, Editor, Mark, Motion, NewBlock, Pos, Selection, text};

use crate::assistant::{self, Assist};
use crate::commands::{self, Command, EguiCommand as _};
use crate::i18n::tr;
use crate::interop::{Attached, losses_text};
use crate::theme::Tokens;
pub use image::Desk;
use image::ImageState;
pub use layout::Count;
use layout::{Env, Folds, Layout, Marker, Placed};
use parts::Part;
use pictures::Pictures;
pub use widgets::new_callout;

pub use links::Request;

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

/// The open `/` menu: where the `/` was typed, and the highlighted entry.
#[derive(Clone, Copy, Debug)]
struct SlashMenu {
    at: Pos,
    selected: usize,
}

/// The open link popover: the URL being edited and the selection it applies to.
#[derive(Clone, Debug)]
struct LinkEdit {
    url: String,
    sel: Selection,
    /// Whether the text field has been given focus yet.
    focused: bool,
}

/// Counters for the status bar, to check that only visible blocks are painted.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub laid_out: usize,
    pub painted: usize,
}

/// Where a paste looks for HTML, besides the text egui hands over.
#[derive(Clone, Debug, Default)]
pub enum HtmlClipboard {
    /// Nowhere: pastes use the text (tests, unless they set HTML).
    #[default]
    None,
    /// The system clipboard (the app).
    System,
    /// This HTML (tests).
    Fixed(String),
}

impl HtmlClipboard {
    fn read(&self) -> Option<String> {
        match self {
            HtmlClipboard::None => None,
            HtmlClipboard::System => arboard::Clipboard::new().ok()?.get().html().ok(),
            HtmlClipboard::Fixed(html) => Some(html.clone()),
        }
    }
}

/// What stays in place on the screen when the zoom changes: the caret, at this height, or a block, from this
/// part of it on.
#[derive(Clone, Copy, Debug)]
enum Kept {
    Caret(f32),
    Block(BlockId, f32),
}

#[derive(Debug)]
pub struct EditorView {
    pub editor: Editor,
    /// Where pastes look for HTML.
    pub html_clipboard: HtmlClipboard,
    /// A message for the user (what a paste couldn't bring in), for the app to show.
    pub notice: Option<String>,
    layout: Layout,
    /// Screen position of the document's top-left corner in the last frame.
    origin: Pos2,
    /// Text being composed by the input method, shown at the caret but not yet in the document.
    preedit: Option<String>,
    /// Preferred x (document coordinates) for repeated up/down moves.
    h_pos: Option<f32>,
    scroll_to_caret: bool,
    /// Scroll so the caret's line is at the top (a jump from the outline), not just visible.
    scroll_to_top: bool,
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
    slash: Option<SlashMenu>,
    link: Option<LinkEdit>,
    /// The pass number of a `Ctrl+Shift+V`: the paste that follows inserts plain text.
    plain_paste: Option<u64>,
    /// The last text copied and the blocks it came from, to paste them back exactly.
    last_copy: Option<(String, Vec<NewBlock>)>,
    /// Give the editor focus back on the next frame (after a popover or menu closes).
    refocus: bool,
    /// The find bar, when open.
    find: Option<find::FindBar>,
    /// The block whose handle is being dragged, and the gap it would drop into, with the depth it gets.
    handle_drag: Option<(BlockId, Option<(usize, u8)>)>,
    /// The block menu: the block it acts on, where it opens, and the pass it opened in.
    block_menu: Option<(BlockId, Pos2, u64)>,
    /// Where the block handle was drawn last frame; presses there are the handle's, not the text's.
    handle_rect: Option<Rect>,
    folds: Folds,
    widgets: widgets::Widgets,
    /// Where pictures to insert come from.
    pub desk: Desk,
    pub(crate) pictures: Pictures,
    image: ImageState,
    table_ui: table::TableUi,
    /// The library, for links.
    links: links::Links,
    /// What the editor wants the app to do about a link.
    pub request: Option<Request>,
    /// The list that completes a link being typed.
    complete: Option<complete::Complete>,
    /// How far the page is scrolled, and where to scroll it next.
    scroll: f32,
    scroll_wanted: Option<f32>,
    /// The zoom of the last frame.
    zoom: f32,
    /// The formulas drawn, and what is open for the one being edited.
    formulas: math::Formulas,
    suggesting: Option<formula::Suggesting>,
    labelling: Option<formula::LabelEdit>,
    /// The inline formula whose preview was closed.
    preview_closed: Option<Pos>,
    pub(crate) spelling: spelling::Spelling,
    /// The writing assistant at work on this document: it stops when the document closes.
    pub(crate) assistant: Assist,
    /// The text had the keyboard focus in the last frame.
    pub(crate) focused: bool,
    /// The blocks that aren't being written are drawn in a quieter colour.
    pub(crate) focus_mode: bool,
    /// The caret's line stays in the middle of the page.
    pub(crate) typewriter: bool,
    pub stats: Stats,
    /// What was selected when it was last counted.
    selected: Option<((u64, Selection), Count)>,
}

impl feuillet_store::session::Page for EditorView {
    fn editor(&self) -> &Editor {
        &self.editor
    }

    /// Shows another version of the document (a reload, a version from the history) as one undo step.
    /// Menus and popovers that point into the old text close; folds stay.
    fn replace_document(&mut self, blocks: Vec<NewBlock>, front_matter: Option<String>, now: f64) {
        self.editor.replace_document(blocks, front_matter, now);
        // The link popover has the keyboard focus while it is open.
        self.refocus |=
            self.link.take().is_some() | self.labelling.take().is_some() | self.widgets.close();
        self.suggesting = None;
        self.preview_closed = None;
        self.formulas.forget_last();
        self.slash = None;
        self.complete = None;
        self.block_menu = None;
        self.handle_drag = None;
        self.drag = None;
        self.h_pos = None;
        self.end_of_row = None;
    }
}

impl EditorView {
    pub fn new(editor: Editor) -> Self {
        let editor_sel = editor.selection();
        Self {
            editor,
            html_clipboard: HtmlClipboard::None,
            notice: None,
            layout: Layout::default(),
            origin: Pos2::ZERO,
            preedit: None,
            h_pos: None,
            scroll_to_caret: false,
            scroll_to_top: false,
            drag: None,
            last_press: None,
            focus_requested: false,
            viewport_height: 600.0,
            end_of_row: None,
            activity: (editor_sel, 0, false),
            last_activity: 0.0,
            slash: None,
            link: None,
            plain_paste: None,
            last_copy: None,
            refocus: false,
            find: None,
            handle_drag: None,
            block_menu: None,
            handle_rect: None,
            folds: Folds::default(),
            widgets: widgets::Widgets::default(),
            desk: Desk::None,
            pictures: Pictures::default(),
            image: ImageState::default(),
            table_ui: table::TableUi::default(),
            links: links::Links::default(),
            request: None,
            complete: None,
            scroll: 0.0,
            scroll_wanted: None,
            zoom: 1.0,
            formulas: math::Formulas::default(),
            suggesting: None,
            labelling: None,
            preview_closed: None,
            spelling: spelling::Spelling::default(),
            assistant: Assist::default(),
            focused: false,
            focus_mode: false,
            typewriter: false,
            stats: Stats::default(),
            selected: None,
        }
    }

    pub fn show(&mut self, ui: &mut Ui, tokens: &Tokens) {
        let id = ui.make_persistent_id("feuillet-editor");
        let now = ui.input(|i| i.time);
        self.find_shortcuts(ui);
        if self.find.is_some() {
            self.find_bar(ui, now);
        }
        let kept = (self.zoom != tokens.zoom).then(|| self.place_to_keep(tokens));
        self.zoom = tokens.zoom;
        ScrollArea::vertical()
            .auto_shrink(false)
            .show_viewport(ui, |ui, viewport| {
                self.viewport_height = viewport.height();
                self.scroll = viewport.top();
                if let Some(y) = self.scroll_wanted.take() {
                    self.scroll_now(ui, viewport, y * tokens.zoom);
                }
                let full_w = ui.available_width();
                let width = (full_w - 2.0 * tokens.page_margin).clamp(120.0, tokens.page_width);
                let left = ((full_w - width) / 2.0).max(tokens.page_margin.min(full_w / 2.0));

                let page = viewport.translate(vec2(0.0, -tokens.page_margin));
                let in_view = self.sources_in_view(page);
                self.pictures
                    .update(ui.ctx(), self.editor.doc(), &in_view, now);
                self.relayout(ui, width, tokens);
                if let Some(y) = kept.flatten().and_then(|p| self.scroll_keeping(p, tokens)) {
                    self.scroll_now(ui, viewport, y);
                }
                // Room below the text, for its last line to get to the middle.
                let below = if self.typewriter { 0.5 } else { 0.4 };
                let total = vec2(
                    full_w,
                    self.layout.height() + tokens.page_margin + viewport.height() * below,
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

                if !self.focus_requested || std::mem::take(&mut self.refocus) {
                    if !response.has_focus() {
                        // The key that brought the focus here (Enter on a document in the sidebar, on a
                        // search result…) was for what had it before.
                        // An open popover still has to see its Escape.
                        let popover = self.link.is_some()
                            || self.labelling.is_some()
                            || self.table_ui.is_open()
                            || self.image.is_open()
                            || self.widgets.is_open()
                            || self.spelling.is_open();
                        if !popover {
                            ui.input_mut(|i| i.events.retain(|e| !is_activation(e)));
                        }
                    }
                    response.request_focus();
                    self.focus_requested = true;
                }
                self.focused = response.has_focus();
                if self.focused {
                    ui.memory_mut(|m| {
                        m.set_focus_lock_filter(
                            id,
                            EventFilter {
                                tab: true,
                                horizontal_arrows: true,
                                vertical_arrows: true,
                                // Escape closes menus and collapses the selection; it must not drop focus.
                                escape: true,
                            },
                        );
                    });
                    self.handle_keyboard(ui, width, tokens);
                }
                self.handle_drops(ui, width, tokens);
                self.handle_pointer(ui, &response, width, tokens);
                self.relayout(ui, width, tokens);

                self.spelling_click(ui, &response);
                self.update_spelling(
                    ui,
                    viewport.top() - tokens.page_margin,
                    viewport.bottom() - tokens.page_margin,
                );
                self.paint(ui, viewport, tokens);
                self.link_hover(ui, &response);
                // After the page's own response, so the handle gets the pointer over it.
                self.picture_widgets(ui, id, width, page, tokens);
                self.block_handles(ui, id, width, tokens);
                self.block_widgets(ui, id, tokens);
                self.table_buttons(ui, id, tokens);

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
                        let align = match (self.scroll_to_top, self.typewriter) {
                            (true, _) => Some(egui::Align::TOP),
                            (_, true) => Some(egui::Align::Center),
                            _ => None,
                        };
                        ui.scroll_to_rect(caret.expand2(vec2(0.0, 24.0)), align);
                    }
                }
                self.scroll_to_caret = false;
                self.scroll_to_top = false;
                self.expose_accessibility(ui, id, viewport, tokens);
                self.show_overlays(ui, id, response.has_focus(), tokens);
                self.block_menu(ui);
                self.spelling_menu(ui);
                self.image_popover(ui, id);
                self.table_menu(ui, tokens);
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

    /// Scrolls to `y`, without showing the frame being made.
    fn scroll_now(&mut self, ui: &Ui, viewport: Rect, y: f32) {
        let by = vec2(0.0, viewport.top() - y);
        ui.scroll_with_delta_animation(by, egui::style::ScrollAnimation::none());
        // The offset counts from the next pass: don't show this one.
        ui.ctx().request_discard("scrolling to a remembered place");
        self.scroll = y;
    }

    /// What stays where it is on the screen when the zoom changes: the caret if it is in view, or else the
    /// text at the top.
    fn place_to_keep(&self, tokens: &Tokens) -> Option<Kept> {
        if self.scroll_wanted.is_some() {
            return None;
        }
        let top = self.scroll - tokens.page_margin;
        let caret = self.caret_rect(self.editor.selection().head);
        if let Some(r) =
            caret.filter(|r| r.top() >= top && r.bottom() <= top + self.viewport_height)
        {
            return Some(Kept::Caret(r.center().y - self.scroll));
        }
        // At the very top, it stays there.
        let blocks = self.layout.blocks();
        let b = blocks
            .iter()
            .find(|b| !b.hidden && b.top + b.height > top)?;
        (top > 0.0).then(|| Kept::Block(b.id, (top - b.top) / b.height.max(1.0)))
    }

    /// Where to scroll to, now that the page is laid out in another size.
    fn scroll_keeping(&self, kept: Kept, tokens: &Tokens) -> Option<f32> {
        let y = match kept {
            Kept::Caret(on_screen) => {
                let r = self.caret_rect(self.editor.selection().head)?;
                r.center().y - on_screen
            }
            Kept::Block(id, part) => {
                let b = self.layout.blocks().iter().find(|b| b.id == id)?;
                b.top + part * b.height + tokens.page_margin
            }
        };
        Some(y.max(0.0))
    }

    fn relayout(&mut self, ui: &Ui, width: f32, tokens: &Tokens) {
        self.reveal_caret();
        self.formulas.poll(ui.ctx());
        let head = self.editor.selection().head;
        let env = Env {
            tokens,
            folds: &self.folds,
            pictures: &self.pictures,
            preedit: self.preedit.as_deref().map(|p| (head, p)),
            active: self.active_token(),
            links: &self.links,
            formulas: &self.formulas,
            quiet: self.formula_unfinished(),
        };
        self.stats.laid_out = self.layout.update(ui.ctx(), self.editor.doc(), width, &env);
    }

    /// The inline element the caret is on, by its start: it shows its source, to be edited.
    fn active_token(&self) -> Option<Pos> {
        let head = self.editor.selection().head;
        let b = self.editor.doc().get(head.block)?;
        if let BlockKind::Math { .. } = b.kind {
            return Some(Pos::new(b.id, 0));
        }
        inline::tokens(b)
            .iter()
            .find(|f| f.start <= head.offset && head.offset <= f.end)
            .map(|f| Pos::new(b.id, f.start))
    }

    /// Opens the folded callouts the caret is in: the caret is never hidden.
    fn reveal_caret(&mut self) {
        let doc = self.editor.doc();
        let mut at = doc.index_of(self.editor.selection().head.block);
        while let Some(i) = at.and_then(|i| doc.container_of(i)) {
            let b = &doc.blocks()[i];
            if self.folds.is_folded(b) {
                self.folds.set(b.id, false);
            }
            at = Some(i);
        }
    }

    /// Runs an editor command (from a shortcut, the toolbar or the palette). App commands
    /// ([`Command::is_app`]) do nothing here.
    pub fn run_command(&mut self, ctx: &egui::Context, cmd: Command, now: f64) {
        match cmd {
            Command::Link => self.open_link_editor(),
            Command::EquationLabel => self.open_label_editor(),
            Command::InsertCitation => self.insert_citation(now),
            Command::InsertImage => self.insert_image_dialog(now),
            Command::ImageProperties => self.open_image_properties(),
            Command::Table(_) | Command::TableMenu if !self.in_table() => self.not_in_table(),
            Command::Table(a) if let Some(why) = self.editor.table_refusal(a) => {
                self.notice = Some(why.to_owned());
            }
            Command::TableMenu => self.open_table_menu(ctx, table::Focus::Actions),
            Command::FollowLink => self.follow_link(ctx),
            Command::CopyBlockLink => self.copy_block_link(ctx, now),
            Command::PastePlain => {
                self.plain_paste = Some(ctx.cumulative_pass_nr());
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            }
            Command::Corrections | Command::NextMistake => self.ask_spelling(cmd),
            _ if cmd.is_assistant() => self.assistant.ask(cmd),
            _ if cmd.is_find() => self.run_find_command(cmd),
            _ if cmd.is_app() => return,
            _ if self.run_block_command(ctx, cmd, now) => {}
            _ => {
                cmd.run(&mut self.editor, now);
                self.after_edit();
            }
        }
        ctx.request_repaint();
    }

    /// Puts the caret at the start of a block, scrolls to it and gives the editor focus (the outline).
    pub fn go_to_block(&mut self, block: feuillet_core::BlockId) {
        if self.editor.doc().index_of(block).is_some() {
            self.editor
                .set_selection(Selection::caret(Pos::new(block, 0)));
            self.h_pos = None;
            self.end_of_row = None;
            self.scroll_to_caret = true;
            self.scroll_to_top = true;
            self.refocus = true;
        }
    }

    /// Scrolls to the caret on the next frame.
    pub(crate) fn show_caret(&mut self) {
        self.scroll_to_caret = true;
    }

    /// Gives the editor keyboard focus on the next frame.
    pub fn focus(&mut self) {
        self.refocus = true;
    }

    /// The numbers of the document's figures, tables, equations and footnotes.
    pub fn numbers(&self) -> &feuillet_core::numbering::Numbers {
        self.layout.numbers()
    }

    /// Words and characters in the document. Counted again only when it changes.
    pub fn count(&mut self) -> Count {
        self.layout.count(self.editor.doc())
    }

    /// Words and characters selected; `None` when nothing is. Counted again only when that changes.
    pub fn selected_count(&mut self) -> Option<Count> {
        let sel = self.editor.selection();
        if sel.is_caret() {
            return None;
        }
        let now = (self.editor.doc().revision(), sel);
        if self.selected.is_none_or(|(at, _)| at != now) {
            let mut n = Count::default();
            let doc = self.editor.doc();
            for (i, b) in doc.blocks().iter().enumerate() {
                if let Some((from, to, _)) = sel.range_in_block(doc, i) {
                    n = n + layout::count_in(b, from, to);
                }
            }
            self.selected = Some((now, n));
        }
        self.selected.map(|(_, n)| n)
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

    /// The part of its block that shows `pos`, and the block's place.
    fn part(&self, pos: Pos) -> Option<(usize, &Placed, &Part)> {
        let (i, b) = self.placed(pos)?;
        let p = b.parts.get(parts::part_of(&b.parts, pos.offset))?;
        Some((i, b, p))
    }

    /// The caret rectangle for `pos`, in document coordinates.
    fn caret_rect(&self, pos: Pos) -> Option<Rect> {
        let (_, b, p) = self.part(pos)?;
        let mut cc = self.cc(p, pos);
        if b.has_preedit
            && pos == self.editor.selection().head
            && let Some(pre) = &self.preedit
        {
            cc.index = CharIndex(cc.index.0 + text::char_len(pre));
        }
        let r = p.galley.pos_from_cursor(cc);
        Some(r.translate(vec2(b.x, b.top) + p.at))
    }

    /// The galley cursor for a position in part `p`, with its row affinity (see
    /// [`EditorView::end_of_row`]).
    fn cc(&self, p: &Part, pos: Pos) -> CCursor {
        CCursor {
            index: CharIndex(p.map.shown(pos.offset)),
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
        let i = blocks.partition_point(|b| b.top + b.height < local.y);
        let shown = (i..blocks.len())
            .chain((0..i.min(blocks.len())).rev())
            .find(|&i| !blocks[i].hidden);
        let Some(b) = shown.map(|i| &blocks[i]) else {
            return (self.editor.selection().head, true);
        };
        let at = local - pos2(b.x, b.top);
        let p = &b.parts[parts::nearest(&b.parts, at)];
        self.cursor_in(b, p, at - p.at)
    }

    /// The document position (and row affinity) nearest to a point of a part's galley.
    fn cursor_in(&self, b: &Placed, p: &Part, at: Vec2) -> (Pos, bool) {
        let c = p.galley.cursor_from_pos(at);
        let offset = p.map.offset(c.index.0).clamp(p.start, p.end);
        (Pos::new(b.id, offset), c.prefer_next_row)
    }

    /// Up or down one visual line, crossing into the next cell row or block at the same x.
    fn vertical(&self, pos: Pos, down: bool) -> (Pos, Option<f32>, bool) {
        let Some((i, b, p)) = self.part(pos) else {
            return (pos, None, true);
        };
        let cc = self.cc(p, pos);
        let row = p.galley.layout_from_cursor(cc).row;
        let x = self
            .h_pos
            .unwrap_or_else(|| b.x + p.at.x + p.galley.pos_from_cursor(cc).center().x);
        let inside = if down {
            row + 1 < p.galley.rows.len()
        } else {
            row > 0
        };
        let row_y = |p: &Part, row: usize| {
            let r = p.galley.rows.get(row);
            r.map_or(0.0, |r| (r.min_y() + r.max_y()) / 2.0)
        };
        if inside {
            let next = if down { row + 1 } else { row - 1 };
            let at = vec2(x - b.x - p.at.x, row_y(p, next));
            let (pos, next_row) = self.cursor_in(b, p, at);
            return (pos, Some(x), next_row);
        }
        // The next row of cells in this block, or the first or last one of the next block shown.
        let here = parts::part_of(&b.parts, pos.offset);
        let blocks = self.layout.blocks();
        let next = parts::vertical(&b.parts, Some(here), down, x - b.x)
            .map(|k| (b, k))
            .or_else(|| {
                let n = if down {
                    blocks[i + 1..].iter().find(|n| !n.hidden)
                } else {
                    blocks[..i].iter().rev().find(|n| !n.hidden)
                }?;
                Some((n, parts::vertical(&n.parts, None, down, x - n.x)?))
            });
        match next {
            Some((n, k)) => {
                let p = &n.parts[k];
                let row = if down {
                    0
                } else {
                    p.galley.rows.len().saturating_sub(1)
                };
                let at = vec2(x - n.x - p.at.x, row_y(p, row));
                let (pos, next_row) = self.cursor_in(n, p, at);
                (pos, Some(x), next_row)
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
        let Some((_, b, p)) = self.part(pos) else {
            return pos;
        };
        let row = p.galley.layout_from_cursor(self.cc(p, pos)).row;
        let start: usize = p.galley.rows[..row]
            .iter()
            .map(|r| r.char_count_including_newline().0)
            .sum();
        let shown = if end {
            start + p.galley.rows[row].char_count_excluding_newline().0
        } else {
            start
        };
        let mut offset = p.map.offset(shown).clamp(p.start, p.end);
        // Past an element drawn as nothing at the end of the text.
        if end && row + 1 == p.galley.rows.len() {
            offset = p.end;
        }
        Pos::new(b.id, offset)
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
                        self.type_text(&t, now);
                    }
                }
                Event::Copy => self.copy(ui),
                Event::Cut => {
                    self.copy(ui);
                    self.editor.delete_selection(now);
                    self.after_edit();
                }
                Event::Paste(s) => {
                    let pass = ui.ctx().cumulative_pass_nr();
                    let plain = self.plain_paste.take().is_some_and(|p| pass <= p + 3);
                    self.paste(&s, plain, now);
                    self.after_edit();
                }
                Event::PasteImage(image) => {
                    self.paste_bitmap(&image, now);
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
                        self.type_text(&t, now);
                    }
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } if self.preedit.is_none() => {
                    if self.slash_key(key, modifiers, now)
                        || self.completion_key(key, modifiers, now)
                        || self.image_key(key, modifiers, now)
                    {
                        continue;
                    }
                    // Vertical moves need the layout of the current text.
                    self.relayout(ui, width, tokens);
                    if self.formula_key(key, modifiers, now) {
                        continue;
                    }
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

    /// Typed text: goes through the Markdown shortcuts, and a `/` at the start of a word opens the menu.
    fn type_text(&mut self, t: &str, now: f64) {
        self.unselect_image();
        if t == "#" {
            self.complete_before_hash(now);
        }
        self.editor.type_text(t, now);
        self.after_edit();
        self.update_completion();
        self.suggest_commands(t);
        if t != "/" {
            return;
        }
        let head = self.editor.selection().head;
        let Some(b) = self.editor.doc().get(head.block) else {
            return;
        };
        let before: Vec<char> = b.text.chars().take(head.offset).collect();
        // A block of another kind can't go in a cell.
        let opens = b.kind.is_text()
            && !matches!(b.kind, BlockKind::Table(_))
            && before.last() == Some(&'/')
            && before
                .len()
                .checked_sub(2)
                .is_none_or(|i| before[i].is_whitespace());
        if opens {
            self.slash = Some(SlashMenu {
                at: Pos::new(head.block, head.offset - 1),
                selected: 0,
            });
        }
    }

    /// The text typed after the `/` while the menu is open, or `None` when the caret has left it.
    fn slash_query(&self) -> Option<String> {
        let menu = self.slash?;
        let sel = self.editor.selection();
        if !sel.is_caret() || sel.head.block != menu.at.block || sel.head.offset <= menu.at.offset {
            return None;
        }
        let b = self.editor.doc().get(menu.at.block)?;
        let mut chars = b.text.chars().skip(menu.at.offset);
        if chars.next() != Some('/') {
            return None;
        }
        let query: String = chars.take(sel.head.offset - menu.at.offset - 1).collect();
        (query.chars().count() <= 24 && !query.contains('\n')).then_some(query)
    }

    /// The menu entries for the current query; empty when the menu is closed.
    fn slash_matches(&self) -> Vec<SlashEntry> {
        let Some(query) = self.slash_query() else {
            return Vec::new();
        };
        let all = slash::entries();
        slash::filter(&all, &query, |n| tr(n).to_owned())
            .into_iter()
            .cloned()
            .collect()
    }

    /// Keys for the open `/` menu. Returns true when the key was used.
    fn slash_key(&mut self, key: Key, m: Modifiers, now: f64) -> bool {
        let Some(menu) = self.slash else {
            return false;
        };
        let matches = self.slash_matches();
        if matches.is_empty() {
            self.slash = None;
            return false;
        }
        let n = matches.len();
        match key {
            Key::ArrowDown if m.is_none() => self.set_slash_selected((menu.selected + 1) % n),
            Key::ArrowUp if m.is_none() => self.set_slash_selected((menu.selected + n - 1) % n),
            Key::Enter | Key::Tab if m.is_none() => {
                let entry = &matches[menu.selected.min(n - 1)];
                self.apply_slash(entry, now);
            }
            Key::Escape => self.slash = None,
            _ => return false,
        }
        true
    }

    fn set_slash_selected(&mut self, i: usize) {
        if let Some(menu) = &mut self.slash {
            menu.selected = i;
        }
    }

    fn apply_slash(&mut self, entry: &SlashEntry, now: f64) {
        if let Some(menu) = self.slash.take() {
            let head = self.editor.selection().head;
            if self.slash_image(menu.at, head, &entry.action, now) {
                return;
            }
            self.editor
                .convert_typed(menu.at, head, entry.action.clone(), now);
            self.after_edit();
            self.refocus = true;
            if entry.action == feuillet_core::BlockAction::Footnote {
                self.open_note(self.editor.selection().head);
            }
        }
    }

    fn copy(&mut self, ui: &Ui) {
        if self.editor.selection().is_caret() {
            return;
        }
        let blocks = self.editor.selected_fragment();
        let text = feuillet_md::clipboard_text(&blocks);
        ui.ctx().copy_text(text.clone());
        self.last_copy = Some((text, blocks));
    }

    /// Pastes: what was copied here comes back exactly; HTML on the clipboard (from a browser or a word
    /// processor) becomes blocks; other text is read as Markdown. Plain paragraphs (or a paste with
    /// `plain` set) are inserted as typed.
    fn paste(&mut self, s: &str, plain: bool, now: f64) {
        if !plain
            && let Some((text, blocks)) = &self.last_copy
            && text == s
        {
            let blocks = blocks.clone();
            self.editor.insert_fragment(&blocks, now);
            return;
        }
        if self.paste_tabs(s, plain, now) {
            return;
        }
        if !plain && self.paste_files(now) {
            return;
        }
        if !plain
            && let Some(html) = self.html_clipboard.read()
            && self.paste_html(&html, now)
        {
            return;
        }
        if !plain {
            let doc = feuillet_md::read(s);
            let simple = doc
                .blocks()
                .iter()
                .all(|b| b.kind == BlockKind::Paragraph && b.spans.is_empty());
            if doc.front_matter.is_none() && !doc.is_empty() && !simple {
                let blocks: Vec<NewBlock> = doc.blocks().iter().map(NewBlock::from).collect();
                self.editor.insert_fragment(&blocks, now);
                return;
            }
        }
        self.editor.insert_text(s, now);
    }

    /// Inserts HTML as blocks, its pictures copied to the attachments, and says what it couldn't bring in. `false` (nothing inserted) when it
    /// holds only plain paragraphs: the text is pasted instead, as typed.
    fn paste_html(&mut self, html: &str, now: f64) -> bool {
        let dir = self.pictures.dir().map(Path::to_path_buf);
        let imported = match &dir {
            // The files a copied page names on this computer are not read.
            Some(dir) => feuillet_interop::import_html(
                html,
                &mut Attached {
                    dir,
                    name: "image",
                    from: None,
                },
            ),
            None => feuillet_interop::import_html(html, &mut feuillet_interop::NoPictures),
        };
        // Tables and code come as Markdown source: read them into blocks.
        let doc = &feuillet_md::read(&feuillet_md::write(&imported.doc));
        let simple = doc
            .blocks()
            .iter()
            .all(|b| b.kind == BlockKind::Paragraph && b.spans.is_empty());
        if doc.is_empty() || (simple && imported.losses.is_empty()) {
            return false;
        }
        let blocks: Vec<NewBlock> = doc
            .blocks()
            .iter()
            .filter(|b| !(b.kind == BlockKind::Paragraph && b.text.is_empty()))
            .map(NewBlock::from)
            .collect();
        if !blocks.is_empty() {
            self.editor.insert_fragment(&blocks, now);
        }
        if let Some(lost) = losses_text(tr("Not pasted:"), &imported.losses) {
            self.notice = Some(lost);
        }
        true
    }

    fn open_link_editor(&mut self) {
        let sel = self.editor.selection();
        let url = self
            .editor
            .link_at(sel.head)
            .map(|(_, _, url)| url)
            .unwrap_or_default();
        self.link = Some(LinkEdit {
            url,
            sel,
            focused: false,
        });
        self.slash = None;
    }

    /// Applies the link popover's URL: an empty URL removes the link. At a caret outside any link, the URL
    /// is inserted as linked text.
    fn apply_link(&mut self, edit: LinkEdit, now: f64) {
        let url = edit.url.trim().to_owned();
        self.editor.set_selection(edit.sel);
        if url.is_empty() {
            self.editor.set_link(None, now);
        } else if edit.sel.is_caret() && self.editor.link_at(edit.sel.head).is_none() {
            let start = edit.sel.head;
            self.editor.insert_text(&url, now);
            let end = self.editor.selection().head;
            self.editor.set_selection(Selection {
                anchor: start,
                head: end,
            });
            self.editor.set_link(Some(url), now);
            self.editor.set_selection(Selection::caret(end));
        } else {
            self.editor.set_link(Some(url), now);
        }
        self.after_edit();
    }

    fn key(&mut self, ui: &Ui, key: Key, m: Modifiers, now: f64) {
        // A table's shortcuts keep their usual meaning elsewhere.
        let applies = |c: &Command| !matches!(c, Command::Table(_)) || self.in_table();
        if let Some(cmd) = commands::for_key(key, m).filter(applies) {
            self.run_command(ui.ctx(), cmd, now);
            return;
        }
        if self.block_key(key, m, now) {
            ui.ctx().request_repaint();
            return;
        }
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
            Key::Escape if self.find.is_some() => self.close_find(),
            Key::Escape => ed.set_selection(Selection::caret(ed.selection().head)),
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

        // A press on a menu, toolbar or popover above the page belongs to it.
        let on_page = ui.ctx().layer_id_at(pos) == Some(ui.layer_id());
        let on_handle = self.handle_rect.is_some_and(|r| r.contains(pos))
            || self.table_ui.contains(pos)
            || self.widgets.at(pos);
        if pressed && on_page && !on_handle && response.contains_pointer() {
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
            if !mods.shift && self.press_on_picture(ui, pos) {
                return;
            }
            if count == 1 && !mods.shift && self.click_extras(ui, pos, mods, time) {
                return;
            }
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
                    let (first, last) = self.editor.cell_bounds(hit);
                    let (a, b) = (a.max(first), b.min(last));
                    let (s, e) = (Pos::new(hit.block, a), Pos::new(hit.block, b));
                    (
                        Selection { anchor: s, head: e },
                        DragMode::Word { start: s, end: e },
                    )
                }
                3 => {
                    // The whole block, or the cell in a table.
                    let (a, b) = self.editor.cell_bounds(hit);
                    let (s, e) = (Pos::new(hit.block, a), Pos::new(hit.block, b));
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
                        _ => self.editor.cell_bounds(hit),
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

    /// A click on a checklist box toggles it; `Ctrl`+click on a link opens it in the browser. Returns
    /// true when the click was used.
    fn click_extras(&mut self, ui: &Ui, pos: Pos2, mods: Modifiers, now: f64) -> bool {
        let origin = self.origin.to_vec2();
        let tokens_size = self.layout.check_side();
        for b in self.layout.blocks() {
            let at = pos2(b.x, b.top) + origin;
            if !b.hidden
                && matches!(b.marker, Marker::Check(_))
                && check_rect(b, at, tokens_size).expand(3.0).contains(pos)
            {
                let id = b.id;
                self.editor.toggle_checked_block(id, now);
                self.drag = None;
                return true;
            }
        }
        if mods.command {
            if self.follow_under(ui, pos) {
                return true;
            }
            let hit = self.hit(pos - origin);
            if let Some((_, _, url)) = self.editor.link_at(hit)
                && !url.is_empty()
            {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                return true;
            }
        }
        false
    }

    // ---- overlays: `/` menu, selection toolbar, link popover ------------------------------------------

    fn show_overlays(&mut self, ui: &Ui, id: egui::Id, focused: bool, tokens: &Tokens) {
        let ctx = ui.ctx().clone();
        let now = ui.input(|i| i.time);
        let sel = self.editor.selection();
        let origin = self.origin.to_vec2();
        let rect_of = |view: &Self, p: Pos| view.caret_rect(p).map(|r| r.translate(origin));

        // The `/` menu, under the caret.
        let matches = self.slash_matches();
        if matches.is_empty() {
            self.slash = None;
        }
        if let (Some(menu), Some(r)) = (self.slash, rect_of(self, sel.head)) {
            let mut chosen = None;
            Area::new(id.with("slash"))
                .order(Order::Foreground)
                .fixed_pos(r.left_bottom() + vec2(0.0, 4.0))
                .constrain(true)
                .show(&ctx, |ui| {
                    Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_min_width(200.0);
                        for (i, e) in matches.iter().enumerate() {
                            let r = ui.selectable_label(
                                i == menu.selected.min(matches.len() - 1),
                                tr(e.name),
                            );
                            if r.clicked() {
                                chosen = Some(e.clone());
                            }
                        }
                    });
                });
            if let Some(e) = chosen {
                self.apply_slash(&e, now);
            }
        }

        // Not while the search box or another panel has the keyboard.
        if focused || ctx.memory(|m| m.focused().is_none()) {
            self.completion_popup(ui, id, tokens, now);
        }

        if self.formula_overlays(ui, id, tokens) {
            return;
        }

        // The link popover, under the selection.
        if let Some(mut edit) = self.link.take() {
            let anchor = rect_of(self, edit.sel.head)
                .unwrap_or(Rect::from_min_size(self.origin, Vec2::ZERO));
            let mut done: Option<bool> = None; // Some(apply?)
            Area::new(id.with("link"))
                .order(Order::Foreground)
                .fixed_pos(anchor.left_bottom() + vec2(0.0, 6.0))
                .constrain(true)
                .show(&ctx, |ui| {
                    Frame::popup(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let label = ui.label(tr("Link address"));
                            let field = ui
                                .add(
                                    egui::TextEdit::singleline(&mut edit.url)
                                        .hint_text(tr("Paste or type a link"))
                                        .desired_width(260.0),
                                )
                                .labelled_by(label.id);
                            if !edit.focused {
                                field.request_focus();
                                edit.focused = true;
                            }
                            let enter = ui.input(|i| i.key_pressed(Key::Enter));
                            let escape = ui.input(|i| i.key_pressed(Key::Escape));
                            if ui.button(tr("Apply")).clicked() || (field.lost_focus() && enter) {
                                done = Some(true);
                            } else if ui.button(tr("Remove link")).clicked() {
                                edit.url.clear();
                                done = Some(true);
                            } else if escape
                                || (field.lost_focus()
                                    && !ui.ctx().memory(|m| m.focused().is_some()))
                            {
                                done = Some(false);
                            }
                        });
                    });
                });
            match done {
                Some(true) => {
                    self.apply_link(edit, now);
                    self.refocus = true;
                }
                Some(false) => self.refocus = true,
                None => self.link = Some(edit),
            }
            return;
        }

        // The toolbar, above the selection.
        // A click on the toolbar takes focus from the editor without giving it to anything: the toolbar
        // stays until something else is focused.
        let unfocused = ctx.memory(|m| m.focused().is_none());
        if sel.is_caret() || self.drag.is_some() || !(focused || unfocused) {
            return;
        }
        let (start, _) = sel.ordered(self.editor.doc());
        let Some(r) = rect_of(self, start) else {
            return;
        };
        let active = self.editor.active_marks();
        let mut run = None;
        Area::new(id.with("toolbar"))
            .order(Order::Foreground)
            .pivot(egui::Align2::LEFT_BOTTOM)
            .fixed_pos(r.left_top() - vec2(0.0, 6.0))
            .constrain(true)
            .show(&ctx, |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let toolbar =
                            ui.interact(ui.max_rect(), id.with("toolbar-node"), Sense::hover());
                        toolbar.widget_info(|| {
                            WidgetInfo::labeled(Role::Toolbar, true, tr("Formatting"))
                        });
                        let buttons = [
                            (Command::Bold, RichText::new("B").strong()),
                            (Command::Italic, RichText::new("I").italics()),
                            (Command::Underline, RichText::new("U").underline()),
                            (Command::Strike, RichText::new("S").strikethrough()),
                            (Command::Code, RichText::new("</>").monospace()),
                            (
                                Command::Highlight,
                                RichText::new(" H ")
                                    .background_color(tokens.highlight_bg)
                                    .color(tokens.text),
                            ),
                        ];
                        for (cmd, label) in buttons {
                            let on = cmd.mark().is_some_and(|m| active.contains(&m));
                            if tool_button(ui, cmd, label, on).clicked() {
                                run = Some(cmd);
                            }
                        }
                        let linked = active.iter().any(|m| matches!(m, Mark::Link(_)));
                        if tool_button(
                            ui,
                            Command::Link,
                            RichText::new(tr("Link")).underline(),
                            linked,
                        )
                        .clicked()
                        {
                            run = Some(Command::Link);
                        }
                        if self.assistant.available {
                            ui.separator();
                            ui.menu_button(tr("Assistant"), |ui| {
                                for (cmd, name) in assistant::ON_SELECTION {
                                    let label = match cmd.shortcut_text(ui.ctx()) {
                                        Some(s) => format!("{}\t{s}", tr(name)),
                                        None => tr(name).to_owned(),
                                    };
                                    if ui.button(label).clicked() {
                                        run = Some(cmd);
                                        ui.close();
                                    }
                                }
                            });
                        }
                        ui.separator();
                        ui.menu_button(tr("Turn into"), |ui| {
                            for cmd in [
                                Command::Paragraph,
                                Command::Heading(1),
                                Command::Heading(2),
                                Command::Heading(3),
                                Command::BulletList,
                                Command::NumberedList,
                                Command::Checklist,
                                Command::Quote,
                                Command::Callout,
                                Command::Toggle,
                                Command::CodeBlock,
                            ] {
                                let label = match cmd.shortcut_text(ui.ctx()) {
                                    Some(s) => format!("{}\t{s}", cmd.name()),
                                    None => cmd.name().to_owned(),
                                };
                                if ui.button(label).clicked() {
                                    run = Some(cmd);
                                    ui.close();
                                }
                            }
                        });
                    });
                });
            });
        if let Some(cmd) = run {
            if cmd == Command::Link {
                self.open_link_editor();
            } else if cmd.is_assistant() {
                self.assistant.ask(cmd);
                ctx.request_repaint();
            } else {
                cmd.run(&mut self.editor, now);
                self.after_edit();
                self.refocus = true;
            }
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

        let mut a11y = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(ui.max_rect())
                .accessibility_parent(id),
        );
        let origin = self.origin.to_vec2();
        for i in shown {
            let (Some(p), Some(block)) = (blocks.get(i), doc.blocks().get(i)) else {
                continue;
            };
            if p.hidden {
                continue;
            }
            let at = pos2(p.x, p.top) + origin;
            let node = block_node_id(id, p.id);
            let size = p
                .parts
                .iter()
                .fold(Rect::NOTHING, |r, part| r.union(part.area))
                .size();
            let r = a11y.interact(Rect::from_min_size(at, size), node, Sense::hover());
            let role = match block.kind {
                BlockKind::Paragraph => Role::Paragraph,
                BlockKind::Heading(_) => Role::Heading,
                BlockKind::ListItem { .. } => Role::ListItem,
                BlockKind::Quote => Role::Blockquote,
                BlockKind::Divider => Role::Splitter,
                BlockKind::Code { .. } | BlockKind::Raw => Role::Code,
                BlockKind::Math { .. } => Role::Math,
                BlockKind::Table(_) => Role::Table,
                BlockKind::Image { .. } => Role::Figure,
                BlockKind::Callout { .. } => Role::Note,
                BlockKind::FootnoteDef { .. } => Role::DocEndnote,
            };
            r.widget_info(|| match &block.kind {
                BlockKind::Divider => WidgetInfo::labeled(role, true, tr("Divider")),
                BlockKind::Raw => WidgetInfo::labeled(role, true, tr("Markdown source")),
                BlockKind::Code { info } => WidgetInfo::labeled(role, true, code::label(info)),
                BlockKind::Callout { .. } => WidgetInfo::labeled(role, true, callout::label(block)),
                BlockKind::FootnoteDef { label } => {
                    let number = self.layout.numbers().footnote(label);
                    WidgetInfo::labeled(role, true, footnote::label(number, label))
                }
                BlockKind::Math { .. } => WidgetInfo::labeled(role, true, tr("Formula")),
                BlockKind::Image { .. } => WidgetInfo::labeled(role, true, self.image_name(block)),
                _ => WidgetInfo::new(role),
            });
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
                ref k if widgets::is_toggle(k) => n.set_expanded(!self.folds.is_folded(block)),
                BlockKind::Math { .. } => n.set_value(block.text.clone()),
                _ => {}
            });
            self.expose_formulas(&mut a11y, node, p, at);
            self.expose_cell_pictures(&mut a11y, node, p, at);
            if let Some(t) = &p.table {
                self.expose_table(&mut a11y, id, p, t, (top, bottom));
                continue;
            }
            for (k, part) in p.parts.iter().enumerate() {
                let node = part_node_id(node, p, k);
                egui::text_selection::accesskit_text::update_accesskit_for_text_widget(
                    &ctx,
                    node,
                    None,
                    egui::emath::TSTransform::from_translation(at.to_vec2() + part.at),
                    &part.galley,
                );
            }
        }
        for (i, b) in blocks.iter().enumerate().skip(first) {
            if b.top > bottom {
                break;
            }
            if !b.hidden {
                self.expose_links(&a11y, id, i);
            }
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
        let (_, b, p) = self.part(pos)?;
        let lc = p.galley.layout_from_cursor(self.cc(p, pos));
        let col = lc.column.0;
        let chunk = if col > 0 && col.is_multiple_of(RUN) {
            col / RUN - 1
        } else {
            col / RUN
        };
        Some(egui::accesskit::TextPosition {
            node: part_node_id(
                block_node_id(editor, b.id),
                b,
                parts::part_of(&b.parts, pos.offset),
            )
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
        let dim = |b: &feuillet_core::Block, i: usize| {
            let written = b.id == sel.head.block || sel.range_in_block(doc, i).is_some();
            let highlighted = b.spans.iter().any(|s| s.mark == Mark::Highlight);
            (!written).then(|| tokens.aside(highlighted))
        };
        self.paint_callouts(painter, tokens);
        for (i, b) in blocks.iter().enumerate().skip(first) {
            if b.top > bottom {
                break;
            }
            if b.hidden {
                continue;
            }
            painted += 1;
            let aside = doc.blocks().get(i).filter(|_| self.focus_mode);
            let aside = aside.and_then(|b| dim(b, i));
            let at = pos2(b.x, b.top) + origin;
            if b.marker == Marker::Raw {
                let w = b.width();
                let r = Rect::from_min_size(at, vec2(w, b.height)).expand2(vec2(8.0, 4.0));
                painter.rect_filled(r, 4.0, tokens.raw_bg);
            }
            if let Some(t) = &b.table {
                table::paint_back(painter, t, at, tokens);
            }
            if let Some(bar) = &self.find {
                for (from, to, current) in bar.in_block(b.id) {
                    let color = if current {
                        tokens.find_current
                    } else {
                        tokens.find_match
                    };
                    for p in b.parts.iter().filter(|p| p.start <= from && to <= p.end) {
                        for r in parts::selection_rects(p, from, to, None) {
                            painter.rect_filled(r.translate(at.to_vec2()), 2.0, color);
                        }
                    }
                }
            }
            if let Some((from, to, nl)) = sel.range_in_block(doc, i) {
                let in_table = b.table.is_some();
                let more = nl || i > 0 && sel.range_in_block(doc, i - 1).is_some();
                let nl = (nl && !in_table).then_some(tokens.body_size * 0.35);
                for p in &b.parts {
                    let rects = if in_table {
                        table::cell_selection(p, from, to, more)
                    } else {
                        parts::selection_rects(p, from, to, nl)
                    };
                    for r in rects {
                        painter.rect_filled(r.translate(at.to_vec2()), 0.0, tokens.selection);
                    }
                }
            }
            // Whole in a selection that goes on past it.
            let tinted = sel.range_in_block(doc, i).is_some_and(|(_, _, nl)| nl);
            let mut faded = painter.clone();
            if aside.is_some() {
                faded.multiply_opacity(0.45);
            }
            self.paint_picture(&faded, b, at, tinted, tokens);
            paint_marker(painter, b, at, tokens);
            if let Some(t) = &b.table {
                table::paint_front(painter, t, at, tokens);
            }
            for p in &b.parts {
                // Most cells of a long table are out of view.
                if b.table.is_some() && !ui.clip_rect().intersects(p.area.translate(at.to_vec2())) {
                    continue;
                }
                let galley = Arc::clone(&p.galley);
                match aside {
                    Some(c) => painter.galley_with_override_text_color(at + p.at, galley, c),
                    None => painter.galley(at + p.at, galley, tokens.text),
                }
                math::paint(painter, at + p.at, p, aside, tokens);
                let range = sel.range_in_block(doc, i).map(|(a, z, _)| (a, z));
                self.paint_cell_pictures(&faded, p, at, range, tokens);
            }
            self.paint_misspelled(painter, b, at, tokens);
        }
        self.stats.painted = painted;
    }
}

/// Whether an event is a key that presses the focused button, or closes a panel.
fn is_activation(e: &Event) -> bool {
    match e {
        Event::Key {
            key, pressed: true, ..
        } => matches!(key, Key::Enter | Key::Space | Key::Escape),
        Event::Text(t) => t == " ",
        _ => false,
    }
}

/// Where a checklist box is drawn, for painting and clicks.
fn check_rect(b: &Placed, at: Pos2, side: f32) -> Rect {
    let mid_y = at.y + b.first_row_height(side) / 2.0;
    Rect::from_center_size(pos2(at.x - b.indent * 0.58, mid_y), Vec2::splat(side))
}

fn paint_marker(painter: &egui::Painter, b: &Placed, at: Pos2, tokens: &Tokens) {
    let mid_y = at.y + b.first_row_height(tokens.body_size) / 2.0;
    let x = at.x - b.indent;
    match &b.marker {
        Marker::None | Marker::Raw => {}
        Marker::Bullet(level) => {
            let c = pos2(x + b.indent * 0.45, mid_y);
            match level % 3 {
                0 => painter.circle_filled(c, 2.6, tokens.marker),
                1 => painter.circle_stroke(c, 2.4, Stroke::new(1.2, tokens.marker)),
                _ => painter.rect_filled(
                    Rect::from_center_size(c, Vec2::splat(4.4)),
                    0.0,
                    tokens.marker,
                ),
            };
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
            let r = check_rect(b, at, side);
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
        Marker::Divider => {
            let w = b.width();
            let y = at.y + b.height / 2.0;
            painter.hline(at.x..=at.x + w, y, Stroke::new(1.0, tokens.divider));
        }
    }
}

/// A toolbar button for a command: its label, pressed state, and the name with its shortcut as tooltip
/// and accessible name.
fn tool_button(ui: &mut Ui, cmd: Command, label: RichText, on: bool) -> egui::Response {
    let tip = match cmd.shortcut_text(ui.ctx()) {
        Some(s) => format!("{} ({s})", cmd.name()),
        None => cmd.name().to_owned(),
    };
    let r = ui.selectable_label(on, label).on_hover_text(&tip);
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, cmd.name()));
    r
}

/// The accessibility node id of a part of block `b`, whose node is `block`: the block's own for its first
/// part, except in a table, where cells are nodes inside it.
fn part_node_id(block: egui::Id, b: &Placed, part: usize) -> egui::Id {
    if part == 0 && b.table.is_none() {
        block
    } else {
        block.with(part)
    }
}

/// The accessibility node id of a block inside the editor.
fn block_node_id(editor: egui::Id, block: feuillet_core::BlockId) -> egui::Id {
    editor.with(("block", block.0))
}
