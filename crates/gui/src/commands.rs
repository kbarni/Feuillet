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
        .filter(|c| !c.is_idea())
        .find(|c| c.shortcut().is_some_and(hit))
        .or_else(|| ALIASES.iter().find(|(_, s)| hit(*s)).map(|(c, _)| *c))
}

/// The command for a key press in the mind map, which has some of its own.
pub fn for_map_key(key: Key, modifiers: Modifiers) -> Option<Command> {
    let hit = |s: KeyboardShortcut| s.logical_key == key && modifiers.matches_exact(s.modifiers);
    ALL.into_iter()
        .find(|c| c.is_idea() && c.keys().is_some_and(hit))
        .or_else(|| for_key(key, modifiers))
}

/// What egui adds to a command.
pub trait EguiCommand {
    /// Its shortcut, in egui's types.
    fn keys(self) -> Option<KeyboardShortcut>;

    /// Its shortcut and the extra keys that run it too.
    fn all_keys(self) -> impl Iterator<Item = KeyboardShortcut>;

    /// The shortcut as shown to the user, e.g. "Ctrl+B".
    fn shortcut_text(self, ctx: &egui::Context) -> Option<String>;
}

impl EguiCommand for Command {
    fn keys(self) -> Option<KeyboardShortcut> {
        self.shortcut().and_then(to_egui)
    }

    fn all_keys(self) -> impl Iterator<Item = KeyboardShortcut> {
        let extra = ALIASES.into_iter().filter(move |(c, _)| *c == self);
        self.keys()
            .into_iter()
            .chain(extra.filter_map(|(_, s)| to_egui(s)))
    }

    fn shortcut_text(self, ctx: &egui::Context) -> Option<String> {
        let keys = self.keys()?;
        let text = ctx.format_shortcut(&keys);
        // egui spells punctuation out: "Ctrl+Slash".
        Some(match self.shortcut()?.key {
            keymap::Key::Char(c) if c.is_ascii_punctuation() => {
                text.replace(keys.logical_key.name(), c.encode_utf8(&mut [0; 4]))
            }
            _ => text,
        })
    }
}
