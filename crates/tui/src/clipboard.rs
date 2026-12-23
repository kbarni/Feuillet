//! The clipboard: the desktop's when there is one. Over SSH the terminal is asked to take copied text
//! (OSC 52); it can't be read that way, so pasting is the terminal's own paste key. What was copied last
//! is remembered in any case.

#[derive(Default)]
pub struct Clipboard {
    /// The desktop's clipboard may be used; not in tests.
    system: bool,
    desktop: Option<arboard::Clipboard>,
    last: String,
    /// Text for the terminal to put on its clipboard.
    for_terminal: Option<String>,
}

impl std::fmt::Debug for Clipboard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // What is copied isn't for logs.
        f.debug_struct("Clipboard")
            .field("system", &self.system)
            .finish_non_exhaustive()
    }
}

impl Clipboard {
    pub fn system() -> Self {
        Self {
            system: true,
            ..Self::default()
        }
    }

    fn desktop(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.system && self.desktop.is_none() {
            self.desktop = arboard::Clipboard::new().ok();
        }
        self.desktop.as_mut()
    }

    pub fn copy(&mut self, text: String) {
        let taken = self
            .desktop()
            .is_some_and(|d| d.set_text(text.clone()).is_ok());
        if !taken {
            self.for_terminal = Some(text.clone());
        }
        self.last = text;
    }

    pub fn read(&mut self) -> String {
        let text = self.desktop().and_then(|d| d.get_text().ok());
        text.unwrap_or_else(|| self.last.clone())
    }

    /// Text to send to the terminal, once.
    pub fn take_for_terminal(&mut self) -> Option<String> {
        self.for_terminal.take()
    }
}
