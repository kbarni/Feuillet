//! The settings window (`Ctrl+,`): a list of sections, and the settings of the chosen one. A change applies
//! at once and is kept in the preferences; there is nothing to confirm. Escape closes the window.
//!
//! To add a section: a [`Section`], its name, and what it shows in [`Settings::show`].

use egui::{Align2, Context, Id, Role, Ui, Vec2, WidgetInfo};
use feuillet_core::typography::Options;
use feuillet_store::{Prefs, Theme};

use crate::app::App;
use crate::commands::Command;
use crate::i18n::tr;
use crate::spelling::{HELP, Spelling};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Section {
    #[default]
    Interface,
    Spelling,
    Typography,
}

impl Section {
    const ALL: [Section; 3] = [Section::Interface, Section::Spelling, Section::Typography];

    fn name(self) -> &'static str {
        match self {
            Section::Interface => tr("Interface"),
            Section::Spelling => tr("Spelling"),
            Section::Typography => tr("Typography"),
        }
    }
}

/// The settings a user can change here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Values {
    pub theme: Theme,
    pub spelling_off: bool,
    /// The language of documents that don't say theirs; `None` is the system's.
    pub language: Option<String>,
    pub typography: Options,
}

impl From<&Prefs> for Values {
    fn from(p: &Prefs) -> Self {
        Self {
            theme: p.theme,
            spelling_off: p.spelling_off,
            language: p.language.clone(),
            typography: p.typography,
        }
    }
}

#[derive(Debug, Default)]
pub struct Settings {
    open: bool,
    section: Section,
    /// The window was just opened: its first control takes the keyboard focus.
    focus_pending: bool,
}

impl Settings {
    pub fn open(&mut self) {
        self.open = true;
        self.focus_pending = true;
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Shows the window when open, and changes `values` as the user does. Returns a word to take out of the
    /// user's dictionary.
    fn show(&mut self, ctx: &Context, values: &mut Values, spelling: &Spelling) -> Option<String> {
        let mut open = self.open;
        let mut removed = None;
        egui::Window::new(tr("Settings"))
            .id(Id::unique("feuillet-settings"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_size(Vec2::new(520.0, 320.0))
            .pivot(Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(130.0);
                        for s in Section::ALL {
                            ui.selectable_value(&mut self.section, s, s.name());
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.set_min_size(Vec2::new(340.0, 260.0));
                        let focus = std::mem::take(&mut self.focus_pending);
                        match self.section {
                            Section::Interface => interface(ui, values, focus),
                            Section::Spelling => removed = spelling_section(ui, values, spelling),
                            Section::Typography => typography(ui, &mut values.typography),
                        }
                    });
                });
            });
        self.open = open;
        removed
    }
}

/// How the app looks.
fn interface(ui: &mut Ui, values: &mut Values, focus: bool) {
    ui.strong(tr("Theme"));
    for (theme, name) in [
        (Theme::System, tr("Same as the system")),
        (Theme::Light, tr("Light")),
        (Theme::Dark, tr("Dark")),
    ] {
        let r = ui.radio_value(&mut values.theme, theme, name);
        if focus && values.theme == theme {
            r.request_focus();
        }
    }
}

/// What typing French changes.
fn typography(ui: &mut Ui, o: &mut Options) {
    ui.strong(tr("While typing in French"));
    for (on, name) in [
        (&mut o.quotes, tr("Quotes: \"mot\" becomes « mot »")),
        (
            &mut o.spaces,
            tr("No-break spaces before : ; ! ? and inside « »"),
        ),
        (
            &mut o.apostrophes,
            tr("Apostrophes: l'arbre becomes l’arbre"),
        ),
        (&mut o.ellipsis, tr("Three dots become …")),
        (&mut o.dashes, tr("Dashes: -- becomes –, --- becomes —")),
    ] {
        ui.checkbox(on, name);
    }
    ui.add_space(8.0);
    ui.label(egui::RichText::new(tr(TYPOGRAPHY_HELP)).small());
}

const TYPOGRAPHY_HELP: &str = "This applies to documents in French: those with the property lang: fr, and \
those without a language when the one chosen under Spelling is French. Undo right after a change gives back \
what you typed. Code, formulas and links are left alone.";

/// Whether spelling is checked, in which language, and the user's own words. Returns the word to take out.
fn spelling_section(ui: &mut Ui, values: &mut Values, spelling: &Spelling) -> Option<String> {
    let mut on = !values.spelling_off;
    ui.checkbox(&mut on, tr("Check spelling"));
    values.spelling_off = !on;
    ui.add_space(8.0);
    ui.strong(tr("Language of documents that don't say theirs"));
    let system = match &spelling.system {
        Some(l) => format!("{} ({l})", tr("Same as the system")),
        None => tr("Same as the system").to_owned(),
    };
    let installed = spelling.installed.as_deref().unwrap_or_default();
    egui::ScrollArea::vertical()
        .id_salt("languages")
        .max_height(110.0)
        .show(ui, |ui| {
            ui.radio_value(&mut values.language, None, system);
            for name in installed {
                ui.radio_value(&mut values.language, Some(name.clone()), name);
            }
        });
    ui.label(egui::RichText::new(tr(HELP)).small());
    ui.add_space(8.0);
    ui.strong(tr("Words you added"));
    if spelling.words.is_empty() {
        ui.label(egui::RichText::new(tr("None yet.")).weak());
    }
    let mut removed = None;
    egui::ScrollArea::vertical()
        .id_salt("words")
        .max_height(110.0)
        .show(ui, |ui| {
            for word in &spelling.words {
                ui.horizontal(|ui| {
                    let r = ui.button(tr("Remove"));
                    r.widget_info(|| {
                        WidgetInfo::labeled(Role::Button, true, format!("{} {word}", tr("Remove")))
                    });
                    if r.clicked() {
                        removed = Some(word.clone());
                    }
                    ui.label(word);
                });
            }
        });
    removed
}

impl App {
    /// The settings window, and what changes there.
    pub(crate) fn show_settings(&mut self, ui: &Ui) {
        if !self.settings.is_open() {
            return;
        }
        if self.spelling.installed.is_none() {
            self.list_dictionaries();
        }
        let mut values = self.values.clone();
        let removed = self.settings.show(ui.ctx(), &mut values, &self.spelling);
        if let Some(word) = removed {
            self.change_words(&word, false);
        }
        if values != self.values {
            self.values = values.clone();
            self.change_prefs(|p| {
                p.theme = values.theme;
                p.spelling_off = values.spelling_off;
                p.language = values.language;
                p.typography = values.typography;
            });
            self.apply_theme(ui.ctx());
        }
        if !self.settings.is_open() {
            // Listed again next time: one may have been installed.
            self.spelling.installed = None;
            self.view.focus();
        }
    }

    /// Makes the window use the chosen theme.
    pub fn apply_theme(&self, ctx: &Context) {
        ctx.set_theme(match self.values.theme {
            Theme::System => egui::ThemePreference::System,
            Theme::Light => egui::ThemePreference::Light,
            Theme::Dark => egui::ThemePreference::Dark,
        });
        ctx.request_repaint();
    }

    /// The button that opens the settings, at the right of the status bar.
    pub(crate) fn settings_button(&mut self, ui: &mut Ui) {
        let cmd = Command::Settings;
        let keys = cmd.shortcut_text(ui.ctx()).unwrap_or_default();
        let r = ui
            .add(egui::Button::new(tr("Settings")).frame(false))
            .on_hover_text(format!("{} ({keys})", cmd.name()));
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, cmd.name()));
        if r.clicked() {
            self.settings.open();
        }
    }
}
