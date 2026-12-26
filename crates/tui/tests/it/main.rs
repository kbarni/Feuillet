//! Drives the app as a terminal does: key presses in, a grid of cells out.

mod assistant;
mod citations;
mod library;
mod page;
mod panel;
mod pictures;
mod spelling;
mod writing;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use feuillet_store::{History, Prefs};
use feuillet_tui::app::App;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Position;

type Res = Result<(), Box<dyn Error>>;

const NONE: KeyModifiers = KeyModifiers::NONE;
const CTRL: KeyModifiers = KeyModifiers::CONTROL;
const ALT: KeyModifiers = KeyModifiers::ALT;
const SHIFT: KeyModifiers = KeyModifiers::SHIFT;

struct Bench {
    app: App,
    terminal: Terminal<TestBackend>,
    now: f64,
    root: PathBuf,
    dir: tempfile::TempDir,
}

impl Bench {
    /// A library with these files, and the first one open.
    fn new(files: &[(&str, &str)]) -> Result<Self, Box<dyn Error>> {
        Self::sized(files, 80, 24)
    }

    fn sized(files: &[(&str, &str)], w: u16, h: u16) -> Result<Self, Box<dyn Error>> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?.join("lib");
        std::fs::create_dir(&root)?;
        for (name, text) in files {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap_or(&root))?;
            std::fs::write(path, text)?;
        }
        let first = files.first().map(|(name, _)| root.join(name));
        let prefs = Some((dir.path().join("prefs"), Prefs::default()));
        let history = History::new(dir.path().join("history"));
        let Ok(terminal) = Terminal::new(TestBackend::new(w, h));
        let mut bench = Self {
            app: App::new(Some(root.clone()), first.as_deref(), prefs, Some(history)),
            terminal,
            root,
            now: 1.0,
            dir,
        };
        bench.app.tick(bench.now);
        bench.draw();
        Ok(bench)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    /// A file's text; nothing when it can't be read.
    fn file(&self, name: &str) -> String {
        std::fs::read_to_string(self.path(name)).unwrap_or_default()
    }

    /// Where the terminal's cursor is.
    fn cursor(&mut self) -> Position {
        let Ok(at) = self.terminal.get_cursor_position();
        at
    }

    /// The document as it would be saved.
    fn text(&self) -> String {
        feuillet_md::write(self.app.page.editor.doc())
    }

    fn event(&mut self, e: Event) {
        self.now += 0.01;
        self.app.event(e, self.now);
        self.draw();
    }

    fn press(&mut self, code: KeyCode, m: KeyModifiers) {
        self.event(Event::Key(KeyEvent::new(code, m)));
    }

    fn key(&mut self, code: KeyCode) {
        self.press(code, NONE);
    }

    fn ctrl(&mut self, c: char) {
        self.press(KeyCode::Char(c), CTRL);
    }

    fn alt(&mut self, c: char) {
        self.press(KeyCode::Char(c), ALT);
    }

    /// Types as a keyboard does: a key press for each character.
    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            match c {
                '\n' => self.key(KeyCode::Enter),
                c => self.press(
                    KeyCode::Char(c),
                    if c.is_uppercase() { SHIFT } else { NONE },
                ),
            }
        }
    }

    /// Runs a command by its name, from the palette.
    fn command(&mut self, name: &str) {
        self.ctrl('p');
        self.type_text(name);
        self.key(KeyCode::Enter);
    }

    /// The app ticks all the time: once with what was just done, and once later.
    fn wait(&mut self, seconds: f64) {
        self.app.tick(self.now);
        self.now += seconds;
        self.app.tick(self.now);
        self.draw();
    }

    /// Lets the threads work until `done`.
    fn until(&mut self, done: impl Fn(&Self) -> bool) {
        let limit = Instant::now() + Duration::from_secs(20);
        while !done(self) {
            assert!(Instant::now() < limit, "still waiting:\n{}", self.screen());
            std::thread::sleep(Duration::from_millis(5));
            self.wait(0.01);
        }
    }

    fn draw(&mut self) {
        let app = &mut self.app;
        let Ok(_) = self.terminal.draw(|f| app.draw(f));
    }

    fn screen(&self) -> String {
        let buffer = self.terminal.backend().buffer();
        let rows = buffer.content.chunks(usize::from(buffer.area.width));
        let lines = rows.map(|r| r.iter().map(|c| c.symbol()).collect::<String>());
        lines.map(|l| l.trim_end().to_owned() + "\n").collect()
    }

    fn shows(&self, text: &str) -> bool {
        self.screen().contains(text)
    }

    /// The line and column a text is drawn at.
    fn find(&self, text: &str) -> Result<(u16, u16), Box<dyn Error>> {
        let screen = self.screen();
        for (y, line) in screen.lines().enumerate() {
            if let Some(i) = line.find(text) {
                let x = line[..i].chars().count();
                return Ok((u16::try_from(x)?, u16::try_from(y)?));
            }
        }
        Err(format!("{text} isn't on screen:\n{screen}").into())
    }

    fn click(&mut self, x: u16, y: u16) {
        let mouse = |kind| {
            Event::Mouse(MouseEvent {
                kind,
                column: x,
                row: y,
                modifiers: NONE,
            })
        };
        self.event(mouse(MouseEventKind::Down(MouseButton::Left)));
        self.event(mouse(MouseEventKind::Up(MouseButton::Left)));
    }

    fn open(&self) -> Option<&Path> {
        self.app.path()
    }
}
