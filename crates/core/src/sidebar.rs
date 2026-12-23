//! The sidebar's state: which tab it shows and whether it is open, with the rules for what a shortcut or a
//! click does. Every front end follows the same ones; each draws its own panels.

use crate::i18n::tr;
use crate::keymap::Command;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tab {
    #[default]
    Folder,
    Outline,
    Search,
    Properties,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Folder, Tab::Outline, Tab::Search, Tab::Properties];

    pub fn name(self) -> &'static str {
        match self {
            Tab::Folder => tr("Folder"),
            Tab::Outline => tr("Outline"),
            Tab::Search => tr("Search"),
            Tab::Properties => tr("Properties"),
        }
    }

    /// The command that goes to it.
    pub fn command(self) -> Command {
        match self {
            Tab::Folder => Command::FocusLibrary,
            Tab::Outline => Command::ToggleOutline,
            Tab::Search => Command::SearchLibrary,
            Tab::Properties => Command::ToggleProperties,
        }
    }

    /// Its name where the state is kept.
    pub fn key(self) -> &'static str {
        match self {
            Tab::Folder => "folder",
            Tab::Outline => "outline",
            Tab::Search => "search",
            Tab::Properties => "properties",
        }
    }
}

/// Where a command of the sidebar leads: a tab, or the links below the outline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Tab(Tab),
    Backlinks,
}

impl Place {
    pub fn tab(self) -> Tab {
        match self {
            Place::Tab(t) => t,
            Place::Backlinks => Tab::Outline,
        }
    }

    pub fn of(cmd: Command) -> Option<Place> {
        if cmd == Command::ToggleBacklinks {
            return Some(Place::Backlinks);
        }
        let tab = Tab::ALL.into_iter().find(|t| t.command() == cmd)?;
        Some(Place::Tab(tab))
    }
}

/// Where the keyboard goes after a command or a click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Sidebar(Place),
    Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sidebar {
    pub open: bool,
    /// Where the last command led.
    place: Place,
    /// The links to the document are unfolded below its outline.
    pub backlinks: bool,
}

impl Default for Sidebar {
    fn default() -> Self {
        Self::new(Tab::Folder, false)
    }
}

impl Sidebar {
    pub fn new(tab: Tab, open: bool) -> Self {
        Self {
            open,
            place: Place::Tab(tab),
            backlinks: false,
        }
    }

    pub fn tab(&self) -> Tab {
        self.place.tab()
    }

    /// Whether this tab is on screen.
    pub fn shows(&self, tab: Tab) -> bool {
        self.open && self.tab() == tab
    }

    /// A shortcut that goes to `place`. `focused`: the keyboard is in the sidebar; pressed there again, the
    /// shortcut closes the sidebar.
    pub fn press(&mut self, place: Place, focused: bool) -> Focus {
        if self.open && focused && self.place == place {
            self.open = false;
            return Focus::Text;
        }
        self.open = true;
        self.place = place;
        self.backlinks |= place == Place::Backlinks;
        Focus::Sidebar(place)
    }

    /// A click on a tab: the one on screen closes.
    pub fn click(&mut self, tab: Tab) -> Focus {
        if self.shows(tab) {
            self.open = false;
            return Focus::Text;
        }
        self.press(Place::Tab(tab), false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_goes_to_its_panel_then_closes_it() {
        let outline = Place::Tab(Tab::Outline);
        let mut s = Sidebar::default();
        assert_eq!(s.press(outline, false), Focus::Sidebar(outline));
        // Typing in the text, the shortcut comes back to the panel instead of closing it.
        assert_eq!(s.press(outline, false), Focus::Sidebar(outline));
        assert!(s.open);
        // The links share the outline's tab, and are another place in it.
        let links = Focus::Sidebar(Place::Backlinks);
        assert_eq!(s.press(Place::Backlinks, true), links);
        assert!(s.shows(Tab::Outline) && s.backlinks);
        assert_eq!(s.press(Place::Backlinks, true), Focus::Text);
        assert!(!s.open);
    }

    #[test]
    fn a_click_on_the_open_tab_closes_it_whatever_has_the_focus() {
        let mut s = Sidebar::default();
        s.press(Place::Backlinks, false);
        s.click(Tab::Search);
        assert!(s.shows(Tab::Search));
        assert_eq!(s.click(Tab::Search), Focus::Text);
        assert!(!s.open);
        // It opens again on the same tab.
        s.click(Tab::Search);
        assert!(s.shows(Tab::Search));
    }
}
