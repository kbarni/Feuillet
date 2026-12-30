//! The settings window (`Ctrl+,`): a list of sections, and the settings of the chosen one. A change applies
//! at once and is kept in the preferences; there is nothing to confirm. Escape closes the window.
//!
//! To add a section: a [`Section`], its name, and what it shows in [`Settings::show`].

use egui::{
    Align2, Context, CornerRadius, Id, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
};
use feuillet_core::typography::{Options, QuoteStyle};
use feuillet_store::{Prefs, Theme, Zoom, prefs};

use crate::app::App;
use crate::assistant::Assistant;
use crate::commands::{Command, EguiCommand as _};
use crate::i18n::{self, mark, tr};
use crate::spelling::{HELP, Spelling};
use crate::theme::{self, Colours};
use feuillet_core::i18n::Language;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Section {
    #[default]
    Interface,
    Page,
    Spelling,
    Typography,
    Assistant,
}

impl Section {
    const ALL: [Section; 5] = [
        Section::Interface,
        Section::Page,
        Section::Spelling,
        Section::Typography,
        Section::Assistant,
    ];

    fn name(self) -> &'static str {
        match self {
            Section::Interface => tr("Interface"),
            Section::Page => tr("Page"),
            Section::Spelling => tr("Spelling"),
            Section::Typography => tr("Typography"),
            Section::Assistant => tr("Writing assistant"),
        }
    }
}

/// The settings a user can change here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Values {
    pub theme: Theme,
    /// The language of the interface; `None` is the system's.
    pub interface: Option<Language>,
    pub system_fonts: bool,
    pub focus_mode: bool,
    pub typewriter: bool,
    /// Not in the window: it has its own commands.
    pub zoom: Zoom,
    /// The words to write each day.
    pub daily_goal: Option<usize>,
    pub spelling_off: bool,
    pub grammar_off: bool,
    /// The language of documents that don't say theirs; `None` is the system's.
    pub language: Option<String>,
    pub typography: Options,
    pub assistant: prefs::Assistant,
    pub updates_off: bool,
}

impl From<&Prefs> for Values {
    fn from(p: &Prefs) -> Self {
        Self {
            theme: p.theme,
            interface: p.interface,
            system_fonts: p.system_fonts,
            focus_mode: p.focus_mode,
            typewriter: p.typewriter,
            zoom: p.zoom,
            daily_goal: p.daily_goal,
            spelling_off: p.spelling_off,
            grammar_off: p.grammar_off,
            language: p.language.clone(),
            typography: p.typography,
            assistant: p.assistant.clone(),
            updates_off: p.updates_off,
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

    /// Opens the window on the writing assistant's server.
    pub(crate) fn open_assistant(&mut self) {
        self.section = Section::Assistant;
        self.open();
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Shows the window when open, and changes `values` as the user does. Returns a word to take out of the
    /// user's dictionary.
    fn show(
        &mut self,
        ctx: &Context,
        values: &mut Values,
        spelling: &Spelling,
        assistant: &mut Assistant,
    ) -> Option<String> {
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
                        theme::outline_choices(ui);
                        let focus = std::mem::take(&mut self.focus_pending);
                        match self.section {
                            Section::Interface => interface(ui, values, focus),
                            Section::Page => page(ui, values, focus),
                            Section::Spelling => removed = spelling_section(ui, values, spelling),
                            Section::Typography => typography(ui, &mut values.typography),
                            Section::Assistant => {
                                assistant.settings(ui, &mut values.assistant, focus);
                            }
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
    ui.add_space(4.0);
    for theme in Theme::ALL {
        let name = match theme {
            Theme::System => tr("Same as the system"),
            Theme::Light => tr("Light"),
            Theme::Dark => tr("Dark"),
            Theme::Sepia => tr("Sepia"),
            Theme::Mist => tr("Mist"),
            Theme::Midnight => tr("Midnight"),
            Theme::Cocoa => tr("Cocoa"),
        };
        ui.horizontal(|ui| {
            sample(
                ui,
                &Colours::of(theme, ui.ctx().system_theme().unwrap_or(ui.ctx().theme())),
            );
            let r = ui.radio_value(&mut values.theme, theme, name);
            if focus && values.theme == theme {
                r.request_focus();
            }
        });
    }
    ui.add_space(8.0);
    ui.strong(tr("Fonts"));
    let own = tr("Feuillet's: Inter, and Source Serif for the page");
    ui.radio_value(&mut values.system_fonts, false, own);
    ui.radio_value(&mut values.system_fonts, true, tr("The system's"));
    ui.add_space(8.0);
    let title = ui.strong(tr("Language of the interface"));
    let shown = |l: Option<Language>| l.map_or(tr("Same as the system"), Language::name);
    egui::ComboBox::from_id_salt("interface-language")
        .selected_text(shown(values.interface))
        .width(200.0)
        .height(300.0)
        .show_ui(ui, |ui| {
            for l in std::iter::once(None).chain(Language::ALL.map(Some)) {
                ui.selectable_value(&mut values.interface, l, shown(l));
            }
        })
        .response
        .labelled_by(title.id);
    ui.add_space(8.0);
    ui.strong(tr("Updates"));
    let mut on = !values.updates_off;
    ui.checkbox(&mut on, tr("Check for updates at startup"));
    values.updates_off = !on;
    let help = tr(
        "Asks GitHub which version is the newest. Nothing about you or your documents is sent, and nothing is installed.",
    );
    ui.label(egui::RichText::new(help).small());
}

/// How the page behaves while writing.
fn page(ui: &mut Ui, values: &mut Values, focus: bool) {
    ui.strong(tr("While writing"));
    for (i, (on, cmd, help)) in [
        (
            &mut values.focus_mode,
            Command::FocusMode,
            tr("The other blocks are drawn in a quieter colour."),
        ),
        (
            &mut values.typewriter,
            Command::TypewriterMode,
            tr("The page scrolls under the line as you write. A click doesn't move it."),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let r = ui.checkbox(on, cmd.name());
        if focus && i == 0 {
            r.request_focus();
        }
        let keys = cmd.shortcut_text(ui.ctx()).unwrap_or_default();
        ui.label(egui::RichText::new(format!("{help} ({keys})")).small());
        ui.add_space(8.0);
    }
    let mut words = values.daily_goal.unwrap_or(0);
    ui.horizontal(|ui| {
        let label = ui.label(tr("Words to write each day"));
        let field = egui::DragValue::new(&mut words)
            .speed(10)
            .range(0..=100_000);
        ui.add(field.update_while_editing(false))
            .labelled_by(label.id);
    });
    values.daily_goal = Some(words).filter(|n| *n > 0);
    let help = tr("The words you add, less those you delete, in all your documents. 0: no goal.");
    ui.label(egui::RichText::new(help).small());
}

/// A small page in a theme's colours, with a heading, a link and lines of text.
fn sample(ui: &mut Ui, p: &Colours) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(46.0, 30.0), Sense::hover());
    let painter = ui.painter();
    painter.rect(
        rect,
        4.0,
        p.page,
        Stroke::new(1.0, ui.visuals().weak_text_color()),
        StrokeKind::Inside,
    );
    let side = rect.shrink(1.0).with_max_x(rect.left() + 12.0);
    painter.rect_filled(
        side,
        CornerRadius {
            nw: 3,
            sw: 3,
            ne: 0,
            se: 0,
        },
        p.panel,
    );
    let line = |y: f32, width: f32, thick: f32, color| {
        let x = rect.left() + 17.0;
        painter.hline(x..=x + width, rect.top() + y, Stroke::new(thick, color));
    };
    line(8.0, 14.0, 3.0, p.text);
    line(15.0, 23.0, 1.5, p.muted);
    line(20.0, 10.0, 1.5, p.accent);
    line(25.0, 19.0, 1.5, p.muted);
}

/// What typing changes.
fn typography(ui: &mut Ui, o: &mut Options) {
    ui.strong(tr("While typing"));
    ui.checkbox(&mut o.quotes, tr("Quotes: \"word\" becomes “word”"));
    ui.add_enabled_ui(o.quotes, |ui| {
        ui.horizontal(|ui| {
            let label = ui.label(tr("Style of the quotes"));
            let shown = |s: Option<QuoteStyle>| {
                s.map_or_else(
                    || tr("That of the document's language").to_owned(),
                    QuoteStyle::sample,
                )
            };
            egui::ComboBox::from_id_salt("quote-style")
                .selected_text(shown(o.style))
                .width(240.0)
                .height(320.0)
                .show_ui(ui, |ui| {
                    for s in std::iter::once(None).chain(QuoteStyle::ALL.map(Some)) {
                        ui.selectable_value(&mut o.style, s, shown(s));
                    }
                })
                .response
                .labelled_by(label.id);
        });
    });
    ui.checkbox(&mut o.apostrophes, tr("Apostrophes: it's becomes it’s"));
    ui.checkbox(
        &mut o.arrows,
        tr("Arrows: ->, <-, <->, => and <=> become →, ←, ↔, ⇒ and ⇔"),
    );
    ui.add_space(8.0);
    ui.strong(tr("While typing in French"));
    for (on, name) in [
        (
            &mut o.spaces,
            tr("No-break spaces before : ; ! ? and inside « »"),
        ),
        (&mut o.ellipsis, tr("Three dots become …")),
        (&mut o.dashes, tr("Dashes: -- becomes –, --- becomes —")),
    ] {
        ui.checkbox(on, name);
    }
    ui.add_space(8.0);
    ui.label(egui::RichText::new(tr(TYPOGRAPHY_HELP)).small());
}

const TYPOGRAPHY_HELP: &str = mark(
    "The language of a document is its property lang, such as lang: fr, or else the one \
chosen under Spelling. Undo right after a change gives back what you typed. Code, formulas and links are left alone.",
);

/// Whether spelling and grammar are checked, in which language, and the user's own words. Returns the word to take out.
fn spelling_section(ui: &mut Ui, values: &mut Values, spelling: &Spelling) -> Option<String> {
    let mut on = !values.spelling_off;
    ui.checkbox(&mut on, tr("Check spelling"));
    values.spelling_off = !on;
    let mut on = !values.grammar_off;
    ui.checkbox(&mut on, tr("Check grammar, in documents in English"));
    values.grammar_off = !on;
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
            // Closed with Escape: what was typed counts.
            let mut server = self.values.assistant.clone();
            self.assistant.settings_closed(&mut server);
            self.keep_server(server);
            return;
        }
        if self.spelling.installed.is_none() {
            self.list_dictionaries();
        }
        let mut values = self.values.clone();
        let removed =
            self.settings
                .show(ui.ctx(), &mut values, &self.spelling, &mut self.assistant);
        self.keep_server(std::mem::take(&mut values.assistant));
        values.assistant.clone_from(&self.values.assistant);
        if let Some(word) = removed {
            self.change_words(&word, false);
        }
        if values != self.values {
            let fonts = values.system_fonts != self.values.system_fonts;
            self.values = values.clone();
            self.apply_language();
            if fonts {
                self.apply_fonts(ui.ctx());
            }
            self.change_prefs(|p| {
                p.theme = values.theme;
                p.interface = values.interface;
                p.system_fonts = values.system_fonts;
                p.focus_mode = values.focus_mode;
                p.typewriter = values.typewriter;
                p.daily_goal = values.daily_goal;
                p.spelling_off = values.spelling_off;
                p.grammar_off = values.grammar_off;
                p.language = values.language;
                p.typography = values.typography;
                p.updates_off = values.updates_off;
            });
            self.apply_theme(ui.ctx());
        }
        if !self.settings.is_open() {
            // Listed again next time: one may have been installed.
            self.spelling.installed = None;
            self.view.focus();
        }
    }

    /// Turns a way of showing the page on or off, and keeps it.
    pub(crate) fn toggle_page_mode(&mut self, cmd: Command) {
        let mode = match cmd {
            Command::FocusMode => &mut self.values.focus_mode,
            Command::TypewriterMode => &mut self.values.typewriter,
            _ => return,
        };
        *mode = !*mode;
        let (focus_mode, typewriter) = (self.values.focus_mode, self.values.typewriter);
        self.change_prefs(|p| (p.focus_mode, p.typewriter) = (focus_mode, typewriter));
        self.show_the_page();
        self.view.show_caret();
        // From the palette or the sidebar, the text takes the keyboard back; a window still open keeps it.
        if !self.settings.is_open() && !self.palette_is_open() {
            self.view.focus();
        }
    }

    /// Shows the document larger, smaller or in its normal size, and keeps it.
    pub(crate) fn change_zoom(&mut self, ctx: &Context, cmd: Command) {
        let zoom = match cmd {
            Command::ZoomIn => self.values.zoom.larger(),
            Command::ZoomOut => self.values.zoom.smaller(),
            _ => Zoom::default(),
        };
        if zoom != self.values.zoom {
            self.values.zoom = zoom;
            self.change_prefs(|p| p.zoom = zoom);
            ctx.request_repaint();
        }
    }

    /// The zoom, in the status bar: a button back to the normal size.
    pub(crate) fn zoom_button(&mut self, ui: &mut Ui) {
        let cmd = Command::ZoomReset;
        let percent = format!("{} %", self.values.zoom.percent());
        let keys = [Command::ZoomIn, Command::ZoomOut, cmd].map(|c| {
            let keys = c.shortcut_text(ui.ctx()).unwrap_or_default();
            format!("{} ({keys})", c.name())
        });
        let r = ui
            .add(egui::Button::new(&percent).frame(false))
            .on_hover_text(keys.join("\n"));
        r.widget_info(|| {
            WidgetInfo::labeled(Role::Button, true, format!("{} {percent}", tr("Zoom")))
        });
        if r.clicked() {
            self.change_zoom(ui.ctx(), cmd);
            self.view.focus();
        }
    }

    /// Chooses a theme until the settings change it, without keeping it.
    pub fn set_theme(&mut self, theme: Theme) {
        self.values.theme = theme;
    }

    /// Puts the interface in the chosen language, or the system's.
    pub fn apply_language(&self) {
        i18n::use_language(self.values.interface, self.spelling.system.as_deref());
    }

    /// Makes the window use the chosen theme.
    pub fn apply_theme(&self, ctx: &Context) {
        theme::apply(ctx, self.values.theme);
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
