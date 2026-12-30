//! Theme tokens: every colour, size and font the editor draws with comes from here (CLAUDE.md, rule 14).

use egui::style::TextCursorStyle;
use egui::text::TextFormat;
use egui::{Color32, FontFamily, FontId, Stroke, Vec2};
use feuillet_core::inline::Token;
use feuillet_core::{BlockKind, Family, Mark};
use feuillet_interop::bibliography::Shown;

use crate::editor::highlight::Class;
use crate::fonts::{self, Faces};

mod colours;
pub use colours::{Colours, apply, outline_choices, side_panel};

/// What is wrong: 4.5:1 on every background of the light, or dark, themes.
fn error(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(0xff, 0x9a, 0x90)
    } else {
        Color32::from_rgb(0xa8, 0x23, 0x1c)
    }
}

fn warning(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(0xe9, 0xb4, 0x5c)
    } else {
        Color32::from_rgb(0x82, 0x49, 0x00)
    }
}

/// Size of captions and notes relative to the text.
const NOTE_SCALE: f32 = 0.9;

#[derive(Clone, Debug)]
pub struct Tokens {
    /// The theme these come from: text laid out in another one is laid out again.
    pub colours: Colours,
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
    /// The dots under a mistake of grammar: 3:1 on the page.
    pub grammar: Color32,
    /// Text added and removed between two versions, on their backgrounds.
    pub diff_added: Color32,
    pub diff_added_bg: Color32,
    pub diff_removed: Color32,
    pub diff_removed_bg: Color32,
    /// What pictures are multiplied by, and the ring and grips of a selected one.
    pub picture_tint: Color32,
    pub picture_ring: Color32,
    /// How large the document is shown, 1 being its normal size: the sizes below have it already.
    pub zoom: f32,
    /// Maximum width of the text column, in points.
    pub page_width: f32,
    pub page_margin: f32,
    pub block_gap: f32,
    /// Room before a heading: of a chapter or section (levels 1 and 2), and of the others.
    pub heading_gaps: [f32; 2],
    /// The lines of a table.
    pub table_line: Color32,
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
    /// The mind map: the widest and narrowest text of a card, the room around it, and what a checkbox takes.
    pub map_text_width: f32,
    pub map_text_min: f32,
    pub map_pad: Vec2,
    pub map_check: f32,
    /// Between an idea and those under it, and between two of those.
    pub map_gap: Vec2,
    /// The width of the branches, and the cards' corners.
    pub map_line: f32,
    pub map_radius: f32,
    /// Text of the centre, of a heading and of a list item.
    pub map_sizes: [f32; 3],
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
    pub fn new(p: &Colours, cursor: &TextCursorStyle, faces: Option<Faces>) -> Self {
        let rgb = Color32::from_rgb;
        let (find_match, find_current) = if p.dark {
            (rgb(0x5a, 0x40, 0x18), rgb(0x88, 0x4c, 0x0a))
        } else {
            (rgb(0xff, 0xdc, 0xa8), rgb(0xff, 0xae, 0x52))
        };
        let (diff_added, diff_added_bg, diff_removed, diff_removed_bg) = if p.dark {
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
        let error = error(p.dark);
        let (page_bg, text, muted, link) = (p.page, p.text, p.muted, p.accent);
        let (code_bg, highlight_bg, raw_bg) = (p.code, p.highlight, p.raw);
        let hex = |c: u32| {
            let [_, r, g, b] = c.to_be_bytes();
            rgb(r, g, b)
        };
        let (callouts, syntax) = if p.dark {
            (
                [
                    0x8ab4f8, 0x6cc7e0, 0x5fcfb0, 0xe9b45c, 0xf5918a, 0x86cf83, 0xe3c05a, 0xb3b0ab,
                    0xc3a6f2, 0x74c5d6,
                ],
                [0xa39f97, 0xc9a5f7, 0x9bcf86, 0xecb27a, 0x74cfd8, 0x8fb8f6],
            )
        } else {
            (
                [
                    0x1a5aa8, 0x075f75, 0x0a644d, 0x824900, 0xa8231c, 0x276527, 0x6e5100, 0x595754,
                    0x643aa6, 0x166170,
                ],
                [0x655f56, 0x733aaa, 0x2b631c, 0x874209, 0x095c65, 0x1a5aa8],
            )
        };
        Self {
            colours: *p,
            callouts: callouts.map(hex),
            syntax: syntax.map(hex),
            page_bg,
            text,
            muted,
            selection: p.selection,
            caret: text,
            preedit_underline: text,
            quote_bar: muted,
            marker: muted,
            link,
            code_bg,
            highlight_bg,
            raw_text: muted,
            raw_bg,
            divider: muted.gamma_multiply(0.45),
            find_match,
            find_current,
            error,
            misspelled: error,
            grammar: link,
            diff_added,
            diff_added_bg,
            diff_removed,
            diff_removed_bg,
            picture_tint: Color32::WHITE,
            picture_ring: link,
            zoom: 1.0,
            page_width: 700.0,
            page_margin: 40.0,
            block_gap: 9.0,
            heading_gaps: [26.0, 18.0],
            table_line: muted.gamma_multiply(0.4),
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
            cell_pad: 8.0,
            table_head: code_bg,
            table_min_col: 64.0,
            caret_width: 2.0,
            map_text_width: 260.0,
            map_text_min: 72.0,
            map_pad: Vec2::new(10.0, 6.0),
            map_check: 24.0,
            map_gap: Vec2::new(48.0, 12.0),
            map_line: 2.0,
            map_radius: 8.0,
            map_sizes: [20.0, 16.0, 14.5],
            caret_blink: cursor.blink,
            caret_on: cursor.on_duration,
            caret_off: cursor.off_duration,
            line_height: 1.55,
            body_size: 16.0,
            heading_sizes: [30.0, 23.0, 19.0, 16.5, 16.0, 16.0],
            mono_scale: 0.9,
            faces,
        }
    }

    /// These tokens with the document `k` times as large: the text and the room around it alike, so the
    /// lines break in the same places. The margins stay, for the handles there.
    pub fn zoomed(mut self, k: f32) -> Self {
        for size in [
            &mut self.zoom,
            &mut self.page_width,
            &mut self.block_gap,
            &mut self.list_indent,
            &mut self.quote_indent,
            &mut self.container_indent,
            &mut self.container_right,
            &mut self.callout_pad,
            &mut self.callout_margin,
            &mut self.callout_icon,
            &mut self.callout_icon_room,
            &mut self.code_header,
            &mut self.notes_gap,
            &mut self.cell_pad,
            &mut self.table_min_col,
            &mut self.map_text_width,
            &mut self.map_text_min,
            &mut self.body_size,
        ] {
            *size *= k;
        }
        let sizes = self.heading_gaps.iter_mut().chain(&mut self.heading_sizes);
        for size in sizes.chain(&mut self.map_sizes) {
            *size *= k;
        }
        self.map_pad *= k;
        self.map_gap *= k;
        self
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
        FontId::new(self.size(kind), self.page_family())
    }

    /// The page's own font, which can be another than the interface's.
    fn page_family(&self) -> FontFamily {
        match self.faces {
            Some(_) => FontFamily::Name(fonts::REGULAR.into()),
            None => FontFamily::Proportional,
        }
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

    /// Room before a heading of this level.
    pub fn heading_gap(&self, level: u8) -> f32 {
        self.heading_gaps[usize::from(level > 2)]
    }

    /// These tokens with smaller text, for what is in a footnote.
    pub fn for_notes(&self) -> Tokens {
        Tokens {
            body_size: self.body_size * NOTE_SCALE,
            ..self.clone()
        }
    }

    /// The colour of all of a block's text in focus mode, when the caret is elsewhere: quiet, but readable
    /// behind any mark, so a block with highlighted text is a little stronger.
    pub fn aside(&self, highlighted: bool) -> Color32 {
        if highlighted {
            self.text.lerp_to_gamma(self.muted, 0.4)
        } else {
            self.muted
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

    /// The same as [`Tokens::format`] in the mind map, where sizes are closer to each other.
    pub fn map_format(&self, kind: &BlockKind, marks: &[Mark]) -> TextFormat {
        let mut f = self.format(kind, marks);
        let size = match kind {
            BlockKind::Heading(1) => self.map_sizes[0],
            BlockKind::Heading(_) => self.map_sizes[1],
            _ => self.map_sizes[2],
        };
        f.font_id.size *= size / self.size(kind);
        f.line_height = Some(size * 1.35);
        f
    }

    /// The font of the text under a card's heading.
    pub fn map_note_font(&self) -> FontId {
        FontId::new(self.map_sizes[2] * NOTE_SCALE, self.page_family())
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
                _ => self.page_family(),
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
            Token::Comment { .. } => {
                // Beside the text, not in it: slanted, on a ground of its own.
                f = self.format(kind, &[Mark::Italic]);
                f.font_id.size *= NOTE_SCALE;
                f.color = self.raw_text;
                f.background = self.raw_bg;
            }
            Token::Math { .. } | Token::Attrs(_) | Token::BlockId(_) | Token::Cite { .. } => {}
        }
        f
    }

    /// The format of a citation, from its text's: one with no form of its own looks like the text.
    pub fn citation(&self, f: &mut TextFormat, shown: Option<&Shown>) {
        match shown {
            Some(Shown::Text(_)) => f.color = self.link,
            Some(Shown::Raised(_)) => {
                f.font_id.size *= 0.75;
                f.valign = egui::Align::TOP;
                f.color = self.link;
            }
            Some(Shown::Unknown) => self.missing_link(f),
            None => {}
        }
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
    use feuillet_store::Theme;

    fn luminance(c: Color32) -> f32 {
        let [r, g, b, _] = egui::Rgba::from(c).to_array();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn everything_is_readable_in_every_theme() {
        for theme in Theme::ALL {
            let p = Colours::of(theme, egui::Theme::Dark);
            let t = Tokens::new(&p, &TextCursorStyle::default(), None);
            let check = |what: &str, c: Color32, bg: Color32, least: f32| {
                let r = contrast(c, bg);
                assert!(r >= least, "{theme:?}, {what}: {r} for {c:?} on {bg:?}");
            };
            for c in t.syntax {
                check("code", c, t.raw_bg, 4.5);
            }
            for f in Family::ALL {
                let tinted = t.page_bg.blend(t.tint(f));
                for c in [t.accent(f), t.text, t.link, t.muted] {
                    check("callout", c, tinted, 4.5);
                }
            }
            let around = [p.page, p.panel, p.popup, p.hover];
            for bg in around.into_iter().chain([p.code, p.raw]) {
                check("text", p.text, bg, 7.0);
                check("muted text", p.muted, bg, 4.5);
            }
            for bg in around.into_iter().chain([p.selected]) {
                check("accent", p.accent, bg, 4.5);
            }
            for bg in [p.page, p.panel, p.popup] {
                check("error", error(p.dark), bg, 4.5);
                check("warning", warning(p.dark), bg, 4.5);
            }
            for bg in [p.selection, p.highlight, t.find_match, t.find_current] {
                check("marked text", p.text, bg, 4.5);
            }
            check(
                "highlighted text in focus mode",
                t.aside(true),
                p.highlight,
                4.5,
            );
            check("added text", t.diff_added, t.diff_added_bg, 4.5);
            check("removed text", t.diff_removed, t.diff_removed_bg, 4.5);
            // Selected text differs from the page without counting on its colour.
            check("selection", p.selection, p.page, 1.2);
        }
    }
}
