//! The colours of each theme, and what they make of egui's own look (the sidebar, panels, menus and
//! windows around the page).
//!
//! To add a theme: a [`Theme`] in the preferences, its colours here, its name in the settings. The tests
//! check that everything is readable in it.

use egui::{
    Color32, Context, CornerRadius, Frame, Margin, Shadow, Stroke, Style, Ui, Vec2, Visuals,
};
use feuillet_store::Theme;

/// The colours a theme chooses. The others (callouts, code, differences between versions) are the same in
/// all light themes, and in all dark ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colours {
    pub dark: bool,
    pub page: Color32,
    /// The sidebar, side panels and bars.
    pub panel: Color32,
    /// Menus, popovers and windows.
    pub popup: Color32,
    pub text: Color32,
    pub muted: Color32,
    /// Links, the open document, the keyboard focus.
    pub accent: Color32,
    /// Between panels, and around menus.
    pub line: Color32,
    /// A row or button under the pointer; buttons at rest are between it and the popup.
    pub hover: Color32,
    /// The open document's row, a pressed button.
    pub selected: Color32,
    /// Selected text on the page.
    pub selection: Color32,
    /// Behind inline code and a table's header, and behind code blocks.
    pub code: Color32,
    pub raw: Color32,
    pub highlight: Color32,
}

const fn hex(c: u32) -> Color32 {
    let [_, r, g, b] = c.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

const LIGHT: Colours = Colours {
    dark: false,
    page: hex(0xfefdfb),
    panel: hex(0xf5f3ee),
    popup: hex(0xffffff),
    text: hex(0x262422),
    muted: hex(0x6a665f),
    accent: hex(0x2b5f97),
    line: hex(0xe3dfd7),
    hover: hex(0xeae6de),
    selected: hex(0xdfe7f0),
    selection: hex(0xcfdff1),
    code: hex(0xf1eee8),
    raw: hex(0xf7f5f1),
    highlight: hex(0xfbe9a0),
};

const SEPIA: Colours = Colours {
    dark: false,
    page: hex(0xfaf3e4),
    panel: hex(0xf1e7d3),
    popup: hex(0xfdf8ec),
    text: hex(0x382d21),
    muted: hex(0x695844),
    accent: hex(0x87471a),
    line: hex(0xdfd0b3),
    hover: hex(0xe8dbc1),
    selected: hex(0xe9d5b0),
    selection: hex(0xecd6a6),
    code: hex(0xf1e6d0),
    raw: hex(0xf5ecd9),
    highlight: hex(0xf5db82),
};

const MIST: Colours = Colours {
    dark: false,
    page: hex(0xf9fbfc),
    panel: hex(0xebf0f4),
    popup: hex(0xffffff),
    text: hex(0x1f2a33),
    muted: hex(0x556370),
    accent: hex(0x1b617f),
    line: hex(0xd5dde4),
    hover: hex(0xdfe7ed),
    selected: hex(0xcfe0e9),
    selection: hex(0xc6dfea),
    code: hex(0xeaf0f4),
    raw: hex(0xf1f5f8),
    highlight: hex(0xfbe9a0),
};

const DARK: Colours = Colours {
    dark: true,
    page: hex(0x1f1f1e),
    panel: hex(0x181817),
    popup: hex(0x292927),
    text: hex(0xe4e1da),
    muted: hex(0xa39f97),
    accent: hex(0x9dbde2),
    line: hex(0x373734),
    hover: hex(0x31312f),
    selected: hex(0x333d48),
    selection: hex(0x35475c),
    code: hex(0x2d2d2b),
    raw: hex(0x272726),
    highlight: hex(0x5a4b17),
};

const MIDNIGHT: Colours = Colours {
    dark: true,
    page: hex(0x16202e),
    panel: hex(0x101824),
    popup: hex(0x1f2b3c),
    text: hex(0xdde5ef),
    muted: hex(0x99a8bb),
    accent: hex(0x8fbcf0),
    line: hex(0x2c394c),
    hover: hex(0x273549),
    selected: hex(0x27405f),
    selection: hex(0x2b4769),
    code: hex(0x212e41),
    raw: hex(0x1b2737),
    highlight: hex(0x5a4f1e),
};

const COCOA: Colours = Colours {
    dark: true,
    page: hex(0x26201c),
    panel: hex(0x1d1815),
    popup: hex(0x312923),
    text: hex(0xebe0d4),
    muted: hex(0xb3a292),
    accent: hex(0xe3ad7e),
    line: hex(0x44392f),
    hover: hex(0x3a3029),
    selected: hex(0x4b3a2a),
    selection: hex(0x57422e),
    code: hex(0x342b25),
    raw: hex(0x2d2621),
    highlight: hex(0x63501a),
};

impl Colours {
    /// The colours of a theme; `system` is what the system asks for.
    pub fn of(theme: Theme, system: egui::Theme) -> Colours {
        match theme {
            Theme::System if system == egui::Theme::Dark => DARK,
            Theme::System | Theme::Light => LIGHT,
            Theme::Sepia => SEPIA,
            Theme::Mist => MIST,
            Theme::Dark => DARK,
            Theme::Midnight => MIDNIGHT,
            Theme::Cocoa => COCOA,
        }
    }

    /// egui's look in these colours: flat, with thin lines, and one accent.
    fn visuals(&self) -> Visuals {
        let mut v = if self.dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        v.panel_fill = self.panel;
        v.window_fill = self.popup;
        v.window_stroke = Stroke::new(1.0, self.line);
        v.window_corner_radius = CornerRadius::same(10);
        v.menu_corner_radius = CornerRadius::same(8);
        v.window_highlight_topmost = false;
        let shade = Color32::from_black_alpha(if self.dark { 90 } else { 28 });
        v.window_shadow = Shadow {
            offset: [0, 8],
            blur: 28,
            spread: 0,
            color: shade,
        };
        v.popup_shadow = Shadow {
            offset: [0, 4],
            blur: 14,
            spread: 0,
            color: shade,
        };
        v.extreme_bg_color = self.page;
        v.faint_bg_color = self.raw;
        v.code.bg_color = self.code;
        v.hyperlink_color = self.accent;
        v.weak_text_color = Some(self.muted);
        v.error_fg_color = super::error(self.dark);
        v.warn_fg_color = super::warning(self.dark);
        v.selection.bg_fill = self.selected;
        v.selection.stroke = Stroke::new(1.0, self.accent);

        let w = &mut v.widgets;
        for (state, fill, border, text) in [
            (
                &mut w.noninteractive,
                self.panel,
                Stroke::new(1.0, self.line),
                self.text,
            ),
            (&mut w.inactive, self.hover, Stroke::NONE, self.text),
            (
                &mut w.hovered,
                self.hover,
                Stroke::new(1.0, self.line),
                self.text,
            ),
            // Pressed, or with the keyboard focus: a ring in the accent.
            (
                &mut w.active,
                self.selected,
                Stroke::new(1.5, self.accent),
                self.text,
            ),
            (
                &mut w.open,
                self.hover,
                Stroke::new(1.0, self.line),
                self.text,
            ),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = border;
            state.fg_stroke = Stroke::new(1.0, text);
            state.corner_radius = CornerRadius::same(6);
            state.expansion = 0.0;
        }
        // Also what is behind a window's title: flat, like the window.
        w.open.weak_bg_fill = self.popup;
        v
    }
}

/// Makes the whole window use a theme. The system's light or dark is followed when the theme says so.
pub fn apply(ctx: &Context, theme: Theme) {
    for mode in [egui::Theme::Light, egui::Theme::Dark] {
        ctx.style_mut_of(mode, |s| {
            s.visuals = Colours::of(theme, mode).visuals();
            space(s);
        });
    }
    ctx.set_theme(match theme {
        Theme::System => egui::ThemePreference::System,
        _ if Colours::of(theme, egui::Theme::Light).dark => egui::ThemePreference::Dark,
        _ => egui::ThemePreference::Light,
    });
    ctx.request_repaint();
}

/// Room to breathe around controls.
fn space(s: &mut Style) {
    s.spacing.item_spacing = Vec2::new(8.0, 4.0);
    s.spacing.button_padding = Vec2::new(8.0, 3.0);
    s.spacing.interact_size.y = 22.0;
    s.spacing.menu_margin = Margin::same(6);
    s.spacing.window_margin = Margin::same(14);
}

/// The frame of a panel at the side of the page.
pub fn side_panel(ui: &Ui) -> Frame {
    Frame::NONE
        .fill(ui.visuals().panel_fill)
        .inner_margin(Margin::symmetric(10, 10))
}

/// Gives checkboxes and radio buttons at rest an edge that can be seen: 3:1 on what is around them.
/// Buttons don't need one, as their text says where they are.
pub fn outline_choices(ui: &mut Ui) {
    let edge = ui.visuals().weak_text_color();
    let popup = ui.visuals().window_fill;
    let w = &mut ui.visuals_mut().widgets.inactive;
    w.bg_stroke = Stroke::new(1.0, edge);
    w.bg_fill = popup;
}
