//! Theme tokens: every colour, size and font the editor draws with comes from here (CLAUDE.md, rule 14).

use egui::text::TextFormat;
use egui::{Color32, FontFamily, FontId, Stroke, Visuals};
use feuillet_core::inline::Token;
use feuillet_core::{BlockKind, Family, Mark};

use crate::editor::highlight::Class;
use crate::fonts::{self, Faces};

/// Size of captions and notes relative to the text.
const NOTE_SCALE: f32 = 0.9;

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
    pub link: Color32,
    pub code_bg: Color32,
    pub highlight_bg: Color32,
    pub raw_text: Color32,
    pub raw_bg: Color32,
    pub divider: Color32,
    /// Background of found text, and of the current match.
    pub find_match: Color32,
    pub find_current: Color32,
    /// Accent of each callout family, in the order of [`Family::ALL`]: 4.5:1 on the page and on its tint.
    pub callouts: [Color32; 10],
    /// Code: comments, keywords, strings, constants, types, functions; 4.5:1 on `raw_bg`.
    pub syntax: [Color32; 6],
    /// What is wrong in a formula, and the line under it.
    pub error: Color32,
    /// The line under a misspelled word: 3:1 on the page.
    pub misspelled: Color32,
    /// Text added and removed between two versions, on their backgrounds.
    pub diff_added: Color32,
    pub diff_added_bg: Color32,
    pub diff_removed: Color32,
    pub diff_removed_bg: Color32,
    /// What pictures are multiplied by, and the ring and grips of a selected one.
    pub picture_tint: Color32,
    pub picture_ring: Color32,
    /// Maximum width of the text column, in points.
    pub page_width: f32,
    pub page_margin: f32,
    pub block_gap: f32,
    pub heading_gap: f32,
    /// Indent per list nesting level, and room for the bullet.
    pub list_indent: f32,
    pub quote_indent: f32,
    /// Indent per callout or footnote a block is in.
    pub container_indent: f32,
    /// The same on the right: room for the box's edge, a chevron or a way back.
    pub container_right: f32,
    /// Room above and below what a callout holds; its icon, and the room the icon takes.
    pub callout_pad: f32,
    /// Extra room around a callout.
    pub callout_margin: f32,
    pub callout_icon: f32,
    pub callout_icon_room: f32,
    /// Height of the line above a code block's text (language, copy).
    pub code_header: f32,
    /// Extra room before the notes at the end of the document, with a line in the middle.
    pub notes_gap: f32,
    /// Room between a table cell's edges and its text.
    pub cell_pad: f32,
    /// Background of a table's header row.
    pub table_head: Color32,
    /// The narrowest a table column gets when the page has room, so an empty cell can be clicked.
    pub table_min_col: f32,
    pub caret_width: f32,
    /// Caret blinking, from egui's text cursor settings; durations in seconds.
    pub caret_blink: bool,
    pub caret_on: f32,
    pub caret_off: f32,
    /// Line height as a multiple of the font size.
    pub line_height: f32,
    pub body_size: f32,
    pub heading_sizes: [f32; 6],
    /// Monospace text (code, raw source) relative to the body size.
    pub mono_scale: f32,
    /// System font faces available; `None` when egui's built-in fonts are used (tests).
    pub faces: Option<Faces>,
}

impl Tokens {
    pub fn new(v: &Visuals, faces: Option<Faces>) -> Self {
        let rgb = Color32::from_rgb;
        let (find_match, find_current) = if v.dark_mode {
            (rgb(0x5a, 0x40, 0x18), rgb(0x9a, 0x5a, 0x10))
        } else {
            (rgb(0xff, 0xdc, 0xa8), rgb(0xff, 0xae, 0x52))
        };
        let (diff_added, diff_added_bg, diff_removed, diff_removed_bg) = if v.dark_mode {
            (
                rgb(0x9a, 0xd8, 0xa6),
                rgb(0x1f, 0x3a, 0x27),
                rgb(0xf4, 0xaa, 0xa0),
                rgb(0x46, 0x24, 0x21),
            )
        } else {
            (
                rgb(0x17, 0x62, 0x2c),
                rgb(0xdd, 0xf2, 0xe0),
                rgb(0x9e, 0x20, 0x18),
                rgb(0xfb, 0xe3, 0xe0),
            )
        };
        let error = if v.dark_mode {
            rgb(0xff, 0x9a, 0x90)
        } else {
            rgb(0xb3, 0x26, 0x1e)
        };
        let (page_bg, text, muted, link, code_bg, highlight_bg, raw_bg) = if v.dark_mode {
            (
                rgb(0x1d, 0x1e, 0x20),
                rgb(0xe8, 0xe6, 0xe3),
                rgb(0x9a, 0x98, 0x94),
                rgb(0x8a, 0xb4, 0xf8),
                rgb(0x2c, 0x2e, 0x32),
                rgb(0x5c, 0x4d, 0x12),
                rgb(0x25, 0x27, 0x2a),
            )
        } else {
            (
                rgb(0xfd, 0xfc, 0xfa),
                rgb(0x1f, 0x1f, 0x1f),
                rgb(0x6b, 0x69, 0x66),
                rgb(0x1a, 0x5f, 0xb4),
                rgb(0xef, 0xed, 0xea),
                rgb(0xfb, 0xe8, 0x8c),
                rgb(0xf4, 0xf2, 0xee),
            )
        };
        let hex = |c: u32| {
            let [_, r, g, b] = c.to_be_bytes();
            rgb(r, g, b)
        };
        let (callouts, syntax) = if v.dark_mode {
            (
                [
                    0x8ab4f8, 0x6cc7e0, 0x5fcfb0, 0xe9b45c, 0xf5918a, 0x86cf83, 0xe3c05a, 0xb3b0ab,
                    0xc3a6f2, 0x74c5d6,
                ],
                [0x9a9894, 0xc9a5f7, 0x9bcf86, 0xecb27a, 0x74cfd8, 0x8fb8f6],
            )
        } else {
            (
                [
                    0x1a5fb4, 0x08677f, 0x0b6e55, 0x8f5000, 0xb3261e, 0x2b6e2a, 0x7a5a00, 0x5f5d5a,
                    0x6b3fb0, 0x186a7a,
                ],
                [0x6b6966, 0x7b3fb5, 0x2f6b1f, 0x94480a, 0x0a6670, 0x1a5fb4],
            )
        };
        Self {
            callouts: callouts.map(hex),
            syntax: syntax.map(hex),
            page_bg,
            text,
            muted,
            selection: v.selection.bg_fill.gamma_multiply(0.6),
            caret: text,
            preedit_underline: text,
            quote_bar: muted,
            marker: muted,
            link,
            code_bg,
            highlight_bg,
            raw_text: muted,
            raw_bg,
            divider: muted.gamma_multiply(0.6),
            find_match,
            find_current,
            error,
            misspelled: error,
            diff_added,
            diff_added_bg,
            diff_removed,
            diff_removed_bg,
            picture_tint: Color32::WHITE,
            picture_ring: link,
            page_width: 720.0,
            page_margin: 32.0,
            block_gap: 6.0,
            heading_gap: 14.0,
            list_indent: 26.0,
            quote_indent: 18.0,
            container_indent: 18.0,
            container_right: 12.0,
            callout_pad: 8.0,
            callout_margin: 4.0,
            callout_icon: 16.0,
            callout_icon_room: 24.0,
            code_header: 20.0,
            notes_gap: 28.0,
            cell_pad: 6.0,
            table_head: code_bg,
            table_min_col: 64.0,
            caret_width: 2.0,
            caret_blink: v.text_cursor.blink,
            caret_on: v.text_cursor.on_duration,
            caret_off: v.text_cursor.off_duration,
            line_height: 1.45,
            body_size: 16.0,
            heading_sizes: [28.0, 22.0, 18.0, 16.0, 15.0, 14.0],
            mono_scale: 0.9,
            faces,
        }
    }

    fn size(&self, kind: &BlockKind) -> f32 {
        match kind {
            BlockKind::Heading(level) => {
                let i = usize::from(level.saturating_sub(1)).min(5);
                self.heading_sizes[i]
            }
            k if k.is_source() => self.body_size * self.mono_scale,
            BlockKind::Image { .. } => self.body_size * NOTE_SCALE,
            _ => self.body_size,
        }
    }

    /// The body font of a block kind (for list numbers and empty-line heights).
    pub fn font(&self, kind: &BlockKind) -> FontId {
        FontId::new(self.size(kind), FontFamily::Proportional)
    }

    /// Left offset of a block's text: nesting plus room for a bullet or a quote bar.
    pub fn indent(&self, kind: &BlockKind, level: u8) -> f32 {
        let own = match kind {
            BlockKind::ListItem { .. } => self.list_indent,
            BlockKind::Quote => self.quote_indent,
            BlockKind::Callout { .. } => self.container_indent + self.callout_icon_room,
            BlockKind::FootnoteDef { .. } => self.container_indent,
            _ => 0.0,
        };
        own + f32::from(level) * self.list_indent
    }

    /// Room kept free right of a block's text: the containers it is in, and its own controls.
    pub fn right_inset(&self, kind: &BlockKind, depth: u8) -> f32 {
        let own = if kind.is_container() {
            // A chevron, or the way back from a note.
            self.container_right + 16.0
        } else {
            0.0
        };
        own + f32::from(depth) * self.container_right
    }

    /// These tokens with smaller text, for what is in a footnote.
    pub fn for_notes(&self) -> Tokens {
        Tokens {
            body_size: self.body_size * NOTE_SCALE,
            ..self.clone()
        }
    }

    pub fn accent(&self, family: Family) -> Color32 {
        let i = Family::ALL.iter().position(|f| *f == family);
        self.callouts[i.unwrap_or(0)]
    }

    /// The background of a callout, to lay over the page.
    pub fn tint(&self, family: Family) -> Color32 {
        self.accent(family).gamma_multiply(0.07)
    }

    /// The colour of a piece of code.
    pub fn syntax(&self, class: Class) -> Color32 {
        match class {
            Class::Plain => self.text,
            Class::Comment => self.syntax[0],
            Class::Keyword => self.syntax[1],
            Class::String => self.syntax[2],
            Class::Constant => self.syntax[3],
            Class::Type => self.syntax[4],
            Class::Function => self.syntax[5],
        }
    }

    /// The text format for text of a block kind with these marks.
    pub fn format(&self, kind: &BlockKind, marks: &[Mark]) -> TextFormat {
        let has = |m: &Mark| marks.contains(m);
        let size = self.size(kind);
        let mut f = TextFormat {
            line_height: Some(size * self.line_height),
            color: self.text,
            ..TextFormat::default()
        };
        let bold =
            has(&Mark::Bold) || matches!(kind, BlockKind::Heading(_) | BlockKind::Callout { .. });
        let italic = has(&Mark::Italic);
        let mono = has(&Mark::Code) || has(&Mark::Raw) || kind.is_source();
        let family = if mono {
            FontFamily::Monospace
        } else {
            match (self.faces, bold, italic) {
                (Some(fc), true, true) if fc.bold_italic => {
                    FontFamily::Name(fonts::BOLD_ITALIC.into())
                }
                (Some(fc), true, _) if fc.bold => FontFamily::Name(fonts::BOLD.into()),
                (Some(fc), false, true) if fc.italic => FontFamily::Name(fonts::ITALIC.into()),
                _ => FontFamily::Proportional,
            }
        };
        let real_italic = matches!(&family, FontFamily::Name(n) if [fonts::ITALIC, fonts::BOLD_ITALIC].contains(&&**n));
        f.italics = italic && !real_italic;
        let mono_size = if mono && !kind.is_source() {
            size * self.mono_scale
        } else {
            size
        };
        f.font_id = FontId::new(mono_size, family);
        match kind {
            BlockKind::ListItem {
                checked: Some(true),
                ..
            }
            | BlockKind::Quote
            | BlockKind::Image { .. } => f.color = self.muted,
            BlockKind::Raw => f.color = self.raw_text,
            _ => {}
        }
        if has(&Mark::Code) {
            f.background = self.code_bg;
        }
        if has(&Mark::Highlight) {
            f.background = self.highlight_bg;
        }
        if has(&Mark::Raw) {
            f.color = self.raw_text;
            f.background = self.raw_bg;
        }
        if marks.iter().any(|m| matches!(m, Mark::Link(_))) {
            f.color = self.link;
            f.underline = Stroke::new(1.0, self.link);
        }
        if has(&Mark::Underline) {
            f.underline = Stroke::new(1.0, f.color);
        }
        let checked = matches!(
            kind,
            BlockKind::ListItem {
                checked: Some(true),
                ..
            }
        );
        if has(&Mark::Strike) || checked {
            f.strikethrough = Stroke::new(1.0, f.color);
        }
        f
    }

    /// The text format of an inline element drawn in its final form.
    pub fn atom_format(&self, kind: &BlockKind, marks: &[Mark], token: &Token) -> TextFormat {
        // The source's own style doesn't apply to what it stands for.
        let marks: Vec<Mark> = marks.iter().filter(|m| **m != Mark::Raw).cloned().collect();
        let mut f = self.format(kind, &marks);
        match token {
            Token::Footnote { .. } => {
                f.font_id.size *= 0.75;
                f.valign = egui::Align::TOP;
                f.color = self.link;
            }
            Token::Wiki(_) => {
                f.color = self.link;
                f.underline = Stroke::new(1.0, self.link);
            }
            Token::Ref { .. } => f.color = self.link,
            Token::Image { .. } => f.color = self.muted,
            Token::Math { .. } | Token::Attrs(_) | Token::BlockId(_) => {}
        }
        f
    }

    /// Changes the format of a link whose target doesn't exist: italic and not underlined as well as
    /// muted, so colour isn't the only sign.
    pub fn missing_link(&self, f: &mut TextFormat) {
        f.color = self.muted;
        f.italics = true;
        f.underline = Stroke::NONE;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Color32) -> f32 {
        let [r, g, b, _] = egui::Rgba::from(c).to_array();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn code_and_callout_colours_are_readable_in_both_themes() {
        for v in [Visuals::light(), Visuals::dark()] {
            let t = Tokens::new(&v, None);
            for c in t.syntax {
                let r = contrast(c, t.raw_bg);
                assert!(r >= 4.5, "{c:?} on code: {r} (dark: {})", v.dark_mode);
            }
            for f in Family::ALL {
                let tinted = t.page_bg.blend(t.tint(f));
                for c in [t.accent(f), t.text, t.link, t.muted] {
                    let r = contrast(c, tinted);
                    assert!(r >= 4.5, "{c:?} on {f:?}: {r} (dark: {})", v.dark_mode);
                }
            }
        }
    }
}
