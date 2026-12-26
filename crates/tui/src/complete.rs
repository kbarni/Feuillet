//! The lists that open under the caret while typing: the `/` menu, the library's documents and headings
//! after `[[`, what this document can refer to after `@`, and the commands after `\` in a formula. Arrows
//! choose, Enter or Tab takes, Escape closes.

use std::sync::Arc;

use crossterm::event::{KeyCode, KeyEvent};
use feuillet_core::anchors::{self, anchors};
use feuillet_core::i18n::tr;
use feuillet_core::inline::{self, Token};
use feuillet_core::math::formula_at;
use feuillet_core::numbering::label_of;
use feuillet_core::{BlockAction, BlockKind, NewBlock, Pos, slash};
use feuillet_math::complete::{suggest, typed as typed_command};
use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

use feuillet_core::citations;
use feuillet_interop::bibliography::{self, Work};

use crate::page::{Page, Request};

/// Entries listed at most.
const MAX_ENTRIES: usize = 50;
/// A text longer than this after `[[` isn't a name being typed.
const MAX_QUERY: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Slash,
    /// After `[[`.
    Link,
    /// After `@`.
    Reference,
    /// After `\` in a formula.
    Command,
}

#[derive(Clone, Debug, PartialEq)]
enum Choice {
    Block(BlockAction),
    /// Text that takes the place of what was typed.
    Source(String),
    /// The same, and the document of this name is created.
    Create(String),
    /// A citation of the work with this key.
    Cite(String),
    /// A command of a formula, and where in it the caret goes.
    Command(String, usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub label: String,
    pub detail: String,
    choice: Choice,
}

/// The open list.
#[derive(Debug)]
pub struct Popup {
    kind: Kind,
    /// Where the `/`, `[[` or `@` is.
    pub at: Pos,
    pub selected: usize,
    pub entries: Vec<Entry>,
    /// Escape closed it: it stays closed for this place.
    dismissed: bool,
}

impl Popup {
    pub fn is_shown(&self) -> bool {
        !self.dismissed && !self.entries.is_empty()
    }
}

/// The items matching `query`, best first; all in order for an empty query. Matching is fuzzy and ignores
/// case and accents. `text` is what is searched.
pub fn ranked<T>(
    all: impl Iterator<Item = T>,
    query: &str,
    most: usize,
    text: impl Fn(&T) -> String,
) -> Vec<T> {
    matching(all, query, most, AtomKind::Fuzzy, text)
}

fn matching<T>(
    all: impl Iterator<Item = T>,
    query: &str,
    most: usize,
    how: AtomKind,
    text: impl Fn(&T) -> String,
) -> Vec<T> {
    let ignore = CaseMatching::Ignore;
    let pattern = Pattern::new(query, ignore, Normalization::Smart, how);
    if pattern.atoms.is_empty() {
        return all.take(most).collect();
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
    // The sort is stable: ties keep their order.
    found.sort_by_key(|(s, _)| std::cmp::Reverse(*s));
    found.truncate(most);
    found.into_iter().map(|(_, t)| t).collect()
}

/// The start of a text, on one line.
fn excerpt(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= 60 {
        return line;
    }
    line.chars().take(60).chain(['…']).collect()
}

fn source(label: String, detail: String, source: String) -> Entry {
    Entry {
        label,
        detail,
        choice: Choice::Source(source),
    }
}

impl Page {
    /// The text of the caret's block before it.
    fn before_caret(&self) -> Option<Vec<char>> {
        let sel = self.editor.selection();
        let b = self.editor.doc().get(sel.head.block)?;
        let open = sel.is_caret() && b.kind.is_text();
        open.then(|| b.text.chars().take(sel.head.offset).collect())
    }

    /// The link or reference being typed at the caret.
    fn typing_link(&self) -> Option<(Kind, Pos)> {
        let before = self.before_caret()?;
        let b = self.editor.doc().get(self.editor.selection().head.block)?;
        // Not in code, nor in a finished element.
        let free = |i: usize| {
            !Page::is_literal(b, i)
                && !inline::tokens(b).iter().any(|f| {
                    let whole = Token::Wiki(Default::default());
                    let same = std::mem::discriminant(&f.token) == std::mem::discriminant(&whole);
                    let closed =
                        same || matches!(f.token, Token::Image { .. } | Token::Math { .. });
                    closed && (f.start..f.end).contains(&i)
                })
        };
        let from = before.len().saturating_sub(MAX_QUERY);
        let open = (from + 1..before.len())
            .rev()
            .take_while(|&i| !"]|\n\t".contains(before[i]))
            .find(|&i| before[i] == '[' && before[i - 1] == '[');
        if let Some(i) = open.filter(|&i| free(i)) {
            return Some((Kind::Link, Pos::new(b.id, i - 1)));
        }
        let label = |c: char| c.is_alphanumeric() || "-_:.".contains(c);
        let at = (from..before.len())
            .rev()
            .take_while(|&i| before[i] == '@' || label(before[i]))
            .find(|&i| before[i] == '@')?;
        let in_word = at > 0 && before[at - 1].is_alphanumeric();
        (!in_word && free(at)).then_some((Kind::Reference, Pos::new(b.id, at)))
    }

    /// The `\command` right before the caret, in a formula: where it is, and its letters so far.
    fn typing_command(&self) -> Option<(Pos, String)> {
        let sel = self.editor.selection();
        let b = self.editor.doc().get(sel.head.block)?;
        let formula = formula_at(b, sel.head.offset).filter(|_| sel.is_caret())?;
        let chars: Vec<char> = b.text.chars().collect();
        let (at, letters) = typed_command(&chars, formula.range.start, sel.head.offset)?;
        Some((Pos::new(b.id, at), letters))
    }

    /// After `typed` was typed: opens the list it calls for.
    pub(crate) fn open_popup(&mut self, typed: &str) {
        if typed == "/"
            && let Some(before) = self.before_caret()
        {
            let head = self.editor.selection().head;
            // A block of another kind can't go in a cell.
            let starts = before.last() == Some(&'/')
                && before.iter().nth_back(1).is_none_or(|c| c.is_whitespace())
                && !self.in_table();
            if starts {
                self.popup = Some(Popup {
                    kind: Kind::Slash,
                    at: Pos::new(head.block, head.offset - 1),
                    selected: 0,
                    entries: vec![],
                    dismissed: false,
                });
            }
        }
        let slash = self.popup.as_ref().is_some_and(|p| p.kind == Kind::Slash);
        if !slash {
            let open = self.popup.as_ref().map(|p| (p.kind, p.at));
            let command = self.typing_command().map(|(at, _)| (Kind::Command, at));
            match command.or_else(|| self.typing_link()) {
                None => self.popup = None,
                Some(place) if open == Some(place) => {}
                Some((kind, at)) => {
                    self.popup = Some(Popup {
                        kind,
                        at,
                        selected: 0,
                        entries: vec![],
                        dismissed: false,
                    });
                }
            }
        }
        self.update_popup();
    }

    /// What was typed after the opener; `None` when the caret has left it.
    fn popup_query(&self) -> Option<String> {
        let p = self.popup.as_ref()?;
        if p.kind == Kind::Command {
            let (at, letters) = self.typing_command()?;
            return (at == p.at).then_some(letters);
        }
        let head = self.editor.selection().head;
        let before = self.before_caret()?;
        let from = p.at.offset + if p.kind == Kind::Link { 2 } else { 1 };
        if head.block != p.at.block || head.offset < from {
            return None;
        }
        let query: String = before[from..].iter().collect();
        let stays = match p.kind {
            Kind::Slash => {
                before[p.at.offset] == '/' && head.offset - from <= 24 && !query.contains('\n')
            }
            _ => self.typing_link() == Some((p.kind, p.at)),
        };
        stays.then_some(query)
    }

    /// After a key: lists what matches the text now, or closes the list.
    pub fn update_popup(&mut self) {
        let Some(query) = self.popup_query() else {
            self.popup = None;
            return;
        };
        let entries = match self.popup.as_ref().map(|p| p.kind) {
            Some(Kind::Slash) => slash::filter(&slash::entries(), &query, |n| tr(n).to_owned())
                .into_iter()
                .map(|e| Entry {
                    label: tr(e.name).to_owned(),
                    detail: String::new(),
                    choice: Choice::Block(e.action.clone()),
                })
                .collect(),
            Some(Kind::Reference) => self.references(&query),
            Some(Kind::Command) => suggest(&query, MAX_ENTRIES)
                .into_iter()
                .map(|s| Entry {
                    label: format!("\\{}", s.name),
                    detail: s.shows,
                    choice: Choice::Command(s.insert, s.caret),
                })
                .collect(),
            Some(Kind::Link) => match query.split_once('#') {
                Some((target, anchor)) => self.places_in(target, anchor),
                None => self.documents(&query),
            },
            None => return,
        };
        if let Some(p) = &mut self.popup {
            if p.entries != entries {
                p.selected = 0;
            }
            if entries.is_empty() && p.kind == Kind::Slash {
                self.popup = None;
            } else {
                p.entries = entries;
            }
        }
    }

    fn documents(&self, query: &str) -> Vec<Entry> {
        let Some(index) = self.index() else {
            return Vec::new();
        };
        let from = self.path();
        let folder = |p: &std::path::Path| {
            let inside = p.parent().and_then(|p| p.strip_prefix(index.root()).ok());
            inside.map(|f| f.display().to_string()).unwrap_or_default()
        };
        let others = index
            .docs()
            .iter()
            .filter(|d| Some(d.path.as_path()) != from);
        let mut entries: Vec<Entry> = ranked(others, query, MAX_ENTRIES, |d| {
            let title = d.title.as_deref().unwrap_or_default();
            format!("{} {title} {}", d.name, folder(&d.path))
        })
        .into_iter()
        .filter_map(|d| {
            let link = index.link_name(&d.path, from)?;
            let title = d.title.clone().filter(|t| *t != d.name);
            let detail = [title.unwrap_or_default(), folder(&d.path)];
            let detail: Vec<String> = detail.into_iter().filter(|s| !s.is_empty()).collect();
            Some(source(
                d.name.clone(),
                detail.join(" · "),
                format!("[[{link}]]"),
            ))
        })
        .collect();
        let name = query.trim();
        if entries.is_empty()
            && !name.is_empty()
            && self.resolve(name).is_none()
            && index.new_path(name, from).is_some()
        {
            entries.push(Entry {
                label: format!("{} “{name}”", tr("Create")),
                detail: tr("new document").to_owned(),
                choice: Choice::Create(name.to_owned()),
            });
        }
        entries
    }

    /// The headings and named blocks of the document `target`, or of this one when it is empty.
    fn places_in(&self, target: &str, query: &str) -> Vec<Entry> {
        let doc = self.editor.doc();
        let target = target.trim();
        let other = match self.resolve(target) {
            _ if target.is_empty() => None,
            Some((_, true)) => None,
            Some((d, false)) => Some(Arc::clone(d)),
            None => return Vec::new(),
        };
        let list = match &other {
            Some(d) => d.anchors.clone(),
            None => anchors(doc),
        };
        let entries = list.iter().filter_map(|a| {
            let (label, detail, name) = match a.level {
                Some(level) => (
                    a.name.clone(),
                    format!("{} {level}", tr("Heading")),
                    anchors::link_text(&a.name),
                ),
                None => {
                    let id = format!("^{}", a.name);
                    let text = match &other {
                        Some(d) => d.blocks.get(a.block).cloned(),
                        None => doc.blocks().get(a.block).map(|b| b.text.clone()),
                    }?;
                    let text = text.trim_end();
                    (
                        excerpt(text.strip_suffix(&id).unwrap_or(text)),
                        id.clone(),
                        id,
                    )
                }
            };
            let link = format!("[[{target}#{name}]]");
            (!name.is_empty()).then(|| source(label, detail, link))
        });
        ranked(entries, query, MAX_ENTRIES, |e| {
            format!("{} {}", e.label, e.detail)
        })
    }

    fn references(&self, query: &str) -> Vec<Entry> {
        let numbers = self.numbers();
        let entries = numbers.labels().into_iter().map(|(label, _)| {
            let mut blocks = self.editor.doc().blocks().iter();
            let block = blocks.find(|b| label_of(b).as_deref() == Some(label));
            let caption = match block.map(|b| (&b.kind, &b.text)) {
                Some((BlockKind::Table(t), _)) => t.caption.clone(),
                // A section is called by its title already.
                Some((BlockKind::Heading(_), _)) | None => String::new(),
                Some((_, text)) => excerpt(text),
            };
            let mut text = numbers.shown(label).unwrap_or_default();
            if !caption.is_empty() {
                text = format!("{text} — {caption}");
            }
            source(text, format!("@{label}"), format!("@{label}"))
        });
        let mut entries = ranked(entries, query, MAX_ENTRIES, |e| {
            format!("{} {}", e.detail, e.label)
        });
        let works = self.works(query);
        let at = self.popup.as_ref().map(|p| p.at);
        let before = at.and_then(|at| Some(self.around(at, at)?.0));
        if before.is_some_and(|b| citations::in_brackets(&b)) {
            entries.splice(0..0, works);
        } else {
            entries.extend(works);
        }
        entries
    }

    /// The text of a block before `from` and after `to`.
    fn around(&self, from: Pos, to: Pos) -> Option<(String, String)> {
        let text = &self.editor.doc().get(from.block)?.text;
        let before = text.chars().take(from.offset).collect();
        Some((before, text.chars().skip(to.offset).collect()))
    }

    /// The works of the bibliography. Only what holds the typed text itself: `@word` may be no citation.
    fn works(&self, query: &str) -> Vec<Entry> {
        let works = self.bibliography().works().iter();
        let how = AtomKind::Substring;
        let found = matching(works, query, MAX_ENTRIES, how, |w| {
            format!("{} {} {}", w.key, w.name(), w.title)
        });
        let entry = |w: &Work| Entry {
            label: w.name(),
            detail: format!("{} · @{}", w.title, w.key),
            choice: Choice::Cite(w.key.clone()),
        };
        found.into_iter().map(entry).collect()
    }

    /// Starts a citation and lists the works; asks for the bibliography first when there is none.
    pub(crate) fn insert_citation(&mut self, now: f64) {
        if !bibliography::is_named(self.editor.doc()) {
            self.request = Some(Request::Bibliography);
            return;
        }
        if let Some(p) = self.bibliography().problems.first() {
            self.notice = Some(feuillet_interop::problem_text(p));
        }
        if self.editor.begin_citation(now) {
            self.after_edit();
            self.open_popup("");
        } else {
            self.notice = Some(tr("A citation can't go here.").to_owned());
        }
    }

    /// Keys for the open list. Returns whether the key was used.
    pub fn popup_key(&mut self, k: &KeyEvent, now: f64) -> bool {
        // Enter after a command typed in full is only Enter: there is nothing to complete.
        if k.code == KeyCode::Enter && self.is_command_complete() {
            self.popup = None;
            return false;
        }
        let Some(p) = self.popup.as_mut().filter(|p| p.is_shown()) else {
            return false;
        };
        let n = p.entries.len();
        if !k.modifiers.is_empty() {
            return false;
        }
        match k.code {
            KeyCode::Down => p.selected = (p.selected + 1) % n,
            KeyCode::Up => p.selected = (p.selected + n - 1) % n,
            KeyCode::Enter | KeyCode::Tab => self.take_entry(now),
            KeyCode::Esc if p.kind == Kind::Slash => self.popup = None,
            KeyCode::Esc => p.dismissed = true,
            _ => return false,
        }
        true
    }

    fn is_command_complete(&self) -> bool {
        let Some(p) = self.popup.as_ref().filter(|p| p.is_shown()) else {
            return false;
        };
        match p.entries.get(p.selected).map(|e| (&e.label, &e.choice)) {
            Some((label, Choice::Command(insert, _))) => {
                insert == label && self.popup_query().is_some_and(|q| label[1..] == q)
            }
            _ => false,
        }
    }

    /// Typing `#` after part of a name takes the document highlighted, and goes on to its headings.
    pub(crate) fn complete_before_hash(&mut self, now: f64) {
        let Some(p) = self.popup.as_ref().filter(|p| p.is_shown()) else {
            return;
        };
        let (Some(query), at) = (self.popup_query(), p.at) else {
            return;
        };
        let name = query.trim();
        if p.kind != Kind::Link || name.is_empty() || self.resolve(name).is_some() {
            return;
        }
        if let Some(Choice::Source(s)) = p.entries.get(p.selected).map(|e| &e.choice) {
            let open = s.trim_end_matches(']').to_owned();
            let head = self.editor.selection().head;
            self.editor.complete_typed(at, head, &open, false, now);
        }
    }

    fn take_entry(&mut self, now: f64) {
        let Some(p) = self.popup.take() else { return };
        let Some(entry) = p.entries.into_iter().nth(p.selected) else {
            return;
        };
        let (mut from, mut to) = (p.at, self.editor.selection().head);
        let mut source = match entry.choice {
            Choice::Block(action) => {
                self.take_block(from, to, action, now);
                return;
            }
            Choice::Command(insert, caret) => {
                let (from, to) = (from.offset, to.offset);
                self.editor.complete_command(from, to, &insert, caret, now);
                self.after_edit();
                return;
            }
            Choice::Source(s) => s,
            Choice::Cite(key) => {
                let (before, after) = self.around(from, to).unwrap_or_default();
                citations::completed(&before, &after, &key)
            }
            Choice::Create(name) => {
                let source = format!("[[{name}]]");
                self.request = Some(Request::Create(name));
                source
            }
        };
        let link = p.kind == Kind::Link;
        if let Some(b) = self.editor.doc().get(from.block).filter(|_| link) {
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
        self.editor.complete_typed(from, to, &source, link, now);
        self.after_edit();
    }

    fn take_block(&mut self, from: Pos, to: Pos, action: BlockAction, now: f64) {
        if let BlockAction::Insert(NewBlock {
            kind: BlockKind::Image { .. },
            ..
        }) = action
        {
            self.request = Some(Request::Picture(Some((from, to))));
            return;
        }
        let note = action == BlockAction::Footnote;
        self.editor.convert_typed(from, to, action, now);
        self.after_edit();
        if note {
            self.run(feuillet_core::keymap::Command::EditFootnote, now);
        }
    }
}
