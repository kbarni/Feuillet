//! The state of the window or of the terminal version, in the cache folder (PRIVACY.md): what can be lost
//! without harm. Like the
//! preferences, a `key=value` text file.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use feuillet_core::sidebar::{Sidebar, Tab};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UiState {
    pub sidebar: Sidebar,
    /// The sidebar's width in points, once the user changed it.
    pub width: Option<u16>,
}

impl UiState {
    /// Where it is kept: `file` in the cache folder, one for each front end.
    pub fn default_path(file: &str) -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", "Feuillet").map(|d| d.cache_dir().join(file))
    }

    /// Reads the state; `None` without a file that can be read.
    pub fn load(path: &Path) -> Option<Self> {
        let text = fs::read_to_string(path).ok()?;
        let value = |key: &str| {
            text.lines()
                .filter_map(|l| l.split_once('='))
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.trim())
        };
        let tab = value("sidebar-tab").and_then(|v| Tab::ALL.into_iter().find(|t| t.key() == v));
        let open = value("sidebar") != Some("closed");
        let mut sidebar = Sidebar::new(tab.unwrap_or_default(), open);
        sidebar.backlinks = value("backlinks") == Some("open");
        Some(Self {
            sidebar,
            width: value("sidebar-width").and_then(|v| v.parse().ok()),
        })
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let state = |open| if open { "open" } else { "closed" };
        let mut text = format!(
            "sidebar={}\nsidebar-tab={}\nbacklinks={}\n",
            state(self.sidebar.open),
            self.sidebar.tab().key(),
            state(self.sidebar.backlinks),
        );
        if let Some(w) = self.width {
            text.push_str(&format!("sidebar-width={w}\n"));
        }
        crate::save::write_atomic(path, text.as_bytes())
    }
}
