//! The library sidebar: the folder's documents as a tree. Folders fold with a click or Enter; arrows move
//! between rows (egui focus), Enter opens a document, Escape goes back to the editor (see `app.rs`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use egui::{Id, Key, Modifiers, RichText, Ui};
use feuillet_store::Entry;

use crate::commands::EguiCommand as _;
use crate::dragging;
use crate::i18n::tr;
use crate::palette::folder_name;

/// Seconds between rescans of the library folder.
const RESCAN: f64 = 3.0;
/// Rows drawn above and below those in view.
const MARGIN: usize = 8;
/// How far each folder level is indented.
const INDENT: f32 = 14.0;

#[derive(Debug)]
pub enum Action {
    Open(PathBuf),
    New,
    Rename(PathBuf),
    Move(PathBuf),
    /// Dropped on a folder.
    Drop {
        path: PathBuf,
        folder: PathBuf,
    },
    Trash(PathBuf),
    ToggleFavourite(PathBuf),
    /// Another library folder, used before.
    Library(PathBuf),
    ChooseLibrary,
    /// Search in this folder only.
    SearchIn(PathBuf),
}

/// What the preferences have for the sidebar.
#[derive(Clone, Copy, Debug)]
pub struct Shelf<'a> {
    pub favourites: &'a [PathBuf],
    pub recent: &'a [PathBuf],
    pub libraries: &'a [PathBuf],
}

/// Recent documents listed.
const RECENT_SHOWN: usize = 5;

/// A line of the sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    /// The favourites, the recent documents or the whole library: folds like a folder.
    Section(Section),
    /// A document (by its number) in one of the first two.
    Short(usize),
    /// An entry (by its number) of the library's tree.
    Tree(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Section {
    Favourites,
    Recent,
    All,
}

impl Section {
    fn name(self) -> &'static str {
        match self {
            Section::Favourites => tr("Favourites"),
            Section::Recent => tr("Recent"),
            Section::All => tr("All documents"),
        }
    }
}

#[derive(Debug)]
pub struct Library {
    pub root: PathBuf,
    entries: Vec<Entry>,
    scanned_at: Option<f64>,
    folded: HashSet<PathBuf>,
    folded_sections: HashSet<Section>,
    /// Move keyboard focus to the current document's row on the next frame.
    focus_pending: bool,
    /// The row with the keyboard focus last frame.
    focused: Option<Id>,
    /// Its document.
    focused_doc: Option<PathBuf>,
    /// Its folder, when it is one.
    focused_folder: Option<PathBuf>,
    /// The folded folder something is dragged over.
    unfolding: dragging::Waiting,
}

impl Library {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            entries: Vec::new(),
            scanned_at: None,
            folded: HashSet::new(),
            folded_sections: HashSet::new(),
            focus_pending: false,
            focused: None,
            focused_doc: None,
            focused_folder: None,
            unfolding: dragging::Waiting::default(),
        }
    }

    /// The documents in the library, in tree order.
    pub fn documents(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| !e.is_dir)
    }

    /// Rescans on the next frame (after creating a document).
    pub fn refresh(&mut self) {
        self.scanned_at = None;
    }

    pub fn focus(&mut self) {
        self.focus_pending = true;
    }

    /// The document or the folder of the row with the keyboard focus.
    pub fn focused_row(&self) -> Option<&Path> {
        self.focused().or(self.focused_folder())
    }

    /// The document of the row with the keyboard focus.
    pub fn focused(&self) -> Option<&Path> {
        self.focused_doc.as_deref()
    }

    /// The folder of the row with the keyboard focus.
    pub fn focused_folder(&self) -> Option<&Path> {
        self.focused_folder.as_deref()
    }

    /// The panel isn't on screen: no row has the focus.
    pub fn blur(&mut self) {
        self.focused = None;
        self.focused_doc = None;
        self.focused_folder = None;
        self.focus_pending = false;
    }

    /// Reads the folder again when it is time to.
    pub fn scan(&mut self, ctx: &egui::Context, now: f64) {
        if self.scanned_at.is_none_or(|t| now - t >= RESCAN) {
            self.entries = feuillet_store::scan(&self.root);
            self.scanned_at = Some(now);
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(RESCAN));
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        current: Option<&Path>,
        shelf: &Shelf<'_>,
    ) -> Option<Action> {
        let mut action = None;
        // All of the panel: what is dropped above or below the rows goes to the library's own folder.
        let panel = ui.available_rect_before_wrap();
        ui.horizontal(|ui| {
            let title = RichText::new(folder_name(&self.root)).strong();
            let r = ui
                .menu_button(title, |ui| {
                    for l in shelf.libraries.iter().filter(|l| **l != self.root) {
                        let r = ui.button(folder_name(l));
                        if r.on_hover_text(l.display().to_string()).clicked() {
                            action = Some(Action::Library(l.clone()));
                        }
                    }
                    if ui
                        .button(crate::commands::Command::ChooseLibrary.name())
                        .clicked()
                    {
                        action = Some(Action::ChooseLibrary);
                    }
                })
                .response
                .on_hover_text(self.root.display().to_string());
            let name = format!("{} {}", tr("Library:"), folder_name(&self.root));
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
            fold_arrow(ui, false);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let cmd = crate::commands::Command::NewDocument;
                let tip = format!(
                    "{} ({})",
                    cmd.name(),
                    cmd.shortcut_text(ui.ctx()).unwrap_or_default()
                );
                let r = ui.button("+").on_hover_text(&tip);
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, cmd.name()));
                if r.clicked() {
                    action = Some(Action::New);
                }
            });
        });
        ui.separator();
        if self.entries.is_empty() {
            ui.label(RichText::new(tr("No documents yet.")).weak());
        }
        // The favourites and recent documents that are in this library, then its tree.
        let find = |p: &PathBuf| self.entries.iter().position(|e| !e.is_dir && e.path == *p);
        let favourites: Vec<usize> = shelf.favourites.iter().filter_map(find).collect();
        let recent: Vec<usize> = shelf
            .recent
            .iter()
            .filter(|p| Some(p.as_path()) != current)
            .filter_map(find)
            .take(RECENT_SHOWN)
            .collect();
        let mut rows: Vec<Row> = Vec::new();
        for (section, docs) in [
            (Section::Favourites, &favourites),
            (Section::Recent, &recent),
        ] {
            if !docs.is_empty() {
                rows.push(Row::Section(section));
                if !self.folded_sections.contains(&section) {
                    rows.extend(docs.iter().map(|&i| Row::Short(i)));
                }
            }
        }
        if !rows.is_empty() {
            rows.push(Row::Section(Section::All));
        }
        if rows.is_empty() || !self.folded_sections.contains(&Section::All) {
            // The rows not inside a folded folder.
            let mut hidden_below: Option<usize> = None;
            for (i, e) in self.entries.iter().enumerate() {
                if hidden_below.is_some_and(|d| e.depth > d) {
                    continue;
                }
                hidden_below = (e.is_dir && self.folded.contains(&e.path)).then_some(e.depth);
                rows.push(Row::Tree(i));
            }
        }
        let is_open = |i: usize| current == Some(self.entries[i].path.as_path());
        // The open document's row in the tree, or the first document's.
        let target = rows
            .iter()
            .position(|r| matches!(r, Row::Tree(i) if is_open(*i)))
            .or_else(|| {
                rows.iter().position(|r| match r {
                    Row::Tree(i) | Row::Short(i) => !self.entries[*i].is_dir,
                    Row::Section(_) => false,
                })
            });
        let mut focus_target: Option<Id> = None;
        let mut toggle = None;
        let mut toggle_section = None;
        let mut focused = None;
        let mut focused_doc = None;
        let mut focused_folder = None;

        // Only the rows in view are drawn, and some around them for the arrow keys to go to.
        let height = ui.spacing().interact_size.y;
        let step = height + ui.spacing().item_spacing.y;
        let mut area = egui::ScrollArea::vertical();
        if self.focus_pending
            && let Some(t) = target
        {
            let view = ui.available_height();
            area = area.vertical_scroll_offset((t as f32 * step - view / 2.0).max(0.0));
        }
        let list = ui.available_rect_before_wrap();
        let shown = area.show_viewport(ui, |ui, view| {
            let content_top = ui.max_rect().top();
            if let Some((_, at)) = dragging::dragged(ui) {
                dragging::scroll_at_edges(ui, at);
            }
            ui.set_height((rows.len() as f32 * step - ui.spacing().item_spacing.y).max(0.0));
            let first = ((view.top() / step).floor().max(0.0) as usize).saturating_sub(MARGIN);
            let last = ((view.bottom() / step).ceil().max(0.0) as usize + MARGIN).min(rows.len());
            let first = first.min(last);
            let top = ui.max_rect().top() + first as f32 * step;
            let rect = egui::Rect::from_x_y_ranges(
                ui.max_rect().x_range(),
                top..=top + (last - first) as f32 * step,
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                // A row keeps its id, and so its focus, while the list scrolls.
                ui.skip_ahead_auto_ids(first);
                for (n, &row) in rows.iter().enumerate().take(last).skip(first) {
                    let size = egui::vec2(ui.available_width(), height);
                    let layout = egui::Layout::left_to_right(egui::Align::Center);
                    ui.allocate_ui_with_layout(size, layout, |ui| {
                        ui.set_min_height(height);
                        let folding = match row {
                            Row::Section(s) => Some((self.folded_sections.contains(&s), 0)),
                            Row::Tree(i) if self.entries[i].is_dir => {
                                let e = &self.entries[i];
                                Some((self.folded.contains(&e.path), e.depth))
                            }
                            _ => None,
                        };
                        let r = match (folding, row) {
                            (Some((folded, depth)), _) => {
                                ui.add_space(depth as f32 * INDENT);
                                fold_arrow(ui, folded);
                                let (name, text) = match row {
                                    Row::Section(s) => {
                                        (s.name(), RichText::new(s.name()).small().strong())
                                    }
                                    Row::Tree(i) | Row::Short(i) => {
                                        let name = self.entries[i].name.as_str();
                                        (name, RichText::new(name))
                                    }
                                };
                                let r = whole_row(ui, false, text);
                                r.widget_info(|| {
                                    egui::WidgetInfo::labeled(egui::Role::TreeItem, true, name)
                                });
                                ui.ctx().accesskit_node_builder(r.id, |n| {
                                    n.set_expanded(!folded);
                                });
                                let r = match row {
                                    Row::Tree(i) => dragging::source(ui, r, &self.entries[i].path),
                                    _ => r,
                                };
                                if let Row::Tree(i) = row {
                                    let folder = &self.entries[i].path;
                                    if r.has_focus() {
                                        focused_folder = Some(folder.clone());
                                        if trash_key(ui) {
                                            action = Some(Action::Trash(folder.clone()));
                                        }
                                    }
                                    r.context_menu(|ui| {
                                        let keys = crate::commands::Command::SearchLibrary
                                            .shortcut_text(ui.ctx())
                                            .unwrap_or_default();
                                        let item = egui::Button::new(tr("Search in this folder"));
                                        if ui.add(item.shortcut_text(keys)).clicked() {
                                            action = Some(Action::SearchIn(folder.clone()));
                                        }
                                        if let Some(a) = file_menu(ui, folder) {
                                            action = Some(a);
                                        }
                                    });
                                }
                                if r.clicked() {
                                    match row {
                                        Row::Section(s) => toggle_section = Some(s),
                                        Row::Tree(i) | Row::Short(i) => {
                                            toggle = Some(self.entries[i].path.clone());
                                        }
                                    }
                                }
                                r
                            }
                            (None, Row::Tree(i) | Row::Short(i)) => {
                                let e = &self.entries[i];
                                let depth = if row == Row::Tree(i) { e.depth } else { 0 };
                                ui.add_space(depth as f32 * INDENT);
                                // Line up with folder names, which follow an arrow.
                                ui.allocate_exact_size(
                                    egui::vec2(10.0, 10.0),
                                    egui::Sense::hover(),
                                );
                                let open = row == Row::Tree(i) && is_open(i);
                                let r = whole_row(ui, open, RichText::new(&e.name));
                                let r = dragging::source(ui, r, &e.path);
                                if r.clicked() {
                                    action = Some(Action::Open(e.path.clone()));
                                }
                                let favourite = favourites.contains(&i);
                                r.context_menu(|ui| {
                                    if let Some(a) = document_menu(ui, &e.path, favourite) {
                                        action = Some(a);
                                    }
                                });
                                if r.has_focus() {
                                    focused_doc = Some(e.path.clone());
                                    if trash_key(ui) {
                                        action = Some(Action::Trash(e.path.clone()));
                                    }
                                }
                                r
                            }
                            (None, Row::Section(_)) => return,
                        };
                        if target == Some(n) {
                            focus_target = Some(r.id);
                        }
                        if r.has_focus() {
                            // Follows the keys, and lets the wheel scroll away from the row.
                            if self.focused != Some(r.id) {
                                r.scroll_to_me(None);
                            }
                            focused = Some(r.id);
                        }
                    });
                }
            });
            content_top
        });
        if let Some((path, at)) = dragging::dragged(ui) {
            let top = shown.inner;
            let under = (list.contains(at) && at.y >= top)
                .then(|| rows.get(((at.y - top) / step) as usize))
                .flatten();
            let folder = match under {
                Some(Row::Tree(i)) if self.entries[*i].is_dir => {
                    Some(self.entries[*i].path.as_path())
                }
                Some(Row::Tree(i)) => self.entries[*i].path.parent(),
                Some(Row::Section(Section::All)) => Some(self.root.as_path()),
                // The favourites and the recent documents are no folders.
                Some(Row::Section(_) | Row::Short(_)) => None,
                None => panel.contains(at).then_some(self.root.as_path()),
            };
            let folder = folder.filter(|f| dragging::can_go(&path, f));
            let folded = folder.filter(|f| self.folded.contains(*f));
            if self.unfolding.over(ui, folded) {
                toggle = folded.map(Path::to_path_buf);
            }
            // The folder's rows, down to the last thing in it; the whole list for the library's.
            let around = |f: &Path| {
                if f == self.root {
                    return list;
                }
                let inside =
                    |r: &Row| matches!(r, Row::Tree(i) if self.entries[*i].path.starts_with(f));
                let first = rows.iter().position(inside).unwrap_or(0);
                let last = rows.iter().rposition(inside).unwrap_or(first);
                let y = |n: usize| top + n as f32 * step;
                let rect = egui::Rect::from_x_y_ranges(list.x_range(), y(first)..=y(last) + height);
                rect.intersect(list)
            };
            let name = path.file_stem().unwrap_or(path.as_os_str());
            let name = match self.entries.iter().find(|e| e.path == path) {
                Some(e) => e.name.clone(),
                None => name.to_string_lossy().into_owned(),
            };
            let to = folder.map(|f| (folder_name(f), around(f)));
            let to = to.as_ref().map(|(name, rect)| (name.as_str(), *rect));
            dragging::draw(ui, at, &name, to);
            if dragging::dropped(ui)
                && let Some(folder) = folder
            {
                action = Some(Action::Drop {
                    folder: folder.to_path_buf(),
                    path,
                });
            }
        }
        self.focused = focused;
        self.focused_doc = focused_doc;
        self.focused_folder = focused_folder;
        if let Some(s) = toggle_section
            && !self.folded_sections.remove(&s)
        {
            self.folded_sections.insert(s);
        }
        if let Some(path) = toggle
            && !self.folded.remove(&path)
        {
            self.folded.insert(path);
        }
        if std::mem::take(&mut self.focus_pending)
            && let Some(id) = focus_target
        {
            ui.memory_mut(|m| m.request_focus(id));
        }
        action
    }
}

/// A row's name, over the rest of the row's width; a long one is cut.
pub(crate) fn whole_row(ui: &mut Ui, on: bool, text: RichText) -> egui::Response {
    let layout = egui::Layout::top_down_justified(egui::Align::LEFT);
    ui.with_layout(layout, |ui| {
        ui.add(egui::Button::selectable(on, text).truncate())
    })
    .inner
}

/// What can be done with a document, on its row's menu (right click).
fn document_menu(ui: &mut Ui, path: &Path, favourite: bool) -> Option<Action> {
    let mut action = None;
    let star = if favourite {
        tr("Remove from favourites")
    } else {
        tr("Add to favourites")
    };
    if ui.button(star).clicked() {
        action = Some(Action::ToggleFavourite(path.to_path_buf()));
    }
    file_menu(ui, path).or(action)
}

/// The key that moves the row with the focus to the trash.
fn trash_key(ui: &Ui) -> bool {
    ui.input_mut(|i| {
        i.consume_key(Modifiers::NONE, Key::Delete)
            || i.consume_key(Modifiers::MAC_CMD, Key::Backspace)
    })
}

/// What can be done with a document as with a folder.
fn file_menu(ui: &mut Ui, path: &Path) -> Option<Action> {
    let mut action = None;
    let path = || path.to_path_buf();
    if ui
        .add(egui::Button::new(tr("Rename…")).shortcut_text("F2"))
        .clicked()
    {
        action = Some(Action::Rename(path()));
    }
    if ui.button(tr("Move to another folder…")).clicked() {
        action = Some(Action::Move(path()));
    }
    let key = ui.ctx().format_shortcut(&if cfg!(target_os = "macos") {
        egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::Backspace)
    } else {
        egui::KeyboardShortcut::new(Modifiers::NONE, Key::Delete)
    });
    if ui
        .add(egui::Button::new(tr("Move to the trash")).shortcut_text(key))
        .clicked()
    {
        action = Some(Action::Trash(path()));
    }
    action
}

/// A small triangle: pointing right for a folded folder, down for an open one.
pub(crate) fn fold_arrow(ui: &mut Ui, folded: bool) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
    let c = rect.center();
    let r = 3.5;
    let points = if folded {
        vec![
            c + egui::vec2(-r * 0.6, -r),
            c + egui::vec2(r, 0.0),
            c + egui::vec2(-r * 0.6, r),
        ]
    } else {
        vec![
            c + egui::vec2(-r, -r * 0.6),
            c + egui::vec2(r, -r * 0.6),
            c + egui::vec2(0.0, r),
        ]
    };
    let color = ui.visuals().weak_text_color();
    ui.painter().add(egui::Shape::convex_polygon(
        points,
        color,
        egui::Stroke::NONE,
    ));
}
