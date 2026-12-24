//! Version history (`Ctrl+Shift+Y`): the earlier versions of the open document in a side panel, by day and
//! time, and in place of the page what changed between the chosen one and the document as it is now. Up and
//! Down move between versions, Escape closes. Versions are listed and compared on background threads, so a
//! long document doesn't hold up the window.

use std::collections::HashSet;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use chrono::{DateTime, Datelike as _, Local, NaiveDate};
use egui::text::LayoutJob;
use egui::{
    Button, Color32, Context, EventFilter, Key, Label, Modifiers, RichText, Sense, Stroke, Ui, vec2,
};
use feuillet_core::diff::{self, Hunk, Tag};
use feuillet_core::{BlockKind, Document};
use feuillet_store::{History, Version};

use crate::i18n::tr;
use crate::theme::Tokens;

/// Unchanged lines shown around a change.
const CONTEXT: usize = 3;
/// Unchanged stretches shorter than this are shown whole.
const COLLAPSE_MIN: usize = 4;
/// Lines of a comparison shown at first, and added by "Show more".
const PAGE: usize = 300;

/// What the user asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Close,
    Restore(Version),
    /// Delete every version of this document (confirmed).
    Delete,
}

/// What changed in a version, in words, compared with the one before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Words {
    /// The first version: the words it has.
    First(usize),
    Changed {
        added: usize,
        removed: usize,
    },
    Unreadable,
}

#[derive(Debug)]
enum Found {
    Versions(Vec<Version>),
    Failed(String),
    Words(usize, Words),
}

/// A line of a comparison.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Line {
    /// An unchanged line shown as context.
    Same(String),
    /// Unchanged lines left out until asked for.
    Hidden(Vec<String>),
    Changed(Vec<(Tag, String)>),
}

#[derive(Debug)]
struct Request {
    version: Version,
    /// The document as it is now, and its revision.
    rev: u64,
    now: Arc<String>,
}

#[derive(Debug)]
struct Comparison {
    version: Version,
    rev: u64,
    lines: Result<Vec<Line>, String>,
}

#[derive(Debug)]
pub struct HistoryView {
    /// The history and the document it is of; `None` when none is kept (the sample document).
    source: Option<(History, PathBuf)>,
    /// Newest first, once listed.
    versions: Option<Vec<(Version, Option<Words>)>>,
    listing: Option<Receiver<Found>>,
    selected: usize,
    comparing: Option<(Sender<Request>, Receiver<Comparison>)>,
    /// The last comparison asked for: version and document revision.
    asked: Option<(Version, u64)>,
    shown: Option<Comparison>,
    /// Hidden stretches the user opened, and how many lines are shown.
    opened: HashSet<usize>,
    limit: usize,
    confirm_delete: bool,
    /// Give keyboard focus to the selected version, or to the confirmation.
    focus_pending: bool,
    error: Option<String>,
}

impl HistoryView {
    pub fn new(source: Option<(History, PathBuf)>) -> Self {
        Self {
            source,
            versions: None,
            listing: None,
            selected: 0,
            comparing: None,
            asked: None,
            shown: None,
            opened: HashSet::new(),
            limit: PAGE,
            confirm_delete: false,
            focus_pending: true,
            error: None,
        }
    }

    /// Asks whether to delete the document's history.
    pub fn ask_to_delete(&mut self) {
        self.confirm_delete = self.source.is_some();
        self.focus_pending = true;
    }

    pub fn set_error(&mut self, error: String) {
        self.error = Some(error);
    }

    /// The history was deleted: start again from an empty list.
    pub fn deleted(&mut self) {
        *self = Self::new(self.source.take());
    }

    fn version(&self) -> Option<Version> {
        let (v, _) = self.versions.as_ref()?.get(self.selected)?;
        Some(*v)
    }

    fn select(&mut self, i: usize) {
        self.selected = i;
        self.focus_pending = true;
        self.error = None;
    }

    /// Whether the chosen version is known to differ from the document.
    fn differs(&self, rev: u64) -> bool {
        self.shown.as_ref().is_some_and(|c| {
            Some(c.version) == self.version()
                && c.rev == rev
                && c.lines.as_ref().is_ok_and(|l| !l.is_empty())
        })
    }

    /// Starts the background work that is due and collects what is ready.
    fn update(&mut self, ctx: &Context, doc: &Document) {
        let Some((history, path)) = &self.source else {
            self.versions = Some(Vec::new());
            return;
        };
        if self.versions.is_none() && self.listing.is_none() {
            let (tx, rx) = channel();
            let (history, path, ctx) = (history.clone(), path.clone(), ctx.clone());
            let started = background(move || list(&history, &path, &tx, &ctx));
            match started {
                Ok(()) => self.listing = Some(rx),
                Err(e) => {
                    self.error = Some(e.to_string());
                    self.versions = Some(Vec::new());
                }
            }
        }
        for found in self.listing.iter().flat_map(Receiver::try_iter) {
            match (found, &mut self.versions) {
                (Found::Versions(v), all) => {
                    *all = Some(v.into_iter().map(|v| (v, None)).collect());
                    self.focus_pending = true;
                }
                (Found::Failed(e), all) => {
                    self.error = Some(e);
                    *all = Some(Vec::new());
                }
                (Found::Words(i, w), Some(all)) => {
                    if let Some(row) = all.get_mut(i) {
                        row.1 = Some(w);
                    }
                }
                (Found::Words(..), None) => {}
            }
        }

        let rev = doc.revision();
        if let Some(version) = self.version()
            && self.asked != Some((version, rev))
        {
            self.asked = Some((version, rev));
            if self.comparing.is_none() {
                let (tx, requests) = channel();
                let (results, rx) = channel();
                let (history, path, ctx) = (history.clone(), path.clone(), ctx.clone());
                match background(move || compare(&history, &path, &requests, &results, &ctx)) {
                    Ok(()) => self.comparing = Some((tx, rx)),
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
            if let Some((tx, _)) = &self.comparing {
                let now = Arc::new(feuillet_md::write(doc));
                let _ = tx.send(Request { version, rev, now });
            }
        }
        for c in self.comparing.iter().flat_map(|(_, rx)| rx.try_iter()) {
            if self.asked == Some((c.version, c.rev)) {
                self.opened.clear();
                self.limit = PAGE;
                self.shown = Some(c);
            }
        }
    }

    /// The side panel. `keys`: whether keys are for this panel (no menu is open over it).
    pub fn show_list(&mut self, ui: &mut Ui, doc: &Document, keys: bool) -> Option<Action> {
        self.update(ui.ctx(), doc);
        let mut action = None;
        let escape = keys && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        ui.horizontal(|ui| {
            ui.strong(tr("Version history"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let close = ui.button(tr("Close")).on_hover_text(tr("Close (Esc)"));
                if close.clicked() {
                    action = Some(Action::Close);
                }
            });
        });
        ui.separator();
        if let Some(e) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        if self.confirm_delete {
            ui.label(tr(
                "Delete every earlier version of this document? This can't be undone. The document itself \
                 stays as it is.",
            ));
            ui.horizontal(|ui| {
                let keep = ui.button(tr("Keep the history"));
                if std::mem::take(&mut self.focus_pending) {
                    keep.request_focus();
                }
                let delete = ui.button(tr("Delete the history"));
                if delete.clicked() {
                    action = Some(Action::Delete);
                }
                if keep.clicked() || delete.clicked() || escape {
                    self.confirm_delete = false;
                    self.focus_pending = true;
                }
            });
            ui.separator();
        } else if escape {
            action = Some(Action::Close);
        }

        let Some(versions) = &self.versions else {
            ui.label(RichText::new(tr("Looking for earlier versions…")).weak());
            return action;
        };
        if versions.is_empty() {
            let text = if self.source.is_some() {
                tr("No earlier versions yet. Feuillet keeps one every few minutes while you edit.")
            } else {
                tr("No history is kept for this document.")
            };
            ui.label(RichText::new(text).weak());
            return action;
        }
        if !self.confirm_delete {
            ui.horizontal_wrapped(|ui| {
                let can = self.differs(doc.revision());
                let restore = ui
                    .add_enabled(can, Button::new(tr("Restore this version")))
                    .on_hover_text(tr("The present text is kept in the history first."));
                if restore.clicked() {
                    action = self.version().map(Action::Restore);
                }
                if ui.button(tr("Delete the history…")).clicked() {
                    self.ask_to_delete();
                }
            });
            ui.add_space(4.0);
        }
        let chosen = self.rows(ui, keys);
        if let Some(i) = chosen {
            self.select(i);
            ui.ctx().request_repaint();
        }
        action
    }

    /// The versions under their days; returns the one the user moved to.
    fn rows(&mut self, ui: &mut Ui, keys: bool) -> Option<usize> {
        let versions = self.versions.as_deref().unwrap_or_default();
        let today = Local::now().date_naive();
        let mut chosen = None;
        let mut day = None;
        let focus = !self.confirm_delete && std::mem::take(&mut self.focus_pending);
        let mut listening = keys && ui.memory(|m| m.focused().is_none());
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for (i, (v, words)) in versions.iter().enumerate() {
                    let (date, time) = local(v);
                    if day != Some(date) {
                        day = Some(date);
                        ui.add_space(6.0);
                        ui.label(RichText::new(day_name(date, today)).strong());
                    }
                    let on = i == self.selected;
                    let text = match words {
                        Some(w) => format!("{time}   {}", describe(*w)),
                        None => time,
                    };
                    // One stop for Tab: the chosen version. The arrows move between them.
                    let sense = if on { Sense::click() } else { Sense::CLICK };
                    let r = ui.add(Button::selectable(on, text).sense(sense));
                    ui.ctx().accesskit_node_builder(r.id, |n| {
                        n.set_role(egui::accesskit::Role::ListItem);
                        n.set_selected(on);
                    });
                    if on && focus {
                        r.request_focus();
                        r.scroll_to_me(None);
                    }
                    if on && r.has_focus() {
                        listening = keys;
                        let filter = EventFilter {
                            vertical_arrows: true,
                            ..EventFilter::default()
                        };
                        ui.memory_mut(|m| m.set_focus_lock_filter(r.id, filter));
                    }
                    if r.clicked() {
                        chosen = Some(i);
                    }
                }
            });
        if listening {
            let last = versions.len() - 1;
            for (key, to) in [
                (Key::ArrowDown, (self.selected + 1).min(last)),
                (Key::ArrowUp, self.selected.saturating_sub(1)),
                (Key::Home, 0),
                (Key::End, last),
            ] {
                if ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                    chosen = Some(to);
                }
            }
        }
        chosen
    }

    /// The comparison, in place of the page.
    pub fn show_changes(&mut self, ui: &mut Ui, tokens: &Tokens, doc: &Document) {
        let Some(version) = self.version() else {
            return;
        };
        let full = ui.available_width();
        let width = (full - 2.0 * tokens.page_margin).clamp(120.0, tokens.page_width);
        let left = ((full - width) / 2.0).max(0.0);
        let rev = doc.revision();
        // The last comparison stays up while a newer one is made, unless it is of another version.
        let shown = self.shown.as_ref().filter(|c| c.version == version);
        egui::ScrollArea::vertical()
            .id_salt(("feuillet-changes", version))
            .auto_shrink(false)
            .show(ui, |ui| {
                for (key, by) in [(Key::PageDown, -0.9), (Key::PageUp, 0.9)] {
                    if ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                        ui.scroll_with_delta(vec2(0.0, by * ui.clip_rect().height()));
                    }
                }
                ui.horizontal_top(|ui| {
                    ui.add_space(left);
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        ui.add_space(tokens.page_margin);
                        let (date, time) = local(&version);
                        let day = day_name(date, Local::now().date_naive());
                        ui.label(
                            RichText::new(format!("{day} {time}"))
                                .strong()
                                .color(tokens.text),
                        );
                        let lines = match shown.map(|c| &c.lines) {
                            None => {
                                ui.label(RichText::new(tr("Comparing…")).color(tokens.muted));
                                return;
                            }
                            Some(Err(e)) => {
                                let e = format!("{}: {e}", tr("This version can't be read"));
                                ui.colored_label(ui.visuals().error_fg_color, e);
                                return;
                            }
                            Some(Ok(lines)) => lines,
                        };
                        if lines.is_empty() {
                            let same = tr("This version is the same as the document now.");
                            ui.label(RichText::new(same).color(tokens.muted));
                            return;
                        }
                        legend(
                            ui,
                            tokens,
                            tr("− removed since then"),
                            tr("+ added since then"),
                        );
                        ui.add_space(12.0);
                        let more =
                            show_lines(ui, tokens, width, lines, &mut self.opened, self.limit);
                        if more && ui.button(tr("Show more changes")).clicked() {
                            self.limit += PAGE;
                        }
                        ui.add_space(tokens.page_margin);
                    });
                });
            });
        if self.asked != Some((version, rev)) {
            ui.ctx().request_repaint();
        }
    }
}

fn background(work: impl FnOnce() + Send + 'static) -> io::Result<()> {
    std::thread::Builder::new()
        .name("history".to_owned())
        .spawn(work)
        .map(drop)
}

/// Lists the versions, then counts what changed in each. Stops when nobody listens any more.
fn list(history: &History, path: &std::path::Path, tx: &Sender<Found>, ctx: &Context) {
    let send = |found| {
        let listening = tx.send(found).is_ok();
        ctx.request_repaint();
        listening
    };
    let versions = match history.versions(path) {
        Ok(v) => v,
        Err(e) => {
            send(Found::Failed(e.to_string()));
            return;
        }
    };
    if !send(Found::Versions(versions.clone())) {
        return;
    }
    let read = |i: usize| versions.get(i).map(|v| history.read(path, v).ok());
    let mut text = read(0);
    for i in 0..versions.len() {
        let before = read(i + 1);
        let words = match (&text, &before) {
            (Some(Some(t)), None) => Words::First(diff::count_words("", t).0),
            (Some(Some(t)), Some(Some(b))) => {
                let (added, removed) = diff::count_words(b, t);
                Words::Changed { added, removed }
            }
            _ => Words::Unreadable,
        };
        if !send(Found::Words(i, words)) {
            return;
        }
        text = before;
    }
}

/// Answers comparison requests until the view is closed; only the latest one waiting counts.
fn compare(
    history: &History,
    path: &std::path::Path,
    requests: &Receiver<Request>,
    results: &Sender<Comparison>,
    ctx: &Context,
) {
    while let Ok(first) = requests.recv() {
        let Request { version, rev, now } = requests.try_iter().last().unwrap_or(first);
        let lines = history
            .read(path, &version)
            // Both sides in Feuillet's own form: what restoring would change, and nothing else.
            .map(|old| changed_lines(&feuillet_md::write(&feuillet_md::read(&old)), &now))
            .map_err(|e| e.to_string());
        let result = Comparison {
            version,
            rev,
            lines,
        };
        if results.send(result).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

/// The comparison of two texts as lines to show; none when they are the same.
pub(crate) fn changed_lines(old: &str, new: &str) -> Vec<Line> {
    let hunks = diff::compare(old, new);
    let count = hunks.len();
    if !hunks.iter().any(|h| matches!(h, Hunk::Changed(_))) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, h) in hunks.into_iter().enumerate() {
        match h {
            Hunk::Same(text) => {
                let lines: Vec<String> = text.lines().map(str::to_owned).collect();
                let before = if i == 0 { 0 } else { CONTEXT };
                let tail = if i + 1 == count { 0 } else { CONTEXT };
                if lines.len() < before + tail + COLLAPSE_MIN {
                    out.extend(lines.into_iter().map(Line::Same));
                    continue;
                }
                let mut head = lines;
                let mut hidden = head.split_off(before);
                let last = hidden.split_off(hidden.len() - tail);
                out.extend(head.into_iter().map(Line::Same));
                out.push(Line::Hidden(hidden));
                out.extend(last.into_iter().map(Line::Same));
            }
            Hunk::Changed(pieces) => {
                let mut line: Vec<(Tag, String)> = Vec::new();
                for (tag, text) in pieces {
                    let mut parts = text.split('\n');
                    if let Some(first) = parts.next()
                        && !first.is_empty()
                    {
                        line.push((tag, first.to_owned()));
                    }
                    for part in parts {
                        out.push(Line::Changed(std::mem::take(&mut line)));
                        if !part.is_empty() {
                            line.push((tag, part.to_owned()));
                        }
                    }
                }
                if !line.is_empty() {
                    out.push(Line::Changed(line));
                }
            }
        }
    }
    out
}

/// What the colours and signs of the comparison mean.
pub(crate) fn legend(ui: &mut Ui, tokens: &Tokens, removed: &str, added: &str) {
    ui.horizontal_wrapped(|ui| {
        for (tag, text) in [(Tag::Removed, removed), (Tag::Added, added)] {
            let mut job = LayoutJob::default();
            job.append(text, 0.0, format(tokens, tag));
            ui.label(job);
        }
    });
}

fn format(tokens: &Tokens, tag: Tag) -> egui::TextFormat {
    let mut f = tokens.format(&BlockKind::Paragraph, &[]);
    match tag {
        Tag::Same => {}
        Tag::Removed => {
            f.color = tokens.diff_removed;
            f.background = tokens.diff_removed_bg;
            f.strikethrough = Stroke::new(1.0, tokens.diff_removed);
        }
        Tag::Added => {
            f.color = tokens.diff_added;
            f.background = tokens.diff_added_bg;
            f.underline = Stroke::new(1.0, tokens.diff_added);
        }
    }
    f
}

/// Draws lines up to `limit`; returns whether there are more.
pub(crate) fn show_lines(
    ui: &mut Ui,
    tokens: &Tokens,
    width: f32,
    lines: &[Line],
    opened: &mut HashSet<usize>,
    limit: usize,
) -> bool {
    let mut drawn = 0;
    let same = |ui: &mut Ui, text: &str| {
        let mut f = format(tokens, Tag::Same);
        f.color = tokens.muted;
        let mut job = LayoutJob::default();
        job.append(text, 0.0, f);
        line(ui, tokens, width, " ", tokens.muted, job, None);
    };
    for (i, l) in lines.iter().enumerate() {
        if drawn >= limit {
            return true;
        }
        drawn += 1;
        match l {
            Line::Same(text) => same(ui, text),
            Line::Hidden(texts) if opened.contains(&i) => {
                for (n, text) in texts.iter().enumerate() {
                    if n > 0 && drawn >= limit {
                        return true;
                    }
                    drawn += 1;
                    same(ui, text);
                }
            }
            Line::Hidden(texts) => {
                let text = format!("{} ({})", tr("Show unchanged lines"), texts.len());
                if ui.small_button(text).clicked() {
                    opened.insert(i);
                }
            }
            Line::Changed(pieces) => {
                let has = |t: Tag| pieces.iter().any(|(tag, _)| *tag == t);
                let (sign, color, name) = match (has(Tag::Same), has(Tag::Removed), has(Tag::Added))
                {
                    (false, true, false) => ("−", tokens.diff_removed, tr("Removed")),
                    (false, false, true) => ("+", tokens.diff_added, tr("Added")),
                    (true, false, false) => (" ", tokens.muted, tr("Unchanged")),
                    _ => ("±", tokens.text, tr("Changed")),
                };
                let mut job = LayoutJob::default();
                let mut spoken = format!("{name}: ");
                for (tag, text) in pieces {
                    job.append(text, 0.0, format(tokens, *tag));
                    match tag {
                        Tag::Removed if sign == "±" => {
                            spoken.push_str(&format!("[{}: {text}]", tr("removed")));
                        }
                        Tag::Added if sign == "±" => {
                            spoken.push_str(&format!("[{}: {text}]", tr("added")));
                        }
                        _ => spoken.push_str(text),
                    }
                }
                line(ui, tokens, width, sign, color, job, Some(spoken));
            }
        }
    }
    false
}

/// One line: its sign in the margin, its text, and what a screen reader says instead of the colours.
fn line(
    ui: &mut Ui,
    tokens: &Tokens,
    width: f32,
    sign: &str,
    color: Color32,
    mut job: LayoutJob,
    spoken: Option<String>,
) {
    if job.text.trim().is_empty() {
        ui.add_space(tokens.block_gap);
        return;
    }
    let gutter = tokens.quote_indent;
    job.wrap.max_width = width - gutter;
    let r = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let galley = ui.fonts_mut(|f| {
            f.layout_job(LayoutJob::simple_singleline(
                sign.to_owned(),
                tokens.font(&BlockKind::Paragraph),
                color,
            ))
        });
        let (rect, _) = ui.allocate_exact_size(vec2(gutter, galley.size().y), Sense::hover());
        ui.painter().galley(rect.min, galley, color);
        ui.add(Label::new(job).wrap())
    });
    if let Some(spoken) = spoken {
        ui.ctx()
            .accesskit_node_builder(r.inner.id, |n| n.set_value(spoken));
    }
}

/// A version's date and time of day here.
fn local(v: &Version) -> (NaiveDate, String) {
    let time: DateTime<Local> = DateTime::from_timestamp_millis(v.millis())
        .unwrap_or_default()
        .with_timezone(&Local);
    (time.date_naive(), time.format("%H:%M").to_string())
}

fn describe(words: Words) -> String {
    match words {
        Words::First(n) => format!("{}, {n} {}", tr("first version"), tr("words")),
        Words::Changed {
            added: 0,
            removed: 0,
        } => tr("no words changed").to_owned(),
        Words::Changed { added, removed: 0 } => format!("+{added} {}", tr("words")),
        Words::Changed { added: 0, removed } => format!("−{removed} {}", tr("words")),
        Words::Changed { added, removed } => format!("+{added} −{removed} {}", tr("words")),
        Words::Unreadable => tr("can't be read").to_owned(),
    }
}

/// "Today", "Yesterday", "Monday 14 December", or with its year when it isn't this one.
pub fn day_name(date: NaiveDate, today: NaiveDate) -> String {
    if date == today {
        return tr("Today").to_owned();
    }
    if Some(date) == today.pred_opt() {
        return tr("Yesterday").to_owned();
    }
    let weekday = [
        tr("Monday"),
        tr("Tuesday"),
        tr("Wednesday"),
        tr("Thursday"),
        tr("Friday"),
        tr("Saturday"),
        tr("Sunday"),
    ][date.weekday().num_days_from_monday() as usize];
    let month = [
        tr("January"),
        tr("February"),
        tr("March"),
        tr("April"),
        tr("May"),
        tr("June"),
        tr("July"),
        tr("August"),
        tr("September"),
        tr("October"),
        tr("November"),
        tr("December"),
    ][date.month0() as usize];
    let year = if date.year() == today.year() {
        String::new()
    } else {
        format!(" {}", date.year())
    };
    // Languages differ in what goes between them.
    let day = tr("{weekday} {day} {month}")
        .replace("{weekday}", weekday)
        .replace("{day}", &date.day().to_string())
        .replace("{month}", month);
    format!("{day}{year}")
}
