//! A field of one line to type in.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use feuillet_core::text;

#[derive(Clone, Default)]
pub struct Field {
    pub text: String,
    /// In chars.
    pub caret: usize,
    /// A key is typed: it is never shown.
    pub secret: bool,
}

impl std::fmt::Debug for Field {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = if self.secret { "…" } else { &self.text };
        f.debug_tuple("Field").field(&text).finish()
    }
}

impl Field {
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let caret = text::char_len(&text);
        Self {
            text,
            caret,
            secret: false,
        }
    }

    pub fn insert(&mut self, s: &str) {
        let s: String = s
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        self.text
            .insert_str(text::byte_of(&self.text, self.caret), &s);
        self.caret += text::char_len(&s);
    }

    fn remove(&mut self, from: usize, to: usize) {
        let range = text::byte_of(&self.text, from)..text::byte_of(&self.text, to);
        self.text.replace_range(range, "");
        self.caret = from;
    }

    /// Returns whether the field uses the key.
    pub fn key(&mut self, k: &KeyEvent) -> bool {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let alt = k.modifiers.contains(KeyModifiers::ALT);
        let (t, at) = (&self.text, self.caret);
        let (before, after) = if ctrl || alt {
            (text::prev_word(t, at), text::next_word(t, at))
        } else {
            (text::prev_grapheme(t, at), text::next_grapheme(t, at))
        };
        match k.code {
            KeyCode::Char('u') if ctrl => self.remove(0, at),
            KeyCode::Char(c) if !ctrl && !alt => self.insert(c.encode_utf8(&mut [0; 4])),
            KeyCode::Left => self.caret = before,
            KeyCode::Right => self.caret = after,
            KeyCode::Home => self.caret = 0,
            KeyCode::End => self.caret = text::char_len(t),
            KeyCode::Backspace => self.remove(before, at),
            KeyCode::Delete => {
                self.remove(at, after);
            }
            _ => return false,
        }
        true
    }
}
