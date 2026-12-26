//! Completion under the caret while typing a link: `[[` lists the library's documents, `[[Note#` the
//! headings and named blocks of one, `@` the figures, tables, equations and sections of this document.
//! Keys as in the `/` menu: arrows move, Enter or Tab chooses, Escape closes.

use feuillet_core::citations;
use feuillet_core::props::Value;
use feuillet_interop::bibliography::{self, Work};
use feuillet_store::relink::between;
use std::path::Path;
use std::sync::Arc;

use egui::{Area, Frame, Key, Modifiers, Order, RichText, Ui, vec2};
use feuillet_core::anchors::{self, anchors};
use feuillet_core::inline::{self, Token};
use feuillet_core::numbering::label_of;
use feuillet_core::{BlockKind, Mark, Pos, spans};
use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

use super::layout::shown;
use super::{EditorView, Request};
use crate::i18n::tr;
use crate::theme::Tokens;

/// Entries listed at most.
const MAX_ITEMS: usize = 50;
/// A query longer than this isn't one.
const MAX_QUERY: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// After `[[`.
    Link,
    /// After `@`.
    Reference,
}

impl Kind {
    fn opener(self) -> &'static str {
        match self {
            Kind::Link => "[[",
            Kind::Reference => "@",
        }
    }
}

/// An entry of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Item {
    label: String,
    detail: String,
    /// What it writes in place of the typed text.
    source: String,
    /// The document to create, named so.
    create: Option<String>,
    /// The key of the work it cites, instead of `source`.
    cite: Option<String>,
}

/// What the entries were made for: the query, the state of the library, the revision of the document.
type Asked = (String, u64, u64);

/// The open list.
#[derive(Debug)]
pub(super) struct Complete {
    kind: Kind,
    /// Where the `[[` or `@` is.
    at: Pos,
    selected: usize,
    /// Escape closed it: it stays closed for this link.
    dismissed: bool,
    items: Option<(Asked, Arc<Vec<Item>>)>,
}

/// The entries matching `query`, best first; all in order for an empty query. `text` is what is searched.
fn ranked<T>(all: impl Iterator<Item = T>, query: &str, text: impl Fn(&T) -> String) -> Vec<T> {
    matching(all, query, AtomKind::Fuzzy, text)
}

fn matching<T>(
    all: impl Iterator<Item = T>,
    query: &str,
    how: AtomKind,
    text: impl Fn(&T) -> String,
) -> Vec<T> {
    let pattern = Pattern::new(query, CaseMatching::Ignore, Normalization::Smart, how);
    if pattern.atoms.is_empty() {
        return all.take(MAX_ITEMS).collect();
    }
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut buf = Vec::new();
    let mut found: Vec<(u32, T)> = all
        .filter_map(|t| {
            let hay = text(&t);
            let score = pattern.score(Utf32Str::new(&hay, &mut buf), &mut matcher)?;
            Some((score, t))
        })
        .collect();
    // The sort is stable: ties keep the list order.
    found.sort_by_key(|(s, _)| std::cmp::Reverse(*s));
    found.truncate(MAX_ITEMS);
    found.into_iter().map(|(_, t)| t).collect()
}

/// The start of a block's text, on one line.
fn excerpt(text: &str) -> String {
    let line: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= 60 {
        return line;
    }
    line.chars().take(60).chain(['…']).collect()
}

impl EditorView {
    /// The link or reference being typed at the caret: its kind and where it starts.
    fn typing_link(&self) -> Option<(Kind, Pos)> {
        let sel = self.editor.selection();
        let b = self.editor.doc().get(sel.head.block)?;
        if !sel.is_caret() || !b.kind.is_text() {
            return None;
        }
        let before: Vec<char> = b.text.chars().take(sel.head.offset).collect();
        // Not in code, nor in a finished element; one cut short by an edit is being typed again.
        let free = |i: usize| {
            let marks = spans::marks_at(&b.spans, i);
            !marks
                .iter()
                .any(|m| matches!(m, Mark::Code | Mark::Link(_)))
                && !inline::tokens(b).iter().any(|f| {
                    matches!(
                        f.token,
                        Token::Wiki(_) | Token::Image { .. } | Token::Math { .. }
                    ) && (f.start..f.end).contains(&i)
                })
        };
        let from = before.len().saturating_sub(MAX_QUERY);
        // The nearest `[[` with nothing after it that ends a link's target.
        let open = (from + 1..before.len())
            .rev()
            .take_while(|&i| !"]|\n\t".contains(before[i]))
            .find(|&i| before[i] == '[' && before[i - 1] == '[');
        if let Some(i) = open
            && free(i)
        {
            return Some((Kind::Link, Pos::new(b.id, i - 1)));
        }
        let at = (from..before.len())
            .rev()
            .take_while(|&i| before[i] == '@' || is_label_char(before[i]))
            .find(|&i| before[i] == '@')?;
        let word_before = at > 0 && before[at - 1].is_alphanumeric();
        (!word_before && free(at)).then_some((Kind::Reference, Pos::new(b.id, at)))
    }

    /// After typing: opens the list when a link is being typed.
    pub(super) fn update_completion(&mut self) {
        let Some((kind, at)) = self.typing_link() else {
            self.complete = None;
            return;
        };
        let open = self.complete.as_ref().map(|c| (c.kind, c.at));
        if open != Some((kind, at)) {
            self.complete = Some(Complete {
                kind,
                at,
                selected: 0,
                dismissed: false,
                items: None,
            });
        }
    }

    /// The text typed after the opener, or `None` when the caret has left it.
    fn completion_query(&self) -> Option<String> {
        let c = self.complete.as_ref().filter(|c| !c.dismissed)?;
        let head = self.editor.selection().head;
        if self.typing_link() != Some((c.kind, c.at)) {
            return None;
        }
        let from = c.at.offset + c.kind.opener().len();
        let text = &self.editor.doc().get(c.at.block)?.text;
        let len = head.offset.checked_sub(from)?;
        Some(text.chars().skip(from).take(len).collect())
    }

    /// The entries of the open list; empty when it is closed.
    fn completions(&mut self) -> Arc<Vec<Item>> {
        let Some(query) = self.completion_query() else {
            return Arc::default();
        };
        let key = (query, self.links.rev(), self.editor.doc().revision());
        let Some(c) = &self.complete else {
            return Arc::default();
        };
        if let Some((k, items)) = &c.items
            && *k == key
        {
            return Arc::clone(items);
        }
        let items = Arc::new(match c.kind {
            Kind::Reference => self.references(&key.0),
            Kind::Link => match key.0.split_once('#') {
                Some((target, anchor)) => self.link_anchors(target, anchor),
                None => self.documents(&key.0),
            },
        });
        if let Some(c) = &mut self.complete {
            if c.items.as_ref().is_none_or(|(k, _)| k.0 != key.0) {
                c.selected = 0;
            }
            c.items = Some((key, Arc::clone(&items)));
        }
        items
    }

    fn documents(&self, query: &str) -> Vec<Item> {
        let Some(index) = self.links.index() else {
            return Vec::new();
        };
        let from = self.links.path();
        let others = index
            .docs()
            .iter()
            .filter(|d| Some(d.path.as_path()) != from)
            .map(|d| {
                let folder = d
                    .path
                    .parent()
                    .and_then(|p| p.strip_prefix(index.root()).ok());
                let folder = folder.map(|f| f.display().to_string()).unwrap_or_default();
                (d, folder)
            });
        let mut items: Vec<Item> = ranked(others, query, |(d, folder)| {
            let title = d.title.as_deref().unwrap_or_default();
            format!("{} {title} {folder}", d.name)
        })
        .into_iter()
        .filter_map(|(d, folder)| {
            let title = d.title.as_ref().filter(|t| **t != d.name);
            let detail = [title.map(String::as_str), Some(folder.as_str())];
            let detail: Vec<&str> = detail
                .into_iter()
                .flatten()
                .filter(|s| !s.is_empty())
                .collect();
            Some(Item {
                label: d.name.clone(),
                detail: detail.join(" · "),
                source: format!("[[{}]]", index.link_name(&d.path, from)?),
                create: None,
                cite: None,
            })
        })
        .collect();
        let name = query.trim();
        if items.is_empty()
            && !name.is_empty()
            && self.links.resolve(name).is_none()
            && index.new_path(name, from).is_some()
        {
            items.push(Item {
                label: format!("{} “{name}”", tr("Create")),
                detail: tr("new document").to_owned(),
                source: format!("[[{name}]]"),
                create: Some(name.to_owned()),
                cite: None,
            });
        }
        items
    }

    fn link_anchors(&self, target: &str, query: &str) -> Vec<Item> {
        let doc = self.editor.doc();
        // The document linked to, when it isn't this one.
        let other = match self.links.resolve(target) {
            _ if target.trim().is_empty() => None,
            Some((_, true)) => None,
            Some((d, false)) => Some(Arc::clone(d)),
            None => return Vec::new(),
        };
        let list = other
            .as_ref()
            .map_or_else(|| anchors(doc), |d| d.anchors.clone());
        let text = |i: usize| match &other {
            Some(d) => d.blocks.get(i).cloned(),
            None => doc.blocks().get(i).map(|b| b.text.clone()),
        };
        let (blocks_only, query) = match query.strip_prefix('^') {
            Some(q) => (true, q),
            None => (false, query),
        };
        let items = list
            .iter()
            .filter(|a| !(blocks_only && a.level.is_some()))
            .filter_map(|a| {
                let (label, detail, name) = match a.level {
                    Some(level) => (
                        a.name.clone(),
                        format!("{} {level}", tr("Heading")),
                        anchors::link_text(&a.name),
                    ),
                    None => {
                        let id = format!("^{}", a.name);
                        let text = text(a.block).unwrap_or_default();
                        let text = text
                            .trim_end()
                            .strip_suffix(&id)
                            .unwrap_or(&text)
                            .to_owned();
                        (excerpt(&text), id.clone(), id)
                    }
                };
                (!name.is_empty()).then(|| Item {
                    label,
                    detail,
                    source: format!("[[{}#{name}]]", target.trim()),
                    create: None,
                    cite: None,
                })
            });
        ranked(items, query, |i| format!("{} {}", i.label, i.detail))
    }

    fn references(&self, query: &str) -> Vec<Item> {
        let doc = self.editor.doc();
        let items = self.numbers().labels().into_iter().map(|(label, _)| {
            let block = doc
                .blocks()
                .iter()
                .find(|b| label_of(b).as_deref() == Some(label));
            let caption = match block.map(|b| (&b.kind, &b.text)) {
                Some((BlockKind::Table(t), _)) => t.caption.clone(),
                // A section's reference is its title already.
                Some((BlockKind::Heading(_), _)) | None => String::new(),
                Some((_, text)) => excerpt(text),
            };
            let token = Token::Ref {
                label: label.to_owned(),
            };
            let mut text = shown(&token, self.numbers());
            if !caption.is_empty() {
                text = format!("{text} — {caption}");
            }
            Item {
                label: text,
                detail: format!("@{label}"),
                source: format!("@{label}"),
                create: None,
                cite: None,
            }
        });
        let mut items = ranked(items, query, |i| format!("{} {}", i.detail, i.label));
        let works = self.works(query);
        let at = self.complete.as_ref().map(|c| c.at);
        let before = at.and_then(|at| Some(self.around(at, at)?.0));
        if before.is_some_and(|b| citations::in_brackets(&b)) {
            items.splice(0..0, works);
        } else {
            items.extend(works);
        }
        items
    }

    /// The text of a block before `from` and after `to`.
    fn around(&self, from: Pos, to: Pos) -> Option<(String, String)> {
        let text = &self.editor.doc().get(from.block)?.text;
        let before = text.chars().take(from.offset).collect();
        Some((before, text.chars().skip(to.offset).collect()))
    }

    /// The works of the bibliography. Only what holds the typed text itself: `@word` may be no citation.
    fn works(&self, query: &str) -> Vec<Item> {
        let works = self.links.bibliography().works().iter();
        let found = matching(works, query, AtomKind::Substring, |w| {
            format!("{} {} {}", w.key, w.name(), w.title)
        });
        let item = |w: &Work| Item {
            label: w.name(),
            detail: format!("{} · @{}", w.title, w.key),
            source: String::new(),
            create: None,
            cite: Some(w.key.clone()),
        };
        found.into_iter().map(item).collect()
    }

    /// *Insert citation…*: asks for the bibliography when the document names none, then lists its works.
    pub(super) fn insert_citation(&mut self, now: f64) {
        if !bibliography::is_named(self.editor.doc()) && !self.choose_bibliography(now) {
            return;
        }
        if let Some(p) = self.links.bibliography().problems.first() {
            self.notice = Some(feuillet_interop::problem_text(p));
        }
        if self.editor.begin_citation(now) {
            self.after_edit();
            self.update_completion();
        } else {
            self.notice = Some(tr("A citation can't go here.").to_owned());
        }
        self.refocus = true;
    }

    /// Returns whether the document names a bibliography now.
    fn choose_bibliography(&mut self, now: f64) -> bool {
        let Some(dir) = self.pictures.dir().map(Path::to_path_buf) else {
            self.notice = Some(tr("This document has no file yet.").to_owned());
            return false;
        };
        let Some(file) = self.desk.pick_bibliography(&dir) else {
            return false;
        };
        let library = self.links.index().map(|i| i.root().to_path_buf());
        let inside = file.starts_with(&dir) || library.is_some_and(|l| file.starts_with(l));
        let Some(name) = between(&dir, &file).filter(|_| inside) else {
            let text = tr("The bibliography must be in the document's folder or in the library.");
            self.notice = Some(text.to_owned());
            return false;
        };
        let set = self
            .editor
            .set_property("bibliography", &Value::Text(name), now);
        if let Err(e) = &set {
            self.notice = Some(e.to_string());
        }
        set.is_ok()
    }

    /// Keys for the open list. Returns true when the key was used.
    pub(super) fn completion_key(&mut self, key: Key, m: Modifiers, now: f64) -> bool {
        if self.complete.is_none() || !m.is_none() {
            return false;
        }
        let items = self.completions();
        let n = items.len();
        let Some(c) = self.complete.as_mut().filter(|_| n > 0) else {
            return false;
        };
        match key {
            Key::ArrowDown => c.selected = (c.selected + 1) % n,
            Key::ArrowUp => c.selected = (c.selected + n - 1) % n,
            Key::Enter | Key::Tab => {
                let item = items[c.selected.min(n - 1)].clone();
                self.accept_completion(&item, now);
            }
            Key::Escape => c.dismissed = true,
            _ => return false,
        }
        true
    }

    /// Typing `#` after part of a name takes the highlighted document, and goes on to its headings.
    pub(super) fn complete_before_hash(&mut self, now: f64) {
        let Some(query) = self.completion_query() else {
            return;
        };
        let items = self.completions();
        let Some(c) = &self.complete else { return };
        let name = query.trim();
        if c.kind != Kind::Link
            || name.is_empty()
            || name.contains('#')
            || self.links.resolve(name).is_some()
        {
            return;
        }
        if let Some(item) = items.get(c.selected).filter(|i| i.create.is_none()) {
            let source = item.source.trim_end_matches(']').to_owned();
            let (at, head) = (c.at, self.editor.selection().head);
            self.editor.complete_typed(at, head, &source, false, now);
        }
    }

    fn accept_completion(&mut self, item: &Item, now: f64) {
        let Some(c) = self.complete.take() else {
            return;
        };
        let mut from = c.at;
        let mut to = self.editor.selection().head;
        let mut source = item.source.clone();
        if let Some(key) = &item.cite {
            let (before, after) = self.around(from, to).unwrap_or_default();
            source = citations::completed(&before, &after, key);
        }
        if c.kind == Kind::Link
            && let Some(b) = self.editor.doc().get(from.block)
        {
            let chars: Vec<char> = b.text.chars().collect();
            // Brackets typed ahead are not doubled, and `![[…]]` is one element.
            if chars[to.offset..].starts_with(&[']', ']']) {
                to.offset += 2;
            }
            if from.offset > 0 && chars[from.offset - 1] == '!' {
                from.offset -= 1;
                source.insert(0, '!');
            }
        }
        let raw = c.kind == Kind::Link;
        self.editor.complete_typed(from, to, &source, raw, now);
        self.after_edit();
        self.refocus = true;
        if let Some(name) = &item.create {
            self.request = Some(Request::Create(name.clone()));
        }
    }

    /// Shows the list under the caret.
    pub(super) fn completion_popup(&mut self, ui: &Ui, id: egui::Id, tokens: &Tokens, now: f64) {
        let items = self.completions();
        let selected = match &self.complete {
            Some(c) if !items.is_empty() => c.selected.min(items.len() - 1),
            _ => return,
        };
        let Some(caret) = self.caret_rect(self.editor.selection().head) else {
            return;
        };
        let below = caret.translate(self.origin.to_vec2()).left_bottom() + vec2(0.0, 4.0);
        let mut chosen = None;
        Area::new(id.with("completion"))
            .order(Order::Foreground)
            .fixed_pos(below)
            .constrain(true)
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(360.0);
                    egui::ScrollArea::vertical()
                        .max_height(240.0)
                        .show(ui, |ui| {
                            for (i, item) in items.iter().enumerate() {
                                let on = i == selected;
                                let r = entry(ui, tokens, item, on);
                                if on && !ui.clip_rect().contains_rect(r.rect) {
                                    r.scroll_to_me(None);
                                }
                                if r.clicked() {
                                    chosen = Some(item.clone());
                                }
                            }
                        });
                });
            });
        if let Some(item) = chosen {
            self.accept_completion(&item, now);
        }
    }
}

fn is_label_char(c: char) -> bool {
    c.is_alphanumeric() || "-_:.".contains(c)
}

/// An entry: its label, and the detail in a weaker colour after it, cut to one line.
fn entry(ui: &mut Ui, tokens: &Tokens, item: &Item, on: bool) -> egui::Response {
    ui.horizontal(|ui| {
        let detail = RichText::new(&item.detail).color(tokens.muted);
        let room = ui.available_width() * 0.7;
        let r = ui
            .scope(|ui| {
                ui.set_max_width(room);
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                ui.selectable_label(on, &item.label)
            })
            .inner;
        ui.add(egui::Label::new(detail).truncate().selectable(false));
        r
    })
    .inner
}
