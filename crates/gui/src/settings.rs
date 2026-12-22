//! The settings window (`Ctrl+,`): a list of sections, and the settings of the chosen one. A change applies
//! at once and is kept in the preferences; there is nothing to confirm. Escape closes the window.
//!
//! To add a section: a [`Section`], its name, and what it shows in [`Settings::show`].

use egui::{Align2, Context, Id, Role, Ui, Vec2, WidgetInfo};
use feuillet_store::Theme;

use crate::app::App;
use crate::commands::Command;
use crate::i18n::tr;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Section {
    #[default]
    Interface,
}

impl Section {
    const ALL: [Section; 1] = [Section::Interface];

    fn name(self) -> &'static str {
        match self {
            Section::Interface => tr("Interface"),
        }
    }
}

/// The settings a user can change here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Values {
    pub theme: Theme,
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

    /// Shows the window when open, and changes `values` as the user does.
    fn show(&mut self, ctx: &Context, values: &mut Values) {
        let mut open = self.open;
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
                        }
                    });
                });
            });
        self.open = open;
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

impl App {
    /// The settings window, and what changes there.
    pub(crate) fn show_settings(&mut self, ui: &Ui) {
        if !self.settings.is_open() {
            return;
        }
        let mut values = self.values;
        self.settings.show(ui.ctx(), &mut values);
        if values != self.values {
            self.values = values;
            self.change_prefs(|p| p.theme = values.theme);
            self.apply_theme(ui.ctx());
        }
        if !self.settings.is_open() {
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
