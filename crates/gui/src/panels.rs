//! The sidebar: a strip of tabs on the left edge, and beside it the panel of the chosen one (the library's
//! folder, the outline with the links to the document, search, properties). What a shortcut or a click does
//! is decided by [`feuillet_core::sidebar`]; the panels are in their own modules.

use std::f32::consts::FRAC_PI_2;
use std::path::{Path, PathBuf};

use egui::{Id, Margin, Panel, Rect, RichText, Sense, Ui, Vec2, WidgetInfo};
use feuillet_core::sidebar::{Focus, Place, Sidebar, Tab};
use feuillet_store::{Prefs, UiState};

use crate::app::App;
use crate::commands::{Command, EguiCommand as _};
use crate::i18n::tr;
use crate::outline;
use crate::sidebar::{Action, Shelf};
use crate::theme::{self, Tokens};

const DEFAULT_WIDTH: f32 = 260.0;
const MIN_WIDTH: f32 = 180.0;
/// The strip's width without its margins.
const STRIP: f32 = 24.0;
/// Space before and after a tab's name.
const TAB_PADDING: f32 = 9.0;

/// The buttons at the bottom of the strip.
const ROUND: [Command; 4] = [
    Command::Palette,
    Command::Settings,
    Command::Help,
    Command::About,
];

/// The sidebar's state in the window.
#[derive(Debug, Default)]
pub struct Side {
    pub state: Sidebar,
    /// The width the user gave it.
    width: Option<u16>,
    /// The width at the last frame, and whether the user is changing it.
    drawn: Option<f32>,
    resizing: bool,
    /// Where the state is kept, and what is there; `None` keeps nothing (tests, the sample).
    kept: Option<(PathBuf, Option<UiState>)>,
    /// The keyboard was in the sidebar at the last frame.
    pub focused: bool,
    /// The keyboard goes to this place's panel on the next frame.
    pending: Option<Place>,
}

impl Side {
    /// Keeps the width once the user has dragged the edge. A panel that only needed more room, or a narrow
    /// window, doesn't change it.
    fn follow_width(&mut self, ui: &Ui, width: f32) {
        let down = ui.input(|i| i.pointer.primary_down());
        let changed = self.drawn.is_some_and(|w| (w - width).abs() > 0.5);
        self.resizing |= down && changed;
        if self.resizing && !down {
            self.resizing = false;
            self.width = Some(width.round() as u16);
        }
        self.drawn = Some(width);
    }
}

impl App {
    /// Takes the window's state from `path`, and keeps it there from now on.
    pub fn set_ui_state(&mut self, path: PathBuf) {
        let kept = UiState::load(&path);
        if let Some(s) = kept {
            self.side.state = s.sidebar;
            self.side.width = s.width;
        }
        self.side.kept = Some((path, kept));
    }

    /// The width of the open panel (used by tests).
    pub fn sidebar_width(&self) -> f32 {
        self.side.drawn.unwrap_or(0.0)
    }

    pub(crate) fn run_side_command(&mut self, place: Place) {
        let focused = self.side.focused;
        if place == Place::Tab(Tab::Search)
            && let Some(lib) = &self.library
            && let Some(folder) = lib.focused_folder()
        {
            // From a folder's row: search in that folder.
            self.links.search.set_folder(Some(folder.to_path_buf()));
        }
        let focus = self.side.state.press(place, focused);
        self.side_focus(focus);
    }

    /// Shows or hides the sidebar; the text keeps the keyboard.
    pub(crate) fn toggle_sidebar(&mut self) {
        self.side.state.open = !self.side.state.open;
        if !self.side.state.open {
            self.view.focus();
        }
    }

    fn side_focus(&mut self, focus: Focus) {
        let place = match focus {
            Focus::Text => {
                self.view.focus();
                return;
            }
            Focus::Sidebar(place) => place,
        };
        self.side.pending = Some(place);
        match place {
            Place::Tab(Tab::Folder) => {
                if let Some(lib) = &mut self.library {
                    lib.focus();
                }
            }
            Place::Tab(Tab::Outline) => self.outline.focus(),
            Place::Tab(Tab::Search) => self.links.search.focus(),
            Place::Tab(Tab::Properties) => self.properties.focus(),
            Place::Backlinks => self.links.backlinks.focus(),
        }
    }

    pub(crate) fn show_sidebar(&mut self, ui: &mut Ui, tokens: &Tokens, now: f64) {
        // The palette lists the library's documents too, so it is read whatever the sidebar shows.
        if let Some(lib) = &mut self.library {
            lib.scan(ui.ctx(), now);
            if !self.side.state.shows(Tab::Folder) {
                lib.blur();
            }
        }
        let strip = self.tab_strip(ui, now);
        let mut area = strip.rect;
        // The widget that takes the keyboard when the panel has nothing to give it to.
        let mut fallback = strip.selected;
        if self.side.state.open {
            let width = self.side.width.map_or(DEFAULT_WIDTH, f32::from);
            let shown = Panel::left("sidebar")
                .frame(theme::side_panel(ui))
                .resizable(true)
                .default_size(width)
                .min_size(MIN_WIDTH)
                .show(ui, |ui| match self.side.state.tab() {
                    Tab::Folder => {
                        self.folder_panel(ui);
                        None
                    }
                    Tab::Outline => self.outline_panel(ui, tokens, now),
                    Tab::Search => {
                        self.search_panel(ui, tokens);
                        None
                    }
                    Tab::Properties => {
                        self.properties_panel(ui, now);
                        None
                    }
                });
            let rect = shown.response.rect;
            area = area.union(rect);
            if self.side.pending == Some(Place::Backlinks) {
                fallback = shown.inner.or(fallback);
            }
            self.side.follow_width(ui, rect.width());
        } else {
            self.side.drawn = None;
        }
        self.side.focused = has_focus(ui, area);
        if self.side.pending.take().is_some()
            && self.side.state.open
            && !self.side.focused
            && let Some(id) = fallback
        {
            ui.memory_mut(|m| m.request_focus(id));
            self.side.focused = true;
        }
        self.keep_ui_state();
    }
}

/// What the strip drew.
struct Strip {
    rect: Rect,
    /// The button of the chosen tab.
    selected: Option<Id>,
}

impl App {
    fn keep_ui_state(&mut self) {
        let now = UiState {
            sidebar: self.side.state,
            width: self.side.width,
        };
        if let Some((path, kept)) = &mut self.side.kept
            && *kept != Some(now)
        {
            *kept = Some(now);
            // Losing it is harmless, so an error isn't worth a message.
            let _ = now.save(path);
        }
    }

    fn tab_strip(&mut self, ui: &mut Ui, now: f64) -> Strip {
        let state = self.side.state;
        let mut clicked = None;
        let mut toggle = false;
        let mut run = None;
        let mut selected = None;
        let frame = theme::side_panel(ui).inner_margin(Margin::symmetric(3, 8));
        let shown = Panel::left("tabs")
            .frame(frame)
            .resizable(false)
            .exact_size(STRIP + 6.0)
            .show(ui, |ui| {
                let buttons = Panel::bottom("strip-buttons")
                    .frame(egui::Frame::NONE.inner_margin(Margin {
                        top: 4,
                        ..Margin::ZERO
                    }))
                    .resizable(false)
                    .show_separator_line(false);
                buttons.show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for cmd in ROUND {
                        if round_button(ui, cmd) {
                            run = Some(cmd);
                        }
                    }
                });
                // In a very low window the last tabs scroll.
                let area = egui::ScrollArea::vertical()
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
                area.show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    toggle = fold_button(ui, state.open);
                    for tab in Tab::ALL {
                        let r = tab_button(ui, tab, state.shows(tab));
                        if r.clicked() {
                            clicked = Some(tab);
                        }
                        if state.tab() == tab {
                            selected = Some(r.id);
                        }
                    }
                });
            });
        if toggle {
            self.toggle_sidebar();
        }
        if let Some(cmd) = run {
            self.run_app_command(ui.ctx(), cmd, now);
        }
        if let Some(tab) = clicked {
            let focus = self.side.state.click(tab);
            self.side_focus(focus);
        }
        Strip {
            rect: shown.response.rect,
            selected,
        }
    }

    fn folder_panel(&mut self, ui: &mut Ui) {
        let Some(lib) = &mut self.library else {
            ui.strong(Tab::Folder.name());
            ui.separator();
            ui.label(RichText::new(tr("No folder is open.")).weak());
            if ui.button(Command::ChooseLibrary.name()).clicked() {
                self.choose_library();
            }
            return;
        };
        let current = self.session.as_ref().map(|s| s.path().to_path_buf());
        let none = Prefs::default();
        let prefs = self.prefs.as_ref().map_or(&none, |(_, p)| p);
        let shelf = Shelf {
            favourites: &prefs.favourites,
            recent: &prefs.recent,
            libraries: &prefs.libraries,
        };
        match lib.show(ui, current.as_deref(), &shelf) {
            Some(Action::Open(p)) => {
                if current.as_deref() != Some(p.as_path()) {
                    self.open(&p);
                }
                self.view.focus();
            }
            Some(Action::New) => self.new_document(),
            Some(Action::Rename(p)) => self.ask_name(&p),
            Some(Action::Move(p)) => self.ask_place(&p),
            Some(Action::Drop { path, folder }) => {
                if let Err(e) = self.move_to(&path, &folder) {
                    let name = crate::files::stem(&path);
                    self.set_notice(format!("{} “{name}”. {e}", tr("Not moved:")));
                }
            }
            Some(Action::Trash(p)) => self.ask_trash(&p),
            Some(Action::ToggleFavourite(p)) => self.toggle_favourite(&p),
            Some(Action::Library(root)) => self.open_library(&root),
            Some(Action::ChooseLibrary) => self.choose_library(),
            Some(Action::SearchIn(folder)) => {
                self.links.search.set_folder(Some(folder));
                let place = Place::Tab(Tab::Search);
                let focus = self.side.state.press(place, false);
                self.side_focus(focus);
            }
            None => {}
        }
    }

    /// The headings, and the links to the document below them. Returns the links' header.
    fn outline_panel(&mut self, ui: &mut Ui, tokens: &Tokens, now: f64) -> Option<Id> {
        if !self.has_doc() {
            no_document(ui, Tab::Outline);
            return None;
        }
        let header = self.backlinks_section(ui, tokens);
        let caret = self.view.editor.selection().head.block;
        let action = self.outline.show(ui, self.view.editor.doc(), caret);
        if action.is_some() {
            // These act on the page, so show it.
            self.show_the_page();
        }
        match action {
            Some(outline::Action::Go(block)) => self.view.go_to_block(block),
            Some(outline::Action::Move { heading, up }) => {
                self.view.editor.move_section(Some(heading), up, now);
            }
            Some(outline::Action::MoveTo { heading, before }) => {
                self.view.editor.move_section_to(heading, before, now);
                self.view.go_to_block(heading);
            }
            None => {}
        }
        Some(header)
    }

    fn backlinks_section(&mut self, ui: &mut Ui, tokens: &Tokens) -> Id {
        let path = self.path().map(Path::to_path_buf);
        let links = &mut self.links;
        let index = links.index.as_ref();
        let count = links.backlinks.count(index, path.as_deref());
        let open = self.side.state.backlinks;
        let mut place = None;
        let header = |ui: &mut Ui| {
            ui.add_space(6.0);
            backlinks_header(ui, open, count)
        };
        let r = if open {
            Panel::bottom("backlinks")
                .frame(egui::Frame::NONE)
                .resizable(true)
                .default_size(ui.available_height() * 0.4)
                .size_range(80.0..=(ui.available_height() - 80.0).max(80.0))
                .show(ui, |ui| {
                    let r = header(ui);
                    place = links.backlinks.show(ui, tokens, index, path.as_deref());
                    r
                })
                .inner
        } else {
            Panel::bottom("backlinks-folded")
                .frame(egui::Frame::NONE)
                .resizable(false)
                .show(ui, header)
                .inner
        };
        if r.clicked() {
            self.side.state.backlinks = !open;
        }
        if let Some(place) = place {
            self.open_place(&place);
        }
        r.id
    }

    fn search_panel(&mut self, ui: &mut Ui, tokens: &Tokens) {
        let path = self.path().map(Path::to_path_buf);
        let at = path.as_deref().unwrap_or(Path::new(""));
        let open = self.has_doc().then(|| (at, self.view.editor.doc()));
        let links = &mut self.links;
        let place = links.search.show(ui, tokens, links.index.as_ref(), open);
        if let Some(place) = place {
            self.open_place(&place);
        }
    }

    fn properties_panel(&mut self, ui: &mut Ui, now: f64) {
        if !self.has_doc() {
            no_document(ui, Tab::Properties);
            return;
        }
        let fm = self.view.editor.doc().front_matter.as_deref();
        let change = egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| self.properties.show(ui, fm))
            .inner;
        if let Some(change) = change {
            self.apply_property_change(change, now);
        }
    }
}

fn no_document(ui: &mut Ui, tab: Tab) {
    ui.strong(tab.name());
    ui.separator();
    ui.label(RichText::new(tr("No document is open.")).weak());
}

/// Whether the widget with the keyboard is in `area`, and not in a window over it.
fn has_focus(ui: &Ui, area: Rect) -> bool {
    let id = ui.memory(|m| m.focused());
    id.and_then(|id| ui.ctx().read_response(id))
        .is_some_and(|r| r.layer_id == ui.layer_id() && area.contains(r.rect.center()))
}

/// The button at the top of the strip: an arrow towards the edge when the sidebar can be hidden.
fn fold_button(ui: &mut Ui, open: bool) -> bool {
    let cmd = Command::ToggleSidebar;
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(STRIP), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, cmd.name()));
    ui.ctx()
        .accesskit_node_builder(r.id, |n| n.set_expanded(open));
    let look = ui.style().interact(&r);
    if r.hovered() || r.has_focus() {
        let edge = egui::StrokeKind::Inside;
        ui.painter().rect(
            rect,
            look.corner_radius,
            look.weak_bg_fill,
            look.bg_stroke,
            edge,
        );
    }
    let c = rect.center();
    let x = if open { 2.5 } else { -2.5 };
    let points = vec![
        c + Vec2::new(x, -5.0),
        c + Vec2::new(-x, 0.0),
        c + Vec2::new(x, 5.0),
    ];
    let stroke = egui::Stroke::new(1.5, look.text_color());
    ui.painter().add(egui::Shape::line(points, stroke));
    let clicked = r.clicked();
    r.on_hover_text(tip(ui, cmd));
    clicked
}

/// A round button with only a picture of what it does; its name is in its tip, and for screen readers.
fn round_button(ui: &mut Ui, cmd: Command) -> bool {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(STRIP), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, cmd.name()));
    let look = ui.style().interact(&r);
    let c = rect.center();
    let p = ui.painter();
    p.circle(c, STRIP / 2.0 - 0.5, look.weak_bg_fill, look.bg_stroke);
    let color = look.text_color();
    let line = egui::Stroke::new(1.5, color);
    match cmd {
        Command::Palette => {
            let prompt = [(-5.0, -4.0), (-1.0, 0.0), (-5.0, 4.0)];
            let prompt = prompt.map(|(x, y)| c + Vec2::new(x, y)).to_vec();
            p.add(egui::Shape::line(prompt, line));
            p.hline(c.x + 0.5..=c.x + 5.5, c.y + 4.0, line);
        }
        Command::Settings => p.extend(gear(c, line)),
        _ => {
            let text = if cmd == Command::Help { "?" } else { "i" };
            let font = egui::FontId::proportional(15.0);
            p.text(c, egui::Align2::CENTER_CENTER, text, font, color);
        }
    }
    let clicked = r.clicked();
    r.on_hover_text(tip(ui, cmd));
    clicked
}

fn gear(c: egui::Pos2, line: egui::Stroke) -> [egui::Shape; 2] {
    const TEETH: u8 = 8;
    let step = std::f32::consts::TAU / f32::from(TEETH);
    // Around each tooth: up its side, along its top, and down.
    let corners = [(-0.30, 4.6), (-0.17, 6.8), (0.17, 6.8), (0.30, 4.6)];
    let points = (0..TEETH)
        .flat_map(|i| corners.map(|(at, r)| c + r * Vec2::angled((f32::from(i) + at) * step)));
    let line = egui::Stroke::new(1.2, line.color);
    [
        egui::Shape::closed_line(points.collect(), line),
        egui::Shape::circle_stroke(c, 2.0, line),
    ]
}

fn tip(ui: &Ui, cmd: Command) -> String {
    match cmd.shortcut_text(ui.ctx()) {
        Some(keys) => format!("{} ({keys})", cmd.name()),
        None => cmd.name().to_owned(),
    }
}

/// A tab's button, its name written from bottom to top.
fn tab_button(ui: &mut Ui, tab: Tab, on: bool) -> egui::Response {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galley =
        ui.painter()
            .layout_no_wrap(tab.name().to_owned(), font, egui::Color32::PLACEHOLDER);
    let size = Vec2::new(STRIP, galley.size().x + 2.0 * TAB_PADDING);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    r.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, on, tab.name()));
    ui.ctx().accesskit_node_builder(r.id, |n| {
        n.set_role(egui::accesskit::Role::Tab);
        n.set_selected(on);
    });
    let look = ui.style().interact_selectable(&r, on);
    if on || r.hovered() || r.has_focus() {
        let edge = egui::StrokeKind::Inside;
        ui.painter().rect(
            rect,
            look.corner_radius,
            look.weak_bg_fill,
            look.bg_stroke,
            edge,
        );
    }
    let at = egui::pos2(
        rect.center().x - galley.size().y / 2.0,
        rect.bottom() - TAB_PADDING,
    );
    let text = egui::epaint::TextShape::new(at, galley, look.text_color());
    ui.painter().add(text.with_angle(-FRAC_PI_2));
    let tip = tip(ui, tab.command());
    r.on_hover_text(tip)
}

/// The title of the links to the document, with their number; it folds them.
fn backlinks_header(ui: &mut Ui, open: bool, count: Option<usize>) -> egui::Response {
    let name = match count {
        Some(n) => format!("{} ({n})", tr("Linked from")),
        None => tr("Linked from").to_owned(),
    };
    let r = ui
        .horizontal(|ui| {
            crate::sidebar::fold_arrow(ui, !open);
            let text = RichText::new(&name).strong();
            crate::sidebar::whole_row(ui, false, text)
        })
        .inner;
    ui.ctx()
        .accesskit_node_builder(r.id, |n| n.set_expanded(open));
    let tip = tip(ui, Command::ToggleBacklinks);
    r.on_hover_text(tip)
}
