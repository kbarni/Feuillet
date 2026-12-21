//! Theme tokens: every colour, size and font the editor draws with comes from here (CLAUDE.md, rule 14).

use egui::{Color32, FontFamily, FontId, Visuals};
use feuillet_core::BlockKind;

#[derive(Clone, Debug)]
pub struct Tokens {
    pub page_bg: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub selection: Color32,
    pub caret: Color32,
    pub preedit_underline: Color32,
    pub quote_bar: Color32,
    pub marker: Color32,
    /// Maximum width of the text column, in points.
    pub page_width: f32,
    pub page_margin: f32,
    pub block_gap: f32,
    pub heading_gap: f32,
    pub list_indent: f32,
    pub quote_indent: f32,
    pub caret_width: f32,
    /// Caret blinking, from the system/egui text cursor settings; durations in seconds.
    pub caret_blink: bool,
    pub caret_on: f32,
    pub caret_off: f32,
    /// Line height as a multiple of the font size.
    pub line_height: f32,
    pub body_size: f32,
    pub heading_sizes: [f32; 3],
}

impl Tokens {
    pub fn from_visuals(v: &Visuals) -> Self {
        let (page_bg, text, muted) = if v.dark_mode {
            (
                Color32::from_rgb(0x1d, 0x1e, 0x20),
                Color32::from_rgb(0xe8, 0xe6, 0xe3),
                Color32::from_rgb(0x9a, 0x98, 0x94),
            )
        } else {
            (
                Color32::from_rgb(0xfd, 0xfc, 0xfa),
                Color32::from_rgb(0x1f, 0x1f, 0x1f),
                Color32::from_rgb(0x6b, 0x69, 0x66),
            )
        };
        Self {
            page_bg,
            text,
            muted,
            selection: v.selection.bg_fill.gamma_multiply(0.6),
            caret: text,
            preedit_underline: text,
            quote_bar: muted,
            marker: muted,
            page_width: 720.0,
            page_margin: 32.0,
            block_gap: 6.0,
            heading_gap: 14.0,
            list_indent: 26.0,
            quote_indent: 18.0,
            caret_width: 2.0,
            caret_blink: v.text_cursor.blink,
            caret_on: v.text_cursor.on_duration,
            caret_off: v.text_cursor.off_duration,
            line_height: 1.45,
            body_size: 16.0,
            heading_sizes: [28.0, 22.0, 18.0],
        }
    }

    pub fn font(&self, kind: &BlockKind) -> FontId {
        let size = match kind {
            BlockKind::Heading(level) => {
                let i = usize::from(level.saturating_sub(1)).min(2);
                self.heading_sizes[i]
            }
            _ => self.body_size,
        };
        FontId::new(size, FontFamily::Proportional)
    }

    pub fn indent(&self, kind: &BlockKind) -> f32 {
        match kind {
            BlockKind::ListItem { .. } => self.list_indent,
            BlockKind::Quote => self.quote_indent,
            _ => 0.0,
        }
    }

    pub fn text_color(&self, kind: &BlockKind) -> Color32 {
        match kind {
            BlockKind::ListItem {
                checked: Some(true),
                ..
            }
            | BlockKind::Quote => self.muted,
            _ => self.text,
        }
    }
}
