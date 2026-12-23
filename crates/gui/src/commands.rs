//! The commands of [`feuillet_core::keymap`] with egui's keys.

use egui::{Key, KeyboardShortcut, Modifiers};
use feuillet_core::keymap::{self, ALIASES, Shortcut};
pub use feuillet_core::keymap::{ALL, Command};

/// A shortcut in egui's types; `None` for a key egui doesn't have.
fn to_egui(s: Shortcut) -> Option<KeyboardShortcut> {
    let key = match s.key {
        keymap::Key::Char(c) => Key::from_name(c.encode_utf8(&mut [0; 4]))?,
        keymap::Key::F(n) => Key::from_name(&format!("F{n}"))?,
        keymap::Key::Enter => Key::Enter,
        keymap::Key::Tab => Key::Tab,
        keymap::Key::Up => Key::ArrowUp,
        keymap::Key::Down => Key::ArrowDown,
        keymap::Key::Left => Key::ArrowLeft,
        keymap::Key::Right => Key::ArrowRight,
    };
    let mut m = Modifiers::NONE;
    for (on, modifier) in [
        (s.ctrl, Modifiers::COMMAND),
        (s.alt, Modifiers::ALT),
        (s.shift, Modifiers::SHIFT),
    ] {
        if on {
            m |= modifier;
        }
    }
    Some(KeyboardShortcut::new(m, key))
}

/// The command for a key press, if any.
pub fn for_key(key: Key, modifiers: Modifiers) -> Option<Command> {
    let hit = |s: Shortcut| {
        to_egui(s).is_some_and(|s| s.logical_key == key && modifiers.matches_exact(s.modifiers))
    };
    ALL.into_iter()
        .find(|c| c.shortcut().is_some_and(hit))
        .or_else(|| ALIASES.iter().find(|(_, s)| hit(*s)).map(|(c, _)| *c))
}

/// What egui adds to a command.
pub trait EguiCommand {
    /// Its shortcut, in egui's types.
    fn keys(self) -> Option<KeyboardShortcut>;

    /// The shortcut as shown to the user, e.g. "Ctrl+B".
    fn shortcut_text(self, ctx: &egui::Context) -> Option<String>;
}

impl EguiCommand for Command {
    fn keys(self) -> Option<KeyboardShortcut> {
        self.shortcut().and_then(to_egui)
    }

    fn shortcut_text(self, ctx: &egui::Context) -> Option<String> {
        self.keys().map(|s| ctx.format_shortcut(&s))
    }
}
