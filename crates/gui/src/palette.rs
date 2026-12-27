//! The palette (`Ctrl+P`): one search box for every command, with its shortcut, and every document in the
//! library. Matching is fuzzy and ignores case and accents ("evenement" finds "Événement"). Arrows move,
//! Enter runs, Escape closes and gives the editor its focus back.

use std::path::{Path, PathBuf};

use egui::{Align2, Area, Context, EventFilter, Frame, Key, Order, RichText, vec2};
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

use crate::commands::{self, Command, EguiCommand as _};
use crate::i18n::tr;

/// What the palette lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Command(Command),
    Document(Doc),
    /// Another library folder, used before.
    Library(PathBuf),
}

/// A document in the library, as the palette shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Doc {
    pub path: PathBuf,
    pub name: String,
    /// The folder inside the library ("" at the top), shown after the name.
    pub folder: String,
}

/// Entries shown at most, so a large library stays quick.
const MAX_ITEMS: usize = 60;
/// Recent documents listed before the commands when nothing is typed.
const RECENT_SHOWN: usize = 8;
/// The palette's distance from the top of the window, the height of its list when it scrolls, and the room
/// left under it in a low window.
const TOP: f32 = 60.0;
const LIST_HEIGHT: f32 = 360.0;
const MARGIN: f32 = 16.0;

/// The palette's entries for `query`, best first. With an empty query: recent documents, then every
/// command in table order. The palette's own command is never listed.
pub fn rank(
    query: &str,
    docs: &[Doc],
    recent: &[PathBuf],
    libraries: &[PathBuf],
    current: Option<&Path>,
) -> Vec<Item> {
    let commands = commands::ALL.into_iter().filter(|c| *c != Command::Palette);
    if query.trim().is_empty() {
        let recent_docs = recent
            .iter()
            .filter(|p| Some(p.as_path()) != current)
            .filter_map(|p| docs.iter().find(|d| &d.path == p))
            .take(RECENT_SHOWN)
            .cloned()
            .map(Item::Document);
        let folders = libraries.iter().cloned().map(Item::Library);
        return recent_docs
            .chain(commands.map(Item::Command))
            .chain(folders)
            .collect();
    }
    let pattern = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut buf = Vec::new();
    let mut score = |text: &str| pattern.score(Utf32Str::new(text, &mut buf), &mut matcher);
    let mut found: Vec<(u32, usize, Item)> = Vec::new();
    for (i, c) in commands.enumerate() {
        if let Some(s) = score(c.name()) {
            found.push((s, i, Item::Command(c)));
        }
    }
    for (i, d) in docs.iter().enumerate() {
        let text = if d.folder.is_empty() {
            d.name.clone()
        } else {
            format!("{} {}", d.name, d.folder)
        };
        if let Some(s) = score(&text) {
            found.push((s, commands::ALL.len() + i, Item::Document(d.clone())));
        }
    }
    for (i, l) in libraries.iter().enumerate() {
        if let Some(s) = score(&library_label(l)) {
            let at = commands::ALL.len() + docs.len() + i;
            found.push((s, at, Item::Library(l.clone())));
        }
    }
    // Best score first; ties keep the list order.
    found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    found.truncate(MAX_ITEMS);
    found.into_iter().map(|(_, _, item)| item).collect()
}

/// "Library: Notes".
fn library_label(root: &Path) -> String {
    format!("{} {}", tr("Library:"), folder_name(root))
}

/// The last part of a folder's path.
pub fn folder_name(root: &Path) -> String {
    root.file_name().map_or_else(
        || root.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

#[derive(Debug, Default)]
pub struct Palette {
    open: bool,
    query: String,
    selected: usize,
    /// The search box needs focus (just opened).
    focus_pending: bool,
}

impl Palette {
    pub fn open(&mut self) {
        self.open = true;
        self.query.clear();
        self.selected = 0;
        self.focus_pending = true;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Shows the palette when open and returns the chosen entry. Escape or a click outside closes it
    /// ([`Palette::is_open`] turns false); the caller then gives the editor focus back.
    pub fn show(
        &mut self,
        ctx: &Context,
        docs: &[Doc],
        recent: &[PathBuf],
        libraries: &[PathBuf],
        current: Option<&Path>,
    ) -> Option<Item> {
        if !self.open {
            return None;
        }
        let items = rank(&self.query, docs, recent, libraries, current);
        self.selected = self.selected.min(items.len().saturating_sub(1));
        let (down, up, enter, escape) = ctx.input(|i| {
            (
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::Enter),
                i.key_pressed(Key::Escape),
            )
        });
        let n = items.len();
        let moved = (down || up) && n > 0;
        if down && n > 0 {
            self.selected = (self.selected + 1) % n;
        }
        if up && n > 0 {
            self.selected = (self.selected + n - 1) % n;
        }
        let mut chosen = None;
        let area = Area::new(egui::Id::unique("feuillet-palette"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_TOP, vec2(0.0, TOP))
            .show(ctx, |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(480.0);
                    let label = ui.label(RichText::new(Command::Palette.name()).weak());
                    let before = self.query.clone();
                    let field = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.query)
                                .hint_text(tr("Type a command or a document name"))
                                .desired_width(f32::INFINITY)
                                .return_key(None)
                                .event_filter(EventFilter {
                                    tab: false,
                                    horizontal_arrows: true,
                                    vertical_arrows: true,
                                    escape: true,
                                }),
                        )
                        .labelled_by(label.id);
                    if std::mem::take(&mut self.focus_pending) {
                        field.request_focus();
                    }
                    if self.query != before {
                        self.selected = 0;
                    }
                    ui.separator();
                    if items.is_empty() {
                        ui.label(RichText::new(tr("Nothing found.")).weak());
                    }
                    // The popup keeps its last size, and the list gets only that room: it must ask for
                    // more, or it stays as short as its shortest results.
                    let above = TOP + ui.cursor().top() - ui.min_rect().top();
                    let below = ctx.content_rect().height() - above - MARGIN;
                    let height = below.clamp(64.0, LIST_HEIGHT);
                    egui::ScrollArea::vertical()
                        .max_height(height)
                        .min_scrolled_height(height)
                        .show(ui, |ui| {
                            for (i, item) in items.iter().enumerate() {
                                let on = i == self.selected;
                                let r = ui
                                    .horizontal(|ui| {
                                        let r = match item {
                                            Item::Command(c) => ui.selectable_label(on, c.name()),
                                            Item::Document(d) => ui.selectable_label(on, &d.name),
                                            Item::Library(l) => {
                                                ui.selectable_label(on, library_label(l))
                                            }
                                        };
                                        let detail = match item {
                                            Item::Command(c) => {
                                                c.shortcut_text(ui.ctx()).unwrap_or_default()
                                            }
                                            Item::Document(d) => d.folder.clone(),
                                            Item::Library(l) => l.display().to_string(),
                                        };
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(RichText::new(detail).weak());
                                            },
                                        );
                                        r
                                    })
                                    .inner;
                                if on && moved {
                                    r.scroll_to_me(None);
                                }
                                if r.clicked() {
                                    chosen = Some(item.clone());
                                }
                            }
                        });
                });
            });
        if enter {
            chosen = chosen.or_else(|| items.get(self.selected).cloned());
        }
        let clicked_outside = area.response.clicked_elsewhere();
        if chosen.is_some() || escape || clicked_outside {
            self.open = false;
        }
        chosen
    }
}
