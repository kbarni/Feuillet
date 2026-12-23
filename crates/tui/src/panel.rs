//! The sidebar's tabs: the library's folder (`files.rs`), the outline with the links to the document below,
//! and the properties. `feuillet_core::sidebar` says what opens and closes them. The search stays a list
//! over the page: its results need more room than the sidebar has.

use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use feuillet_core::containers;
use feuillet_core::i18n::tr;
use feuillet_core::keymap::Command;
use feuillet_core::sidebar::{Focus, Place, Tab};
use feuillet_store::UiState;

use crate::app::App;
use crate::keys::Act;
use crate::lists::{Item, Pick};

/// The tabs there are here.
pub const TABS: [Tab; 3] = [Tab::Folder, Tab::Outline, Tab::Properties];

/// The rows of the outline or the properties.
#[derive(Debug, Default)]
pub struct Panel {
    pub items: Vec<Item>,
    pub selected: usize,
    pub top: usize,
    /// The row of the section the caret is in.
    pub current: Option<usize>,
}

impl Panel {
    pub fn move_by(&mut self, rows: isize) {
        let last = self.items.len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(rows).min(last);
    }

    fn select(&mut self, is: impl Fn(&Pick) -> bool) {
        let row = self.items.iter().position(|i| is(&i.pick));
        self.selected = row.unwrap_or(self.selected);
    }
}

impl App {
    /// Takes the sidebar's state from `path`, and keeps it there from now on.
    pub fn set_ui_state(&mut self, path: PathBuf) {
        let kept = UiState::load(&path);
        if let Some(s) = kept
            && TABS.contains(&s.sidebar.tab())
        {
            self.tabs = s.sidebar;
        }
        self.kept_state = Some((path, kept));
    }

    pub(crate) fn keep_ui_state(&mut self) {
        let now = UiState {
            sidebar: self.tabs,
            width: None,
        };
        if let Some((path, kept)) = &mut self.kept_state
            && *kept != Some(now)
        {
            *kept = Some(now);
            // Losing it is harmless, so an error isn't worth a message.
            let _ = now.save(path);
        }
    }

    /// Whether the sidebar is drawn, in a window that is wide enough for both or not.
    pub(crate) fn shows_side(&self, wide: bool) -> bool {
        self.has_side() && self.tabs.open && (wide || self.side.focused)
    }

    /// Whether the sidebar has something to show.
    pub(crate) fn has_side(&self) -> bool {
        self.tabs.tab() != Tab::Folder || self.library.is_some()
    }

    /// The keyboard is in the library's folder.
    pub(crate) fn in_folder(&self) -> bool {
        self.side.focused && self.tabs.shows(Tab::Folder)
    }

    /// Goes to the library's folder.
    pub(crate) fn focus_folder(&mut self) {
        let focus = self.tabs.press(Place::Tab(Tab::Folder), false);
        self.side_focus(focus);
    }

    pub(crate) fn go_to_panel(&mut self, place: Place) {
        let focus = self.tabs.press(place, self.side.focused);
        self.side_focus(focus);
    }

    /// Shows or hides the sidebar. In a narrow window it is only there with the keyboard in it.
    pub(crate) fn toggle_sidebar(&mut self) {
        if self.shows_side(self.areas.wide) {
            self.tabs.open = false;
            self.side.focused = false;
        } else {
            self.tabs.open = true;
            self.side.focused = !self.areas.wide;
            self.fill_panel();
        }
    }

    pub(crate) fn side_focus(&mut self, focus: Focus) {
        let Focus::Sidebar(place) = focus else {
            self.side.focused = false;
            return;
        };
        self.page.popup = None;
        self.side.focused = true;
        self.fill_panel();
        match place {
            Place::Backlinks => {
                let first = |p: &Pick| matches!(p, Pick::Target(_));
                self.panel.select(|p| *p == Pick::Backlinks);
                self.panel.select(first);
            }
            Place::Tab(Tab::Outline) => self.panel.selected = self.panel.current.unwrap_or(0),
            Place::Tab(_) => self.panel.selected = 0,
        }
    }

    /// Reads the rows again: called before they are drawn.
    pub(crate) fn fill_panel(&mut self) {
        let mut current = None;
        let items = match self.tabs.tab() {
            _ if !self.has_doc() => Vec::new(),
            Tab::Outline => {
                let mut items = self.outline();
                let caret = self.page.editor.selection().head.block;
                let section = containers::section_of(self.page.editor.doc(), caret);
                current = items
                    .iter()
                    .position(|i| matches!(i.pick, Pick::Heading(b) if Some(b) == section));
                if items.is_empty() {
                    items.push(Item::new(tr("No headings yet"), "", Pick::Nothing));
                }
                let links = self.backlinks();
                let mark = if self.tabs.backlinks { "▾" } else { "▸" };
                let title = format!("{mark} {} ({})", tr("Linked from"), links.len());
                items.push(Item::new("", "", Pick::Nothing));
                items.push(Item::new(title, "", Pick::Backlinks));
                if self.tabs.backlinks {
                    // The document first: a narrow row may have no room for more.
                    items.extend(links.into_iter().map(|i| {
                        let label = format!("{}: {}", i.detail, i.label);
                        let mut i = Item::new(label, "", i.pick);
                        i.indent = 2;
                        i
                    }));
                }
                items
            }
            Tab::Properties => self.properties(),
            Tab::Folder | Tab::Search => Vec::new(),
        };
        self.panel.items = items;
        self.panel.current = current;
        self.panel.move_by(0);
    }

    /// A key while the sidebar has the keyboard.
    pub(crate) fn tab_key(&mut self, k: &KeyEvent, act: Option<Act>, now: f64) {
        match k.code {
            KeyCode::Esc => self.side.focused = false,
            KeyCode::Tab => self.next_tab(1),
            KeyCode::BackTab => self.next_tab(TABS.len() - 1),
            _ if self.tabs.tab() == Tab::Folder => self.side_key(k, act, now),
            _ => self.panel_key(k, act, now),
        }
    }

    fn next_tab(&mut self, by: usize) {
        let at = TABS.iter().position(|t| *t == self.tabs.tab());
        let tab = TABS[(at.unwrap_or(0) + by) % TABS.len()];
        let focus = self.tabs.press(Place::Tab(tab), false);
        self.side_focus(focus);
    }

    fn panel_key(&mut self, k: &KeyEvent, act: Option<Act>, now: f64) {
        let alt = k.modifiers.contains(KeyModifiers::ALT);
        let current = self.panel.items.get(self.panel.selected);
        let current = current.map(|i| i.pick.clone());
        match k.code {
            KeyCode::Up | KeyCode::Down if alt => {
                if let Some(Pick::Heading(b)) = current {
                    let up = k.code == KeyCode::Up;
                    self.page.editor.move_section(Some(b), up, now);
                    self.page.after_edit();
                    self.fill_panel();
                    self.panel.select(|p| *p == Pick::Heading(b));
                }
            }
            KeyCode::Up if k.modifiers.is_empty() => self.panel.move_by(-1),
            KeyCode::Down if k.modifiers.is_empty() => self.panel.move_by(1),
            KeyCode::PageUp => self.panel.move_by(-10),
            KeyCode::PageDown => self.panel.move_by(10),
            KeyCode::Home => self.panel.move_by(isize::MIN),
            KeyCode::End => self.panel.move_by(isize::MAX),
            KeyCode::Enter | KeyCode::Char(' ') if k.modifiers.is_empty() => {
                self.take_row(now);
            }
            KeyCode::Delete => {
                if let Some(Pick::Property(key, _)) = current {
                    self.remove_property(&key, now);
                }
            }
            _ => {
                if let Some(act) = act {
                    self.run(act, now);
                }
            }
        }
    }

    fn take_row(&mut self, now: f64) {
        let Some(item) = self.panel.items.get(self.panel.selected) else {
            return;
        };
        let pick = item.pick.clone();
        self.take(pick, now);
    }

    /// Shows the properties again after a change, on the row of `key`.
    pub(crate) fn show_property(&mut self, key: &str) {
        let place = Place::Tab(Tab::Properties);
        let focus = self.tabs.press(place, false);
        self.side_focus(focus);
        self.panel
            .select(|p| matches!(p, Pick::Property(k, _) if k == key));
    }

    /// A click on the sidebar's first line, `x` columns from its left.
    pub(crate) fn press_tabs(&mut self, x: usize) {
        let hit = tab_columns().find(|(_, at, w)| (*at..at + w).contains(&x));
        if let Some((tab, ..)) = hit {
            let focus = self.tabs.click(tab);
            self.side_focus(focus);
        }
    }

    pub(crate) fn press_panel(&mut self, row: usize, now: f64) {
        let row = self.panel.top + row;
        if row < self.panel.items.len() {
            self.panel.selected = row;
            self.side.focused = true;
            self.take_row(now);
        }
    }

    /// The folder a search starts in: the library's row with the keyboard, if it is a folder.
    pub(crate) fn chosen_folder(&self) -> Option<PathBuf> {
        let row = self.side.current().filter(|e| e.is_dir);
        row.filter(|_| self.in_folder()).map(|e| e.path.clone())
    }
}

/// Where each tab's name is on the first line: its column and width.
pub fn tab_columns() -> impl Iterator<Item = (Tab, usize, usize)> {
    let mut x = 1;
    TABS.into_iter().map(move |t| {
        let w = ratatui::text::Span::raw(t.name()).width();
        let at = x;
        x += w + 1;
        (t, at, w)
    })
}

/// Whether the command goes to one of the tabs.
pub fn place_of(cmd: Command) -> Option<Place> {
    Place::of(cmd).filter(|p| TABS.contains(&p.tab()))
}
