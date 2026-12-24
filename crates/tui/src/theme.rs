//! The looks of the terminal version. Widgets name what they draw ([`Look`], or a function here) and this
//! file says how it looks. Only the terminal's own sixteen colours are used, so Feuillet follows the
//! terminal's theme, light or dark. Nothing is told by colour alone.

use feuillet_core::Family;
use ratatui::style::{Color, Modifier, Style};

/// What a character of the page is. Several can apply at once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look(u16);

impl Look {
    pub const PLAIN: Look = Look(0);
    pub const BOLD: Look = Look(1);
    pub const ITALIC: Look = Look(1 << 1);
    pub const UNDERLINE: Look = Look(1 << 2);
    pub const STRIKE: Look = Look(1 << 3);
    pub const CODE: Look = Look(1 << 4);
    pub const HIGHLIGHT: Look = Look(1 << 5);
    /// A link to the web, to a document or to a place in this one.
    pub const LINK: Look = Look(1 << 6);
    /// A link that leads nowhere.
    pub const MISSING: Look = Look(1 << 7);
    pub const MATH: Look = Look(1 << 8);
    /// Markdown source, attributes, hints: less important than the text.
    pub const WEAK: Look = Look(1 << 9);
    pub const TITLE: Look = Look(1 << 10);
    pub const HEADING: Look = Look(1 << 11);
    pub const NOTE_NUMBER: Look = Look(1 << 12);

    pub fn has(self, other: Look) -> bool {
        self.0 & other.0 != 0
    }

    pub fn style(self) -> Style {
        let mut s = Style::new();
        for (look, part) in [
            (Look::HEADING, Style::new().bold().fg(Color::Cyan)),
            (
                Look::TITLE,
                Style::new().bold().underlined().fg(Color::Cyan),
            ),
            (Look::BOLD, Style::new().bold()),
            (Look::ITALIC, Style::new().italic()),
            (Look::UNDERLINE, Style::new().underlined()),
            (Look::STRIKE, Style::new().crossed_out()),
            (Look::CODE, Style::new().fg(Color::Yellow)),
            (Look::MATH, Style::new().italic().fg(Color::Magenta)),
            (Look::LINK, Style::new().underlined().fg(Color::Blue)),
            (Look::MISSING, Style::new().italic().fg(Color::Red)),
            (Look::NOTE_NUMBER, Style::new().fg(Color::Blue)),
            (Look::WEAK, Style::new().add_modifier(Modifier::DIM)),
            (
                Look::HIGHLIGHT,
                Style::new().fg(Color::Black).bg(Color::Yellow),
            ),
        ] {
            if self.has(look) {
                s = s.patch(part);
            }
        }
        s
    }
}

impl std::ops::BitOr for Look {
    type Output = Look;
    fn bitor(self, o: Look) -> Look {
        Look(self.0 | o.0)
    }
}

impl std::ops::BitOrAssign for Look {
    fn bitor_assign(&mut self, o: Look) {
        self.0 |= o.0;
    }
}

pub fn weak() -> Style {
    Look::WEAK.style()
}

/// What isn't being written, in focus mode. Bold would undo the dimming in many terminals.
pub fn aside() -> Style {
    let dim = Style::new().add_modifier(Modifier::DIM);
    dim.remove_modifier(Modifier::BOLD)
}

pub fn strong() -> Style {
    Style::new().bold()
}

/// Selected text, and the row a list is on.
pub fn selected() -> Style {
    Style::new().add_modifier(Modifier::REVERSED)
}

pub fn found(current: bool) -> Style {
    let bg = if current { Color::Magenta } else { Color::Cyan };
    let s = Style::new().fg(Color::Black).bg(bg);
    if current { s.bold() } else { s }
}

pub fn misspelled() -> Style {
    Style::new().underlined().fg(Color::Red)
}

/// Slanted too: the colour isn't the only thing that tells it from a misspelled word.
pub fn grammar() -> Style {
    Style::new().underlined().italic().fg(Color::Magenta)
}

pub fn status() -> Style {
    Style::new().add_modifier(Modifier::REVERSED)
}

pub fn error() -> Style {
    Style::new().bold().fg(Color::Red)
}

pub fn border() -> Style {
    Style::new().fg(Color::Cyan)
}

pub fn added() -> Style {
    Style::new().fg(Color::Green)
}

pub fn removed() -> Style {
    Style::new().fg(Color::Red)
}

/// The bar of a callout; its kind is also written in its title.
pub fn callout(family: Family) -> Style {
    Style::new().fg(match family {
        Family::Note | Family::Info | Family::Abstract => Color::Blue,
        Family::Tip | Family::Success => Color::Green,
        Family::Question | Family::Example => Color::Magenta,
        Family::Warning => Color::Yellow,
        Family::Danger => Color::Red,
        Family::Quote => Color::DarkGray,
    })
}
