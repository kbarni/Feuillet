//! Preferences, in the config folder (PRIVACY.md): settings, the library folders, recently opened
//! documents and favourites. A plain `key=value` text file, so it can be read and edited by hand.

use crate::moves::moved_path;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use feuillet_core::i18n::Language;
use feuillet_core::props::parse_goal;
use feuillet_core::typography::{Options, QuoteStyle};

const RECENT_MAX: usize = 20;
const LIBRARIES_MAX: usize = 10;

/// The colours of the app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    /// Light or dark, as the system is.
    #[default]
    System,
    Light,
    Dark,
    /// Warm, like old paper.
    Sepia,
    /// Light, in cool greys.
    Mist,
    /// Dark, in blues.
    Midnight,
    /// Dark, in browns.
    Cocoa,
}

impl Theme {
    pub const ALL: [Theme; 7] = [
        Theme::System,
        Theme::Light,
        Theme::Dark,
        Theme::Sepia,
        Theme::Mist,
        Theme::Midnight,
        Theme::Cocoa,
    ];

    /// Its name in the file.
    pub fn key(self) -> &'static str {
        match self {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
            Theme::Sepia => "sepia",
            Theme::Mist => "mist",
            Theme::Midnight => "midnight",
            Theme::Cocoa => "cocoa",
        }
    }
}

/// The size the document is shown in, in percent of its normal one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zoom(u16);

impl Default for Zoom {
    fn default() -> Self {
        Self(100)
    }
}

impl Zoom {
    const STEPS: [u16; 13] = [50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300];

    /// The zoom of this many percent, or the nearest there is.
    pub fn new(percent: u16) -> Self {
        Self(percent.clamp(Self::STEPS[0], Self::STEPS[Self::STEPS.len() - 1]))
    }

    pub fn percent(self) -> u16 {
        self.0
    }

    /// The next step up; the largest stays as it is.
    pub fn larger(self) -> Self {
        let next = Self::STEPS.into_iter().find(|s| *s > self.0);
        next.map_or(self, Self)
    }

    /// The next step down; the smallest stays as it is.
    pub fn smaller(self) -> Self {
        let next = Self::STEPS.into_iter().rev().find(|s| *s < self.0);
        next.map_or(self, Self)
    }
}

/// The typography rules that are on by default, by their names in the file, where those turned off are listed.
fn typography_rules(o: &mut Options) -> [(&'static str, &mut bool); 5] {
    [
        ("quotes", &mut o.quotes),
        ("spaces", &mut o.spaces),
        ("apostrophes", &mut o.apostrophes),
        ("ellipsis", &mut o.ellipsis),
        ("dashes", &mut o.dashes),
    ]
}

/// The writing assistant's server. Its key is not here: it is in the system's keyring.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Assistant {
    /// Empty when no server is set up: the assistant is off.
    pub address: String,
    pub model: String,
    /// The server the user agreed to send whole documents to.
    pub whole_documents: String,
    /// The model reasons as much as it does by default, instead of what each task needs.
    pub model_reasoning: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prefs {
    pub theme: Theme,
    /// The language of the interface; `None` is the system's.
    pub interface: Option<Language>,
    /// The system's fonts instead of Feuillet's own.
    pub system_fonts: bool,
    /// Only the block being written stands out.
    pub focus_mode: bool,
    /// The line being written stays in the middle of the page.
    pub typewriter: bool,
    pub zoom: Zoom,
    /// The words to write each day, if there is a goal.
    pub daily_goal: Option<usize>,
    /// Spelling isn't checked.
    pub spelling_off: bool,
    /// Grammar isn't checked.
    pub grammar_off: bool,
    /// In the terminal, pictures have no frame in their place.
    pub frames_off: bool,
    /// The language of documents that don't say theirs (`fr`, `en_US`); `None` is the system's.
    pub language: Option<String>,
    /// What typing changes.
    pub typography: Options,
    pub assistant: Assistant,
    /// New versions aren't looked for when the app starts.
    pub updates_off: bool,
    pub library: Option<PathBuf>,
    /// Recently opened documents, most recent first.
    pub recent: Vec<PathBuf>,
    /// In the order they were added.
    pub favourites: Vec<PathBuf>,
    /// The library folders used before, most recent first; the present one is among them.
    pub libraries: Vec<PathBuf>,
}

impl Prefs {
    /// Where preferences are kept: `prefs.txt` in the config folder.
    pub fn default_path() -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", "Feuillet").map(|d| d.config_dir().join("prefs.txt"))
    }

    /// Reads preferences; a missing or unreadable file gives the defaults.
    pub fn load(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        let mut p = Self::default();
        for line in text.lines() {
            match line.split_once('=') {
                Some(("theme", v)) => {
                    let named = Theme::ALL.into_iter().find(|t| t.key() == v.trim());
                    p.theme = named.unwrap_or_default();
                }
                Some(("interface-language", v)) => p.interface = Language::from_tag(v),
                Some(("fonts", v)) => p.system_fonts = v.trim() == "system",
                Some(("focus-mode", v)) => p.focus_mode = v.trim() == "on",
                Some(("typewriter", v)) => p.typewriter = v.trim() == "on",
                Some(("zoom", v)) => p.zoom = v.trim().parse().map(Zoom::new).unwrap_or_default(),
                Some(("daily-goal", v)) => p.daily_goal = parse_goal(v),
                Some(("spelling", v)) => p.spelling_off = v.trim() == "off",
                Some(("grammar", v)) => p.grammar_off = v.trim() == "off",
                Some(("updates", v)) => p.updates_off = v.trim() == "off",
                Some(("picture-frames", v)) => p.frames_off = v.trim() == "off",
                Some(("typography-off", v)) => {
                    for (name, on) in typography_rules(&mut p.typography) {
                        *on = !v.split(',').any(|w| w.trim() == name);
                    }
                }
                Some(("quote-style", v)) => {
                    let mut all = QuoteStyle::ALL.into_iter();
                    p.typography.style = all.find(|s| s.key() == v.trim());
                }
                Some(("arrows", v)) => p.typography.arrows = v.trim() == "on",
                Some(("assistant-server", v)) => p.assistant.address = v.trim().to_owned(),
                Some(("assistant-model", v)) => p.assistant.model = v.trim().to_owned(),
                Some(("assistant-reasoning", v)) => {
                    p.assistant.model_reasoning = v.trim() == "model";
                }
                Some(("assistant-whole-documents", v)) => {
                    p.assistant.whole_documents = v.trim().to_owned();
                }
                Some(("language", v)) if !v.trim().is_empty() => {
                    p.language = Some(v.trim().to_owned());
                }
                Some(("library", v)) if !v.is_empty() => p.library = Some(PathBuf::from(v)),
                Some(("recent", v)) if !v.is_empty() && p.recent.len() < RECENT_MAX => {
                    p.recent.push(PathBuf::from(v));
                }
                Some(("favourite", v)) if !v.is_empty() => p.favourites.push(PathBuf::from(v)),
                Some(("used-library", v)) if !v.is_empty() && p.libraries.len() < LIBRARIES_MAX => {
                    p.libraries.push(PathBuf::from(v));
                }
                _ => {}
            }
        }
        p
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut text = String::from("# Feuillet preferences\n");
        if self.theme != Theme::default() {
            text.push_str(&format!("theme={}\n", self.theme.key()));
        }
        if let Some(l) = self.interface {
            text.push_str(&format!("interface-language={}\n", l.code()));
        }
        if self.system_fonts {
            text.push_str("fonts=system\n");
        }
        for (key, on) in [
            ("focus-mode", self.focus_mode),
            ("typewriter", self.typewriter),
        ] {
            if on {
                text.push_str(&format!("{key}=on\n"));
            }
        }
        if self.zoom != Zoom::default() {
            text.push_str(&format!("zoom={}\n", self.zoom.percent()));
        }
        if let Some(n) = self.daily_goal {
            text.push_str(&format!("daily-goal={n}\n"));
        }
        if self.spelling_off {
            text.push_str("spelling=off\n");
        }
        if self.grammar_off {
            text.push_str("grammar=off\n");
        }
        if self.updates_off {
            text.push_str("updates=off\n");
        }
        if self.frames_off {
            text.push_str("picture-frames=off\n");
        }
        if let Some(l) = self.language.as_ref().filter(|l| !l.contains(['\n', '\r'])) {
            text.push_str(&format!("language={l}\n"));
        }
        let mut typography = self.typography;
        let off: Vec<&str> = typography_rules(&mut typography)
            .into_iter()
            .filter(|(_, on)| !**on)
            .map(|(name, _)| name)
            .collect();
        if !off.is_empty() {
            text.push_str(&format!("typography-off={}\n", off.join(",")));
        }
        if let Some(style) = self.typography.style {
            text.push_str(&format!("quote-style={}\n", style.key()));
        }
        if self.typography.arrows {
            text.push_str("arrows=on\n");
        }
        if self.assistant.model_reasoning {
            text.push_str("assistant-reasoning=model\n");
        }
        for (key, v) in [
            ("assistant-server", &self.assistant.address),
            ("assistant-model", &self.assistant.model),
            ("assistant-whole-documents", &self.assistant.whole_documents),
        ] {
            if !v.is_empty() && !v.contains(['\n', '\r']) {
                text.push_str(&format!("{key}={v}\n"));
            }
        }
        let mut line = |key: &str, p: &Path| {
            let v = p.to_string_lossy();
            // A path with a line break can't be written in this format; it is left out.
            if !v.contains(['\n', '\r']) {
                text.push_str(&format!("{key}={v}\n"));
            }
        };
        if let Some(l) = &self.library {
            line("library", l);
        }
        for r in &self.recent {
            line("recent", r);
        }
        for f in &self.favourites {
            line("favourite", f);
        }
        for l in &self.libraries {
            line("used-library", l);
        }
        crate::save::write_atomic(path, text.as_bytes())
    }

    /// Records that a document was opened.
    pub fn opened(&mut self, doc: &Path) {
        self.recent.retain(|p| p != doc);
        self.recent.insert(0, doc.to_path_buf());
        self.recent.truncate(RECENT_MAX);
    }

    /// Makes `root` the library.
    pub fn use_library(&mut self, root: &Path) {
        self.library = Some(root.to_path_buf());
        self.libraries.retain(|p| p != root);
        self.libraries.insert(0, root.to_path_buf());
        self.libraries.truncate(LIBRARIES_MAX);
    }

    /// Adds a document to the favourites, or takes it out.
    pub fn toggle_favourite(&mut self, doc: &Path) {
        if self.favourites.iter().any(|p| p == doc) {
            self.favourites.retain(|p| p != doc);
        } else {
            self.favourites.push(doc.to_path_buf());
        }
    }

    /// A document, or a folder with all it holds, has another path, or (`None`) is gone.
    pub fn moved(&mut self, old: &Path, new: Option<&Path>) {
        for list in [&mut self.recent, &mut self.favourites] {
            match new {
                Some(n) => {
                    list.retain(|p| !p.starts_with(n) || p.starts_with(old));
                    for p in list.iter_mut() {
                        *p = moved_path(p, old, n);
                    }
                }
                None => list.retain(|p| !p.starts_with(old)),
            }
        }
    }
}
