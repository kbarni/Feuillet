//! Keys in a terminal. The shortcuts are those of [`feuillet_core::keymap`], but most terminals can't send
//! all of them: `Ctrl+Shift+F` arrives as `Ctrl+F`, `Ctrl+I` as Tab. Terminals with the kitty keyboard
//! protocol can. So the commands a plain terminal can't reach have a second key with `Alt`, which always
//! works, and the one shown is one the terminal can send.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use feuillet_core::i18n::tr;
use feuillet_core::keymap::{ALIASES, ALL, Command, Key, Shortcut};

/// What a key or the palette can run: the commands of every front end, and those a window or a desktop
/// would give.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Core(Command),
    Copy,
    Cut,
    Paste,
    /// Saves now, or asks again what to do about a document that can't be saved.
    Save,
    Quit,
}

const OWN: [Act; 5] = [Act::Copy, Act::Cut, Act::Paste, Act::Save, Act::Quit];

/// Every command, in the palette's order.
pub fn all() -> impl Iterator<Item = Act> {
    ALL.into_iter().filter(is_here).map(Act::Core).chain(OWN)
}

/// Whether the terminal has a command: some are the desktop app's only.
fn is_here(c: &Command) -> bool {
    !c.is_idea()
        && !matches!(
            c,
            Command::MapView
                | Command::CheckUpdates
                | Command::Print
                | Command::ZoomIn
                | Command::ZoomOut
                | Command::ZoomReset
        )
}

/// The second keys.
const ALTERNATES: [(Command, char); 24] = [
    (Command::Paragraph, '0'),
    (Command::Heading(1), '1'),
    (Command::Heading(2), '2'),
    (Command::Heading(3), '3'),
    (Command::NumberedList, '7'),
    (Command::BulletList, '8'),
    (Command::Checklist, '9'),
    (Command::Quote, 'Q'),
    (Command::Italic, 'I'),
    (Command::Strike, 'X'),
    (Command::Highlight, 'H'),
    (Command::InlineMath, 'M'),
    (Command::ToggleFold, 'T'),
    (Command::ToggleChecked, 'C'),
    (Command::LineBreak, 'J'),
    (Command::PastePlain, 'V'),
    (Command::DuplicateBlocks, 'D'),
    (Command::DeleteBlocks, 'K'),
    (Command::Replace, 'R'),
    (Command::SearchLibrary, 'F'),
    (Command::ToggleBacklinks, 'L'),
    (Command::FocusLibrary, 'E'),
    (Command::ToggleOutline, 'O'),
    (Command::ToggleProperties, 'P'),
];
const MORE_ALTERNATES: [(Command, char); 8] = [
    (Command::Comment, 'N'),
    (Command::AssistantChange, 'A'),
    (Command::AssistantCorrect, 'G'),
    (Command::SourceView, 'S'),
    (Command::History, 'Y'),
    (Command::Settings, ','),
    (Command::Corrections, ';'),
    (Command::Redo, 'Z'),
];

fn alternate(c: Command) -> Option<Shortcut> {
    ALTERNATES
        .iter()
        .chain(&MORE_ALTERNATES)
        .find(|(a, _)| *a == c)
        .map(|(_, k)| Shortcut::alt(Key::Char(*k)))
}

/// The digits of a French keyboard's top row, as typed without Shift.
fn azerty_digit(c: char) -> Option<char> {
    const ROW: [(char, char); 10] = [
        ('&', '1'),
        ('é', '2'),
        ('"', '3'),
        ('\'', '4'),
        ('(', '5'),
        ('-', '6'),
        ('è', '7'),
        ('_', '8'),
        ('ç', '9'),
        ('à', '0'),
    ];
    ROW.iter().find(|(k, _)| *k == c).map(|(_, d)| *d)
}

/// Whether a terminal without the keyboard protocol sends this key as itself.
fn plain_terminal_sends(s: Shortcut) -> bool {
    match s.key {
        // Ctrl+H is Backspace there, Ctrl+I Tab, Ctrl+M Enter.
        Key::Char(c) if s.ctrl => {
            !s.alt && !s.shift && c.is_ascii_alphabetic() && !"HIM".contains(c)
        }
        Key::Char(_) => true,
        Key::Enter => !s.ctrl && !s.shift,
        Key::Tab => !s.ctrl && !s.alt,
        _ => true,
    }
}

impl Act {
    pub fn name(self) -> &'static str {
        match self {
            Act::Core(c) => c.name(),
            Act::Copy => tr("Copy"),
            Act::Cut => tr("Cut"),
            Act::Paste => tr("Paste"),
            Act::Save => tr("Save now"),
            Act::Quit => tr("Quit"),
        }
    }

    fn shortcut(self) -> Option<Shortcut> {
        let ctrl = |c| Some(Shortcut::ctrl(Key::Char(c)));
        match self {
            // On a Mac these are Cmd+[ and Cmd+], which a terminal keeps for itself.
            Act::Core(Command::GoBack) => Some(Shortcut::alt(Key::Left)),
            Act::Core(Command::GoForward) => Some(Shortcut::alt(Key::Right)),
            Act::Core(c) => c.shortcut(),
            Act::Copy => ctrl('C'),
            Act::Cut => ctrl('X'),
            Act::Paste => ctrl('V'),
            Act::Save => ctrl('S'),
            Act::Quit => ctrl('Q'),
        }
    }

    /// The key to show for the command; `enhanced` when the terminal has the keyboard protocol.
    pub fn shown(self, enhanced: bool) -> Option<String> {
        let main = self.shortcut();
        let s = match self {
            _ if main.is_some_and(|s| enhanced || plain_terminal_sends(s)) => main,
            Act::Core(c) => alternate(c),
            _ => None,
        }?;
        let key = match s.key {
            Key::Char(c) => c.to_string(),
            Key::F(n) => format!("F{n}"),
            Key::Enter => tr("Enter").to_owned(),
            Key::Tab => tr("Tab").to_owned(),
            Key::Up => "↑".to_owned(),
            Key::Down => "↓".to_owned(),
            Key::Left => "←".to_owned(),
            Key::Right => "→".to_owned(),
        };
        let mut out = String::new();
        for (on, name) in [(s.ctrl, "Ctrl+"), (s.alt, "Alt+"), (s.shift, "Shift+")] {
            if on {
                out.push_str(name);
            }
        }
        Some(out + &key)
    }

    /// The command for a key press. `in_table`: whether the table's own keys apply.
    pub fn for_key(k: &KeyEvent, in_table: bool) -> Option<Act> {
        let pressed = to_shortcut(k)?;
        let find = |s: Shortcut| {
            all()
                .filter(|a| in_table || !matches!(a, Act::Core(Command::Table(_))))
                .find(|a| a.shortcut() == Some(s))
                .or_else(|| {
                    let mut extra = ALIASES.iter().filter(|(c, _)| is_here(c));
                    extra.find(|(_, a)| *a == s).map(|(c, _)| Act::Core(*c))
                })
                .or_else(|| {
                    let mut all = ALL.into_iter();
                    all.find(|c| alternate(*c) == Some(s)).map(Act::Core)
                })
        };
        find(pressed).or_else(|| {
            let Key::Char(c) = pressed.key else {
                return None;
            };
            let digit = azerty_digit(c.to_lowercase().next()?)?;
            find(Shortcut {
                key: Key::Char(digit),
                ..pressed
            })
        })
    }
}

/// A key press as a shortcut; `None` for plain typing and keys shortcuts don't use.
fn to_shortcut(k: &KeyEvent) -> Option<Shortcut> {
    let (ctrl, alt) = (
        k.modifiers.contains(KeyModifiers::CONTROL),
        k.modifiers.contains(KeyModifiers::ALT),
    );
    let mut shift = k.modifiers.contains(KeyModifiers::SHIFT);
    let key = match k.code {
        KeyCode::Char(c) if ctrl || alt => Key::Char(c.to_uppercase().next().unwrap_or(c)),
        KeyCode::F(n) => Key::F(n),
        KeyCode::Enter => Key::Enter,
        KeyCode::Tab => Key::Tab,
        KeyCode::BackTab => {
            shift = true;
            Key::Tab
        }
        KeyCode::Up => Key::Up,
        KeyCode::Down => Key::Down,
        KeyCode::Left => Key::Left,
        KeyCode::Right => Key::Right,
        _ => return None,
    };
    Some(Shortcut {
        ctrl,
        alt,
        shift,
        key,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(code: KeyCode, modifiers: KeyModifiers) -> Option<Act> {
        Act::for_key(&KeyEvent::new(code, modifiers), false)
    }

    /// What a terminal without the keyboard protocol sends for a key it shows.
    fn typed(shown: &str) -> KeyEvent {
        let mut m = KeyModifiers::NONE;
        let mut rest = shown;
        for (name, bit) in [
            ("Ctrl+", KeyModifiers::CONTROL),
            ("Alt+", KeyModifiers::ALT),
            ("Shift+", KeyModifiers::SHIFT),
        ] {
            if let Some(r) = rest.strip_prefix(name) {
                m |= bit;
                rest = r;
            }
        }
        let code = match rest {
            "Enter" => KeyCode::Enter,
            "Tab" => KeyCode::Tab,
            "↑" => KeyCode::Up,
            "↓" => KeyCode::Down,
            "←" => KeyCode::Left,
            "→" => KeyCode::Right,
            f if f.len() > 1 && f.starts_with('F') => KeyCode::F(f[1..].parse().unwrap_or(0)),
            c => KeyCode::Char(c.to_lowercase().chars().next().unwrap_or(' ')),
        };
        KeyEvent::new(code, m)
    }

    #[test]
    fn every_key_shown_runs_its_command_and_no_shortcut_is_out_of_reach() {
        for a in all() {
            let table = matches!(a, Act::Core(Command::Table(_)));
            for enhanced in [false, true] {
                let shown = a.shown(enhanced);
                assert_eq!(shown.is_some(), a.shortcut().is_some(), "{a:?}");
                // Tab moves through a table's cells and indents elsewhere.
                if let Some(s) = shown.filter(|s| !(table && s.ends_with("Tab"))) {
                    assert_eq!(Act::for_key(&typed(&s), table), Some(a), "{s}");
                }
            }
        }
    }

    #[test]
    fn a_french_keyboard_reaches_the_digits_without_shift() {
        let alt = KeyModifiers::ALT;
        let heading = Some(Act::Core(Command::Heading(2)));
        assert_eq!(press(KeyCode::Char('é'), alt), heading);
        assert_eq!(press(KeyCode::Char('2'), alt), heading);
        // Typing is never a command.
        assert_eq!(press(KeyCode::Char('é'), KeyModifiers::NONE), None);
        assert_eq!(press(KeyCode::Char('É'), KeyModifiers::SHIFT), None);
    }
}
