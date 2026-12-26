//! Draws the app in a frame: the library at the left, the page in the middle, the search bar and the
//! status line under it, and what is open over them. The terminal's cursor is always where the keyboard
//! acts, so screen readers and input methods follow it.

use feuillet_core::diff::Tag;
use feuillet_core::i18n::tr;
use feuillet_core::keymap::Command;
use feuillet_core::sidebar::Tab;
use feuillet_core::{Family, containers, props};
use feuillet_store::session::{Session, Status};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph, Widget, Wrap};

use crate::app::App;
use crate::assistant::{AnswerLine, Buttons, feedback_buttons};
use crate::field::Field;
use crate::find::options_text;
use crate::keys::Act;
use crate::layout::{Glyph, Sym, width};
use crate::lists::{Chooser, DiffLine, List, Overlay, Pick, Prompt, Question};
use crate::page::{Page, Row};
use crate::panel::tab_columns;
use crate::theme;

/// The sidebar is beside the page when there are this many columns.
const WIDE: u16 = 96;
const SIDE_WIDTH: u16 = 29;

/// Writes on one line of `area`, cut at its edge.
fn put(buf: &mut Buffer, area: Rect, x: usize, y: usize, text: &str, style: Style) {
    let (Ok(x), Ok(y)) = (u16::try_from(x), u16::try_from(y)) else {
        return;
    };
    if x < area.width && y < area.height {
        let left = usize::from(area.width - x);
        buf.set_stringn(area.x + x, area.y + y, clean(text), left, style);
    }
}

/// Control characters (in a file's name, in raw text) never reach the terminal.
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// `text` cut to `max` columns, with an ellipsis when something is missing.
fn cut(text: &str, max: usize) -> String {
    if width(text) <= max {
        return text.to_owned();
    }
    let mut out = String::new();
    for c in text.chars() {
        if width(&out) + width(c.encode_utf8(&mut [0; 4])) + 1 > max {
            break;
        }
        out.push(c);
    }
    out + "…"
}

/// A message cut into lines of `max` columns, between words where it can.
fn wrapped(text: &str, max: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in clean(text).split_whitespace() {
        let mut word = word.to_owned();
        while let Some(line) = lines.last_mut() {
            let gap = usize::from(!line.is_empty());
            if width(line) + gap + width(&word) <= max {
                line.push_str(&" ".repeat(gap));
                line.push_str(&word);
                break;
            }
            if line.is_empty() {
                // Longer than a line (a path): cut where the line ends.
                let fits = word.char_indices().map(|(i, c)| i + c.len_utf8());
                let at = fits.take_while(|&i| width(&word[..i]) <= max).last();
                let rest = word.split_off(at.unwrap_or(word.len()));
                *line = std::mem::replace(&mut word, rest);
                if word.is_empty() {
                    break;
                }
            }
            lines.push(String::new());
        }
    }
    lines
}

fn put_lines(buf: &mut Buffer, area: Rect, lines: &[String], style: Style) {
    for (y, line) in lines.iter().enumerate() {
        put(buf, area, 0, y, line, style);
    }
}

fn column(n: usize) -> u16 {
    u16::try_from(n).unwrap_or(u16::MAX)
}

/// The first row shown so that `selected` is visible in `height` rows.
fn top_for(selected: usize, top: usize, height: usize) -> usize {
    top.min(selected).max((selected + 1).saturating_sub(height))
}

impl App {
    pub fn draw(&mut self, f: &mut Frame<'_>) {
        let mut area = f.area();
        if area.width < 4 || area.height < 2 {
            return;
        }
        let lines = usize::from(area.height);
        self.page.pictures.set_window(lines, self.cell);
        let rows = self.status_height(area);
        let status = take_bottom(&mut area, rows);
        self.draw_status(f, status);
        if self.find.is_some() {
            let rows = 1 + u16::from(self.find.as_ref().is_some_and(|b| b.show_replace));
            let bar = take_bottom(&mut area, rows);
            self.draw_find(f, bar);
        }
        self.areas.side = Rect::default();
        self.areas.tabs = Rect::default();
        self.areas.wide = area.width >= WIDE;
        if self.shows_side(self.areas.wide) {
            let w = SIDE_WIDTH.min(area.width);
            let side = Rect { width: w, ..area };
            self.draw_side(f, side);
            area.x += w;
            area.width -= w;
        }
        let shown = self.shows_side(self.areas.wide);
        self.areas.page = area;
        if area.width >= 10 && area.height > 0 {
            if self.source.is_some() {
                self.draw_source(f, area);
            } else {
                self.draw_page(f, area);
            }
        }
        // In a margin, whether it is the sidebar's or the page's.
        self.areas.handle = Rect::default();
        if self.has_side() {
            let corner = Rect {
                width: 1,
                height: 1.min(area.height),
                ..f.area()
            };
            let arrow = if shown { "‹" } else { "›" };
            put(f.buffer_mut(), corner, 0, 0, arrow, theme::strong());
            self.areas.handle = corner;
        }
        self.areas.list = Rect::default();
        self.areas.buttons = Default::default();
        match self.overlay.take() {
            Some(Overlay::List(c)) => {
                self.draw_list(f, &c);
                self.overlay = Some(Overlay::List(c));
            }
            Some(Overlay::Prompt(p)) => {
                draw_prompt(f, &p);
                self.overlay = Some(Overlay::Prompt(p));
            }
            Some(Overlay::Question(q)) => {
                let mut q = q;
                self.draw_question(f, &mut q);
                self.overlay = Some(Overlay::Question(q));
            }
            Some(Overlay::Assistant(mut run)) => {
                let current = run.is_current(self.page.editor.doc());
                let (text, buttons) = (run.text(current), run.buttons(current));
                let window = Window {
                    title: &run.title(),
                    note: run.note(),
                    buttons: &buttons,
                    selected: run.selected,
                };
                let reveal = run.at().filter(|_| std::mem::take(&mut run.reveal));
                run.rows = self.draw_answer(f, &window, &text, &mut run.scroll, reveal);
                self.overlay = Some(Overlay::Assistant(run));
            }
            Some(Overlay::Feedback(selected)) => {
                self.draw_feedback(f, selected);
                self.overlay = Some(Overlay::Feedback(selected));
            }
            None => {}
        }
    }

    // ---- the status line ------------------------------------------------------------------------------

    /// A long message takes more lines.
    fn status_height(&self, area: Rect) -> u16 {
        let Some(n) = self.notice() else { return 1 };
        column(wrapped(n, usize::from(area.width)).len()).clamp(1, 5)
    }

    fn draw_status(&mut self, f: &mut Frame<'_>, area: Rect) {
        let style = theme::status();
        f.buffer_mut().set_style(area, style);
        if let Some(n) = self.notice() {
            let lines = wrapped(n, usize::from(area.width));
            put_lines(f.buffer_mut(), area, &lines, style.patch(theme::strong()));
            return;
        }
        let palette = Act::Core(Command::Palette).shown(self.enhanced);
        let help = format!("{} {} ", palette.unwrap_or_default(), tr("commands"));
        let mut left = String::from(" ");
        let mut right = help;
        // The words, and what follows them where there is room.
        let mut counted = None;
        if self.has_doc() {
            let name = self.session.as_ref().map_or_else(String::new, |s| s.name());
            let state = match self.status() {
                None => tr("no file: not saved").to_owned(),
                Some(Status::Saved) => tr("saved").to_owned(),
                Some(Status::Pending) => tr("editing…").to_owned(),
                Some(Status::Conflict) => {
                    tr("NOT SAVED: changed by another program (Ctrl+S)").to_owned()
                }
                Some(Status::Missing) => tr("NOT SAVED: the file is gone (Ctrl+S)").to_owned(),
                Some(Status::Failed(e)) => format!("{}: {e}", tr("NOT SAVED")),
            };
            left = format!(" {name} · {state}");
            if self.session.as_ref().is_some_and(Session::just_merged) {
                left = format!(
                    "{left} · {}",
                    tr("merged with the changes of another program")
                );
            }
            if self.source.is_some() {
                left = format!("{left} · {}", tr("Markdown source, Esc: back to the page"));
            } else if let Some(why) = self.spelling_trouble() {
                left = format!("{left} · {why}");
            }
            let (all, selected) = self.counts();
            let words = match (selected, self.page.editor.word_goal()) {
                (Some(s), _) => format!("{}/{} {}", s.words, all.words, tr("words")),
                (None, Some(goal)) => {
                    let percent = props::goal_percent(all.words, goal);
                    format!("{} → {goal} {} ({percent} %)", all.words, tr("words"))
                }
                (None, None) => format!("{} {}", all.words, tr("words")),
            };
            if let Some((n, goal)) = self.daily() {
                right = format!("{}: {n} {} {goal} · {right}", tr("Today"), tr("of"));
            }
            right = format!("{words} · {right}");
            let chars = match selected {
                Some(s) => format!("{}/{} {}", s.chars, all.chars, tr("characters")),
                None => format!("{} {}", all.chars, tr("characters")),
            };
            counted = Some((words, chars));
        }
        let w = usize::from(area.width);
        if self.has_side() && !self.shows_side(f.area().width >= WIDE) {
            // How to have the sidebar back, when there is room to say it.
            let key = Act::Core(Command::ToggleSidebar).shown(self.enhanced);
            let hint = format!("{} {} · {right}", key.unwrap_or_default(), tr("sidebar"));
            if width(&left) + width(&hint) < w {
                right = hint;
            }
        }
        if let Some((words, chars)) = counted {
            let more = right.replacen(&words, &format!("{words} · {chars}"), 1);
            if width(&left) + width(&more) < w {
                right = more;
            }
        }
        let room = w.saturating_sub(width(&right) + 1);
        let buf = f.buffer_mut();
        if room >= width(&left).min(20) {
            put(buf, area, w.saturating_sub(width(&right)), 0, &right, style);
            put(buf, area, 0, 0, &cut(&left, room), style);
        } else {
            put(buf, area, 0, 0, &cut(&left, w), style);
        }
    }

    // ---- the search bar -------------------------------------------------------------------------------

    fn draw_find(&mut self, f: &mut Frame<'_>, area: Rect) {
        let Some(bar) = &self.find else { return };
        let n = self.page.matches.len();
        let found = match self.page.current_match {
            _ if bar.query.text.is_empty() => String::new(),
            Some(i) => format!("{}/{n}", i + 1),
            None => format!("{n} {}", tr("found")),
        };
        let options = format!("{found}  {}", options_text(bar.opts));
        let labels = [tr("Find:"), tr("Replace:")].map(|l| format!(" {l} "));
        let start = labels.iter().map(|l| width(l)).max().unwrap_or(0);
        let rows = [
            (&bar.query, options),
            (
                &bar.replacement,
                tr("Enter replaces, Alt+A replaces all").to_owned(),
            ),
        ];
        let mut cursor = None;
        for (y, ((field, help), label)) in rows.iter().zip(&labels).enumerate() {
            if y >= usize::from(area.height) {
                break;
            }
            let total = usize::from(area.width);
            // On a narrow window the field matters more than the help.
            let help_w = if total >= start + width(help) + 24 {
                width(help) + 1
            } else {
                0
            };
            let room = total.saturating_sub(start + help_w + 1);
            let buf = f.buffer_mut();
            put(buf, area, 0, y, label, theme::strong());
            if help_w > 0 {
                put(buf, area, total - help_w, y, help, theme::weak());
            }
            let x = draw_field(buf, area, start, y, room, field);
            if bar.focused && bar.in_replacement == (y == 1) {
                cursor = Some((area.x + column(x), area.y + column(y)));
            }
        }
        if let Some(c) = cursor {
            f.set_cursor_position(c);
        }
    }

    // ---- the library ----------------------------------------------------------------------------------

    fn draw_side(&mut self, f: &mut Frame<'_>, area: Rect) {
        let inner = Rect {
            width: area.width.saturating_sub(1),
            height: area.height.saturating_sub(1),
            y: area.y + 1,
            ..area
        };
        let buf = f.buffer_mut();
        let title = Rect {
            height: 1,
            width: inner.width,
            ..area
        };
        for (tab, x, _) in tab_columns() {
            let style = match tab == self.tabs.tab() {
                true if self.side.focused => theme::strong().underlined().patch(theme::selected()),
                true => theme::strong().underlined(),
                false => theme::weak(),
            };
            put(buf, title, x, 0, tab.name(), style);
        }
        for y in 0..usize::from(area.height) {
            put(buf, area, usize::from(inner.width), y, "│", theme::border());
        }
        self.areas.tabs = title;
        if self.tabs.tab() == Tab::Folder {
            self.draw_folder(f, inner, area);
        } else {
            self.draw_panel(f, inner);
        }
    }

    /// The outline or the properties.
    fn draw_panel(&mut self, f: &mut Frame<'_>, inner: Rect) {
        self.fill_panel();
        self.areas.side = inner;
        let (w, height) = (usize::from(inner.width), usize::from(inner.height));
        let focused = self.side.focused;
        let buf = f.buffer_mut();
        if !self.has_doc() {
            put(buf, inner, 1, 0, tr("No document is open"), theme::weak());
        }
        let p = &mut self.panel;
        // Without the keyboard, it follows the caret.
        let row = if focused { Some(p.selected) } else { p.current };
        p.top = top_for(row.unwrap_or(0), p.top, height);
        for (i, it) in p.items.iter().enumerate().skip(p.top).take(height) {
            let y = i - p.top;
            let mut style = match it.pick {
                Pick::Backlinks => theme::strong(),
                Pick::Nothing => theme::weak(),
                _ if p.current == Some(i) => theme::strong(),
                _ => Style::new(),
            };
            if focused && i == p.selected {
                style = style.patch(theme::selected());
            }
            let mark = if p.current == Some(i) { "•" } else { " " };
            // The label has at least half of the row.
            let label = format!("{mark}{}{}", " ".repeat(it.indent), it.label);
            let left = w.saturating_sub(width(&label) + 2).max(w / 2);
            let detail = cut(&it.detail, left.saturating_sub(1));
            let room = w.saturating_sub(width(&detail) + 1);
            put(buf, inner, 0, y, &" ".repeat(w), style);
            put(buf, inner, 0, y, &cut(&label, room), style);
            let x = w.saturating_sub(width(&detail));
            put(buf, inner, x, y, &detail, style.patch(theme::weak()));
        }
        if focused && height > 0 {
            let y = column(p.selected.saturating_sub(p.top)).min(inner.height - 1);
            f.set_cursor_position((inner.x, inner.y + y));
        }
    }

    /// The library's folder, under its name.
    fn draw_folder(&mut self, f: &mut Frame<'_>, inner: Rect, area: Rect) {
        let name = self
            .library
            .as_deref()
            .map_or_else(String::new, crate::files::stem);
        let buf = f.buffer_mut();
        let name = cut(&name, usize::from(inner.width).saturating_sub(1));
        put(buf, inner, 1, 0, &name, theme::strong());
        let inner = Rect {
            y: inner.y + 1,
            height: inner.height.saturating_sub(1),
            ..inner
        };
        self.areas.side = inner;
        let height = usize::from(inner.height);
        self.side.top = top_for(self.side.selected, self.side.top, height);
        let open = self.path();
        let favourites = self.prefs().map_or(&[][..], |p| &p.favourites);
        let root = self.library.as_deref();
        let mut empty = true;
        for (i, e) in self
            .side
            .shown()
            .enumerate()
            .skip(self.side.top)
            .take(height)
        {
            empty = false;
            let y = i - self.side.top;
            let inside = root.and_then(|r| e.path.strip_prefix(r).ok());
            let depth = inside.map_or(0, |p| p.components().count().saturating_sub(1));
            let mark = match (e.is_dir, self.side.is_closed(e)) {
                (true, true) => "▸ ",
                (true, false) => "▾ ",
                _ if open == Some(e.path.as_path()) => "• ",
                _ if favourites.contains(&e.path) => "★ ",
                _ => "  ",
            };
            let text = format!(" {}{mark}{}", "  ".repeat(depth), e.name);
            let mut style = Style::new();
            if open == Some(e.path.as_path()) {
                style = theme::strong();
            }
            if self.side.focused && i == self.side.selected {
                style = style.patch(theme::selected());
            }
            let w = usize::from(inner.width);
            put(buf, inner, 0, y, &format!("{:w$}", cut(&text, w)), style);
        }
        if empty {
            put(buf, inner, 1, 0, tr("No documents yet"), theme::weak());
        }
        if self.side.focused {
            let y = column(self.side.selected.saturating_sub(self.side.top));
            f.set_cursor_position((inner.x, (inner.y + y).min(area.bottom() - 1)));
        }
    }

    // ---- the page -------------------------------------------------------------------------------------

    fn draw_page(&mut self, f: &mut Frame<'_>, area: Rect) {
        if !self.has_doc() {
            let key = |c| Act::Core(c).shown(self.enhanced).unwrap_or_default();
            let help = [
                (Command::FocusLibrary, tr("go to the library")),
                (Command::NewDocument, tr("new document")),
                (Command::ChooseLibrary, tr("choose the library folder")),
                (Command::Palette, tr("all commands")),
            ];
            put(f.buffer_mut(), area, 2, 1, "Feuillet", theme::strong());
            for (i, (c, what)) in help.into_iter().enumerate() {
                put(
                    f.buffer_mut(),
                    area,
                    2,
                    3 + i,
                    &format!("{:14}{what}", key(c)),
                    Style::new(),
                );
            }
            return;
        }
        let height = usize::from(area.height);
        self.page.typewriter = self.settings.typewriter;
        let text = lay_out(&mut self.page, area);
        self.check_shown(height);
        self.areas.text = text;
        let doc = self.page.editor.doc();
        let notes = containers::notes_start(doc);
        let rows = self.page.rows().iter().skip(self.page.scroll).take(height);
        for (y, row) in rows.enumerate() {
            self.draw_row(f.buffer_mut(), text, y, row, notes);
        }
        let page_focused = self.overlay.is_none()
            && !self.side.focused
            && !self.find.as_ref().is_some_and(|b| b.focused);
        if page_focused {
            put_cursor(f, text, &self.page);
            draw_popup(f, area, text, &self.page);
        }
    }

    /// The Markdown of the file, its syntax dimmed.
    fn draw_source(&mut self, f: &mut Frame<'_>, area: Rect) {
        self.update_source();
        let focused = self.overlay.is_none() && !self.side.focused;
        let Some(s) = &mut self.source else { return };
        let text = lay_out(&mut s.page, area);
        self.areas.text = text;
        draw_text(f.buffer_mut(), text, &s.page, |g| {
            match s.is_syntax(g.start) {
                true => theme::weak(),
                false => Style::new(),
            }
        });
        if focused {
            put_cursor(f, text, &s.page);
        }
    }

    fn draw_row(&self, buf: &mut Buffer, area: Rect, y: usize, row: &Row, notes: usize) {
        let ed = &self.page.editor;
        let (doc, sel) = (ed.doc(), ed.selection());
        let selected = sel.range_in_block(doc, row.block);
        let block = doc.blocks().get(row.block);
        // In focus mode, only what is being written stands out.
        let written = selected.is_some() || block.is_some_and(|b| b.id == sel.head.block);
        let toned = |style: Style| match self.settings.focus_mode && !written {
            true => style.patch(theme::aside()),
            false => style,
        };
        for (i, bar) in row.bars.iter().enumerate() {
            if let Some(family) = bar {
                let _: &Family = family;
                put(buf, area, 2 * i, y, "▌", toned(theme::callout(*family)));
            }
        }
        let Some(line) = row.line() else {
            // The notes are under a line of their own.
            if row.block == notes && row.bars.is_empty() {
                put(buf, area, 0, y, &"─".repeat(12), theme::weak());
            }
            return;
        };
        let Some(b) = block else { return };
        let whole =
            selected.is_some_and(|(a, z, on)| a == 0 && z == b.char_len() && (on || z == 0));
        for d in &line.deco {
            let mut style = toned(d.look.style());
            if whole {
                style = style.patch(theme::selected());
            }
            put(buf, area, row.indent() + d.x, y, &d.text, style);
        }
        let mistakes: Vec<((usize, usize), bool)> = self.mistakes(b.id).collect();
        let matches = self.page.matches.iter().enumerate();
        let matches: Vec<_> = matches.filter(|(_, m)| m.block == b.id).collect();
        for seg in &line.segs {
            let mut x = row.indent() + seg.x;
            for g in &seg.glyphs {
                let inside = |a: usize, z: usize| a <= g.start && g.start < z;
                let mut style = toned(g.look.style());
                if let Some((_, spelling)) = mistakes.iter().find(|((a, z), _)| inside(*a, *z)) {
                    style = style.patch(if *spelling {
                        theme::misspelled()
                    } else {
                        theme::grammar()
                    });
                }
                if let Some((i, _)) = matches.iter().find(|(_, m)| inside(m.start, m.end)) {
                    style = style.patch(theme::found(self.page.current_match == Some(*i)));
                }
                if selected.is_some_and(|(a, z, _)| inside(a, z)) {
                    style = style.patch(theme::selected());
                }
                put_glyph(buf, area, x, y, g, style);
                x += usize::from(g.width);
            }
            // The end of a line that is selected with what follows it.
            if selected.is_some_and(|(_, _, on)| on) && row.is_last() && seg.end == b.char_len() {
                put(buf, area, x, y, " ", theme::selected());
            }
        }
    }

    // ---- over the page --------------------------------------------------------------------------------

    fn draw_list(&mut self, f: &mut Frame<'_>, c: &Chooser) {
        let all = f.area();
        let history = match &c.list {
            List::History { shown, scroll, .. } => Some((shown, *scroll)),
            _ => None,
        };
        let top = u16::from(c.query.is_some());
        let foot = u16::from(!c.note.is_empty());
        let rows = column(c.items.len()).max(1);
        let area = if history.is_some() {
            centred(all, all.width, all.height)
        } else {
            centred(all, 84, rows.saturating_add(2 + top + foot).max(5))
        };
        let inner = frame(f, area, &c.title);
        let mut list = Rect {
            y: inner.y + top,
            height: inner.height.saturating_sub(top + foot),
            ..inner
        };
        if let Some((shown, scroll)) = history {
            // Beside the versions what changed, or under them on a narrow window.
            let mut diff = list;
            if list.width >= 60 {
                list.width = 20;
                diff.x += 21;
                diff.width -= 21;
            } else {
                list.height = (list.height / 3).max(1);
                diff.y += list.height + 1;
                diff.height = diff.height.saturating_sub(list.height + 1);
            }
            let lines = shown.as_ref().map_or(&[][..], |(_, l)| l);
            let lines: Vec<Line<'_>> = lines
                .iter()
                .skip(scroll)
                .take(usize::from(diff.height))
                .map(|l| {
                    let spans = l.iter().map(|(tag, text)| match tag {
                        Tag::Same => Span::styled(clean(text), theme::weak()),
                        // Never only a colour: removed text is struck out, added text underlined.
                        Tag::Removed => Span::styled(clean(text), theme::removed().crossed_out()),
                        Tag::Added => Span::styled(clean(text), theme::added().underlined()),
                    });
                    Line::from_iter(spans)
                })
                .collect();
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .render(diff, f.buffer_mut());
        }
        let height = usize::from(list.height);
        let first = top_for(c.selected, 0, height);
        self.areas.list = list;
        self.areas.list_top = first;
        let w = usize::from(list.width);
        for (y, (i, it)) in c
            .items
            .iter()
            .enumerate()
            .skip(first)
            .take(height)
            .enumerate()
        {
            let style = if i == c.selected {
                theme::selected()
            } else {
                Style::new()
            };
            // The label has at least half of the row.
            let label_w = width(&it.label) + it.indent;
            let detail = cut(
                &it.detail,
                w.saturating_sub(label_w + 2).max(w / 2).saturating_sub(1),
            );
            let room = w.saturating_sub(width(&detail) + 1);
            let label = cut(&format!("{}{}", " ".repeat(it.indent), it.label), room);
            let buf = f.buffer_mut();
            put(buf, list, 0, y, &" ".repeat(w), style);
            put(buf, list, 0, y, &label, style);
            let weak = style.patch(theme::weak());
            put(
                buf,
                list,
                w.saturating_sub(width(&detail)),
                y,
                &detail,
                weak,
            );
        }
        if foot > 0 {
            let y = usize::from(inner.height.saturating_sub(1));
            let note = cut(&c.note, usize::from(inner.width));
            put(f.buffer_mut(), inner, 0, y, &note, theme::weak());
        }
        let row = column(c.selected.saturating_sub(first)).min(list.height.saturating_sub(1));
        let mut cursor = (list.x, list.y + row);
        if let Some(q) = &c.query {
            let room = usize::from(inner.width).saturating_sub(3);
            put(f.buffer_mut(), inner, 0, 0, "> ", theme::strong());
            let x = draw_field(f.buffer_mut(), inner, 2, 0, room, q);
            cursor = (inner.x + column(x), inner.y);
        }
        f.set_cursor_position(cursor);
    }

    // ---- the writing assistant ------------------------------------------------------------------------

    /// An answer, or what is said while there is none. `scroll` stops at the end of the text, and moves to
    /// show the suggestion `reveal`. Returns the suggestion on each line.
    fn draw_answer(
        &mut self,
        f: &mut Frame<'_>,
        window: &Window<'_>,
        text: &[AnswerLine],
        scroll: &mut usize,
        reveal: Option<usize>,
    ) -> Vec<Option<usize>> {
        let all = f.area();
        let w = 84.min(all.width);
        let room = usize::from(w.saturating_sub(4)).max(1);
        let wrap = |(line, n): &AnswerLine| {
            let n = *n;
            wrapped_line(line, room).into_iter().map(move |l| (l, n))
        };
        let (lines, rows): (Vec<DiffLine>, Vec<_>) = text.iter().flat_map(wrap).unzip();
        let body = self.draw_window(f, window, column(lines.len()), w);
        let mine = |n: &Option<usize>| reveal.is_some() && *n == reveal;
        if let Some(first) = rows.iter().position(mine) {
            let last = rows.iter().rposition(mine).unwrap_or(first);
            let height = usize::from(body.height);
            // Its end, but its start before that.
            *scroll = (*scroll).max((last + 1).saturating_sub(height)).min(first);
        }
        draw_compared(f.buffer_mut(), body, &lines, scroll);
        (self.areas.list, self.areas.list_top) = (body, *scroll);
        rows
    }

    fn draw_feedback(&mut self, f: &mut Frame<'_>, selected: usize) {
        let Some(mut feedback) = self.assistant.feedback.take() else {
            return;
        };
        let window = Window {
            title: &feedback.title(),
            note: tr("It is not part of the document, and is kept nowhere."),
            buttons: &feedback_buttons(),
            selected,
        };
        let body = self.draw_window(f, &window, u16::MAX, 94);
        if body.width >= 10 && body.height > 0 {
            let mut text = lay_out(&mut feedback.page, body);
            if let Some(title) = feedback.reveal.take() {
                feedback.page.go_to_block(title);
                text = lay_out(&mut feedback.page, body);
            }
            draw_text(f.buffer_mut(), text, &feedback.page, |g| g.look.style());
        }
        self.assistant.feedback = Some(feedback);
    }

    /// A window with buttons under a text of `rows` lines. Returns the room for the text.
    fn draw_window(&mut self, f: &mut Frame<'_>, window: &Window<'_>, rows: u16, w: u16) -> Rect {
        let all = f.area();
        let w = w.min(all.width);
        // The buttons go on as many lines as they need.
        let room = usize::from(w.saturating_sub(4));
        let (mut x, mut y) = (0, 0);
        let mut places = Vec::new();
        for (name, _) in window.buttons {
            let wide = width(name) + 4;
            if x > 0 && x + wide > room {
                (x, y) = (0, y + 1);
            }
            places.push((x, y, wide));
            x += wide + 1;
        }
        let lines = if places.is_empty() { 0 } else { y + 1 };
        let note = usize::from(!window.note.is_empty());
        let foot = column(lines + note + usize::from(lines + note > 0));
        let area = centred(all, w, rows.saturating_add(foot + 2));
        let inner = frame(f, area, window.title);
        // Where there is no room for everything, the buttons come first.
        let foot = foot.min(inner.height);
        let below = Rect {
            y: inner.bottom() - foot,
            height: foot,
            ..inner
        };
        let buf = f.buffer_mut();
        let first = usize::from(foot).saturating_sub(lines);
        if note > 0 && first > 0 {
            let note = cut(window.note, usize::from(inner.width));
            put(buf, below, 0, first - 1, &note, theme::weak());
        }
        let mut cursor = (inner.x, inner.y);
        for (i, ((name, _), (x, y, wide))) in window.buttons.iter().zip(places).enumerate() {
            let on = i == window.selected;
            let style = if on { theme::selected() } else { Style::new() };
            let mark = if on { "›" } else { " " };
            put(buf, below, x, first + y, &format!("{mark} {name}  "), style);
            let at = Rect {
                x: below.x + column(x),
                y: below.y + column(first + y),
                width: column(wide),
                height: 1,
            };
            let at = at.intersection(below);
            if on && !at.is_empty() {
                cursor = (at.x, at.y);
            }
            if let Some(b) = self.areas.buttons.get_mut(i) {
                *b = at;
            }
        }
        f.set_cursor_position(cursor);
        Rect {
            height: inner.height - foot,
            ..inner
        }
    }

    fn draw_question(&mut self, f: &mut Frame<'_>, q: &mut Question) {
        let all = f.area();
        let w = if q.lines.is_empty() { 64 } else { 84 }.min(all.width);
        let room = usize::from(w.saturating_sub(4));
        let text = wrapped(&q.text, room);
        let compared: Vec<DiffLine> = q
            .lines
            .iter()
            .flat_map(|l| wrapped_line(l, room.max(1)))
            .collect();
        let lines = column(text.len() + compared.len());
        let n = column(q.buttons.len());
        let area = centred(all, w, lines + n + 3);
        let inner = frame(f, area, "Feuillet");
        // Where there is no room for everything, the answers come first.
        let list_h = n.min(inner.height);
        let list = Rect {
            y: inner.bottom() - list_h,
            height: list_h,
            ..inner
        };
        let above = Rect {
            height: inner.height - list_h,
            ..inner
        };
        put_lines(f.buffer_mut(), above, &text, Style::new());
        let used = column(text.len()).min(above.height);
        let below = Rect {
            y: above.y + used,
            height: above.height - used,
            ..above
        };
        draw_compared(f.buffer_mut(), below, &compared, &mut q.scroll);
        self.areas.list = list;
        self.areas.list_top = 0;
        for (i, (name, _)) in q.buttons.iter().enumerate() {
            let on = i == q.selected;
            let style = if on { theme::selected() } else { Style::new() };
            let mark = if on { "›" } else { " " };
            put(
                f.buffer_mut(),
                list,
                0,
                i,
                &format!("{mark} {name} "),
                style,
            );
        }
        let row = column(q.selected).min(list_h.saturating_sub(1));
        f.set_cursor_position((list.x, list.y + row));
    }
}

/// What is around the text of one of the assistant's windows.
struct Window<'a> {
    title: &'a str,
    note: &'a str,
    buttons: &'a Buttons,
    selected: usize,
}

/// The lines of a comparison that fit. `scroll` stops at the end of the text.
fn draw_compared(buf: &mut Buffer, area: Rect, lines: &[DiffLine], scroll: &mut usize) {
    *scroll = (*scroll).min(lines.len().saturating_sub(usize::from(area.height)));
    let rows = lines.iter().skip(*scroll).take(usize::from(area.height));
    for (y, line) in rows.enumerate() {
        let mut x = 0;
        for (tag, text) in line {
            let style = match tag {
                Tag::Same => Style::new(),
                // Never only a colour, as in the version history.
                Tag::Removed => theme::removed().crossed_out(),
                Tag::Added => theme::added().underlined(),
            };
            put(buf, area, x, y, text, style);
            x += width(text);
        }
    }
}

/// A line cut into lines of `max` columns, after spaces where it can.
fn wrapped_line(line: &DiffLine, max: usize) -> Vec<DiffLine> {
    let tagged = |(tag, text): &(Tag, String)| {
        let tag = *tag;
        text.chars().map(move |c| (tag, c)).collect::<Vec<_>>()
    };
    let chars: Vec<(Tag, char)> = line.iter().flat_map(tagged).collect();
    let mut out = Vec::new();
    let mut from = 0;
    while from < chars.len() {
        let (mut to, mut wide, mut space) = (from, 0, None);
        while let Some((_, c)) = chars.get(to) {
            wide += width(c.encode_utf8(&mut [0; 4]));
            if wide > max && to > from {
                break;
            }
            to += 1;
            if *c == ' ' {
                space = Some(to);
            }
        }
        if to < chars.len() {
            to = space.unwrap_or(to);
        }
        let mut one = DiffLine::new();
        for &(tag, c) in &chars[from..to] {
            match one.last_mut() {
                Some((t, text)) if *t == tag => text.push(c),
                _ => one.push((tag, c.to_string())),
            }
        }
        out.push(one);
        from = to;
    }
    if out.is_empty() {
        out.push(DiffLine::new());
    }
    out
}

/// A page that is only read, laid out for `area`.
fn draw_text(buf: &mut Buffer, area: Rect, page: &Page, look: impl Fn(&Glyph) -> Style) {
    let ed = &page.editor;
    let rows = page.rows().iter().skip(page.scroll);
    for (y, row) in rows.take(usize::from(area.height)).enumerate() {
        let Some(line) = row.line() else { continue };
        let selected = ed.selection().range_in_block(ed.doc(), row.block);
        for d in &line.deco {
            put(buf, area, row.indent() + d.x, y, &d.text, d.look.style());
        }
        for seg in &line.segs {
            let mut x = row.indent() + seg.x;
            for g in &seg.glyphs {
                let mut style = look(g);
                if selected.is_some_and(|(a, z, _)| a <= g.start && g.start < z) {
                    style = style.patch(theme::selected());
                }
                put_glyph(buf, area, x, y, g, style);
                x += usize::from(g.width);
            }
        }
    }
}

/// Lays a page out for this part of the window. Returns where its text is: in the middle.
fn lay_out(page: &mut Page, area: Rect) -> Rect {
    let margin = if area.width > 40 { 2 } else { 1 };
    let room = area.width - 2 * margin;
    page.lay_out((usize::from(room), usize::from(area.height)));
    let w = column(page.width());
    Rect {
        x: area.x + margin + room.saturating_sub(w) / 2,
        width: w,
        ..area
    }
}

/// The terminal's cursor goes to the caret, if it is on screen.
fn put_cursor(f: &mut Frame<'_>, text: Rect, page: &Page) {
    if let Some((x, y)) = page.on_screen(page.editor.selection().head) {
        let x = text.x + column(x).min(text.width.saturating_sub(1));
        f.set_cursor_position((x, text.y + column(y)));
    }
}

fn put_glyph(buf: &mut Buffer, area: Rect, x: usize, y: usize, g: &Glyph, style: Style) {
    let mut one = [0; 4];
    let text = match &g.sym {
        Sym::Char(c) => &*c.encode_utf8(&mut one),
        Sym::Cluster(s) => s,
    };
    if g.width > 0 {
        put(buf, area, x, y, text, style);
    }
}

fn take_bottom(area: &mut Rect, rows: u16) -> Rect {
    let rows = rows.min(area.height.saturating_sub(1));
    area.height -= rows;
    Rect {
        y: area.bottom(),
        height: rows,
        ..*area
    }
}

fn centred(all: Rect, w: u16, h: u16) -> Rect {
    let (w, h) = (w.min(all.width), h.min(all.height));
    Rect {
        x: all.x + (all.width - w) / 2,
        y: all.y + (all.height - h) / 3,
        width: w,
        height: h,
    }
}

/// An empty box with a title. Returns the room in it.
fn frame(f: &mut Frame<'_>, area: Rect, title: &str) -> Rect {
    f.render_widget(Clear, area);
    let title = cut(&clean(title), usize::from(area.width).saturating_sub(4));
    let block = Block::bordered()
        .border_style(theme::border())
        .title(Span::styled(format!(" {title} "), theme::strong()));
    let inner = block.inner(area);
    f.render_widget(block, area);
    // A space at each side, when there is room.
    if inner.width > 20 {
        return Rect {
            x: inner.x + 1,
            width: inner.width - 2,
            ..inner
        };
    }
    inner
}

/// A field from column `x`, `room` columns wide, scrolled so that its caret shows. Returns the caret's
/// column.
fn draw_field(
    buf: &mut Buffer,
    area: Rect,
    x: usize,
    y: usize,
    room: usize,
    field: &Field,
) -> usize {
    let shown = |c: char| if field.secret { '•' } else { c };
    let chars: Vec<char> = field.text.chars().map(shown).collect();
    let w = |c: &[char]| width(&c.iter().collect::<String>());
    let caret = field.caret.min(chars.len());
    let mut from = 0;
    while from < caret && w(&chars[from..caret]) > room {
        from += 1;
    }
    let text: String = chars[from..].iter().collect();
    let cell = Rect {
        width: column(x + room + 1).min(area.width),
        ..area
    };
    put(buf, cell, x, y, &text, Style::new());
    (x + w(&chars[from..caret])).min(usize::from(area.width).saturating_sub(1))
}

fn draw_prompt(f: &mut Frame<'_>, p: &Prompt) {
    let all = f.area();
    let below = p.error.as_ref().unwrap_or(&p.hint);
    let style = if p.error.is_some() {
        theme::error()
    } else {
        theme::weak()
    };
    let w = 84.min(all.width);
    let text = wrapped(below, usize::from(w.saturating_sub(4)));
    let lines = if below.is_empty() {
        0
    } else {
        column(text.len())
    };
    let area = centred(all, w, 3 + lines);
    let inner = frame(f, area, &p.title);
    let room = usize::from(inner.width).saturating_sub(1);
    let x = draw_field(f.buffer_mut(), inner, 0, 0, room, &p.field);
    if inner.height > 1 {
        let rest = Rect {
            y: inner.y + 1,
            height: inner.height - 1,
            ..inner
        };
        put_lines(f.buffer_mut(), rest, &text, style);
    }
    f.set_cursor_position((inner.x + column(x), inner.y));
}

/// The `/` menu or the names after `[[`, under the caret or above it.
fn draw_popup(f: &mut Frame<'_>, area: Rect, text: Rect, page: &Page) {
    let Some(p) = page.popup.as_ref().filter(|p| p.is_shown()) else {
        return;
    };
    let Some((x, y)) = page.on_screen(p.at) else {
        return;
    };
    let y = text.y + column(y);
    let below = area.bottom().saturating_sub(y + 1);
    let above = y - area.y;
    let rows = column(p.entries.len()).min(8) + 2;
    let up = below < rows && above > below;
    let h = rows.min(if up { above } else { below });
    if h < 3 {
        return;
    }
    let widest = p
        .entries
        .iter()
        .map(|e| width(&e.label) + width(&e.detail) + 2);
    let w = column(widest.max().unwrap_or(0) + 2)
        .clamp(24, 70)
        .min(area.width);
    let popup = Rect {
        x: (text.x + column(x)).min(area.right() - w),
        y: if up { y - h } else { y + 1 },
        width: w,
        height: h,
    };
    f.render_widget(Clear, popup);
    let block = Block::bordered().border_style(theme::border());
    let inner = block.inner(popup);
    f.render_widget(block, popup);
    let height = usize::from(inner.height);
    let first = top_for(p.selected, 0, height);
    let w = usize::from(inner.width);
    for (y, (i, e)) in p
        .entries
        .iter()
        .enumerate()
        .skip(first)
        .take(height)
        .enumerate()
    {
        let style = if i == p.selected {
            theme::selected()
        } else {
            Style::new()
        };
        let label = cut(&e.label, w);
        let detail = cut(&e.detail, w.saturating_sub(width(&label) + 1));
        let buf = f.buffer_mut();
        put(buf, inner, 0, y, &" ".repeat(w), style);
        put(buf, inner, 0, y, &label, style);
        let weak = style.patch(theme::weak());
        put(
            buf,
            inner,
            w.saturating_sub(width(&detail)),
            y,
            &detail,
            weak,
        );
    }
}
