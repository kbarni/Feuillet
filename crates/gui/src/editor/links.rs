//! Links in the text: whether their targets exist (drawn differently when they don't), following them
//! (`Ctrl`+click, `Alt+Enter`), and copying a link to a block. The view knows the library through a shared
//! snapshot ([`Index`]), so drawing never reads files; opening other documents is up to the app, which
//! gets a [`Request`].

use std::cell::OnceCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{Pos2, Rect, Role, Sense, Ui, WidgetInfo};
use feuillet_core::anchors::{self, anchors};
use feuillet_core::citations;
use feuillet_core::inline::{self, Token, Wiki};
use feuillet_core::numbering::label_of;
use feuillet_core::{BlockId, Document, Pos, Selection};
use feuillet_interop::bibliography::{Bibliography, Shown, text_of};
use feuillet_store::Index;
use feuillet_store::index::{Doc, is_attachment};

use super::{EditorView, parts};
use crate::commands::{Command, EguiCommand as _};
use crate::i18n::tr;

/// What the editor asks the app to do about links.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Open what a wiki link points to.
    Follow(Wiki),
    /// Go to a block of this document.
    Jump(BlockId),
    /// Create the document a link names, without leaving this one.
    Create(String),
}

/// The library as links see it: the index, and the open document's place in it.
#[derive(Clone, Debug, Default)]
pub struct Links {
    index: Option<Arc<Index>>,
    path: Option<PathBuf>,
    bibliography: Arc<Bibliography>,
    /// Counts changes, so the layout knows when to look again.
    rev: u64,
}

impl Links {
    pub fn rev(&self) -> u64 {
        self.rev
    }

    pub fn index(&self) -> Option<&Arc<Index>> {
        self.index.as_ref()
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn bibliography(&self) -> &Bibliography {
        &self.bibliography
    }

    /// The document `target` names, and whether it is the open one.
    pub(super) fn resolve(&self, target: &str) -> Option<(&Arc<Doc>, bool)> {
        let d = self.index.as_ref()?.resolve(target, self.path())?;
        Some((d, Some(d.path.as_path()) == self.path()))
    }
}

/// Which links of a document lead nowhere, for one layout pass.
#[derive(Debug)]
pub struct Targets<'a> {
    links: &'a Links,
    doc: &'a Document,
    /// The keys of the document's own anchors.
    own: OnceCell<HashSet<String>>,
}

impl<'a> Targets<'a> {
    pub fn new(links: &'a Links, doc: &'a Document) -> Self {
        Self {
            links,
            doc,
            own: OnceCell::new(),
        }
    }

    /// What the citation written `source` shows, when the bibliography says.
    pub fn cited(&self, source: &str) -> Option<&'a Shown> {
        self.links.bibliography.shown(source)
    }

    fn own_has(&self, anchor: &str) -> bool {
        let own = self
            .own
            .get_or_init(|| anchors(self.doc).iter().flat_map(|a| a.keys()).collect());
        let last = anchor.rsplit('#').next().unwrap_or(anchor);
        own.contains(&anchors::key(anchor)) || own.contains(&anchors::key(last))
    }

    /// Whether the link's document, heading or block is known not to exist. Links to other files, and any
    /// link before the library is read, are not.
    pub fn missing(&self, w: &Wiki) -> bool {
        let anchor = w.anchor.as_deref();
        if w.target.is_empty() {
            return anchor.is_some_and(|a| !self.own_has(a));
        }
        let Some(index) = self.links.index() else {
            return false;
        };
        if w.embed || is_attachment(&w.target) {
            return false;
        }
        match (self.links.resolve(&w.target), anchor) {
            (None, _) => true,
            (Some(_), None) => false,
            (Some((_, true)), Some(a)) => !self.own_has(a),
            (Some((d, false)), Some(a)) => index.complete && anchors::find(&d.anchors, a).is_none(),
        }
    }
}

impl EditorView {
    /// Tells the view about the library (as of now) and the open document's file.
    pub fn set_links(&mut self, index: Option<&Arc<Index>>, path: Option<&Path>) {
        let same = match (&self.links.index, index) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same || self.links.path() != path {
            self.links = Links {
                index: index.cloned(),
                path: path.map(Path::to_path_buf),
                bibliography: Arc::clone(&self.links.bibliography),
                rev: self.links.rev + 1,
            };
        }
    }

    /// Tells the view about the document's bibliography, as of now.
    pub fn set_bibliography(&mut self, now: &Arc<Bibliography>) {
        if !Arc::ptr_eq(&self.links.bibliography, now) {
            self.links.bibliography = Arc::clone(now);
            self.links.rev += 1;
        }
    }

    /// Selects chars `start..end` of block number `block` (as far as they exist), scrolls there and gives
    /// the editor focus.
    pub fn go_to_range(&mut self, block: usize, start: usize, end: usize) {
        let doc = self.editor.doc();
        let Some(b) = doc.blocks().get(block.min(doc.len() - 1)) else {
            return;
        };
        let at = |o: usize| Pos::new(b.id, o.min(b.char_len()));
        self.editor.set_selection(Selection {
            anchor: at(start),
            head: at(end),
        });
        self.h_pos = None;
        self.end_of_row = None;
        self.scroll_to_caret = true;
        self.refocus = true;
    }

    /// Goes to a heading or named block of this document. False when there is none by that name.
    pub fn go_to_anchor(&mut self, anchor: &str) -> bool {
        let doc = self.editor.doc();
        let found = anchors::find(&anchors(doc), anchor).and_then(|i| doc.blocks().get(i));
        let Some(id) = found.map(|b| b.id) else {
            return false;
        };
        self.go_to_block(id);
        true
    }

    /// How far the document is scrolled, whatever the zoom, to come back to with [`EditorView::scroll_to`].
    pub fn scroll(&self) -> f32 {
        self.scroll / self.zoom
    }

    /// Scrolls to a place given by [`EditorView::scroll`] on the next frame.
    pub fn scroll_to(&mut self, y: f32) {
        self.scroll_wanted = Some(y);
    }

    /// The wiki link or cross-reference at a position.
    fn link_token(&self, pos: Pos) -> Option<inline::Found> {
        let b = self.editor.doc().get(pos.block)?;
        inline::tokens(b).into_iter().find(|f| {
            matches!(
                f.token,
                Token::Wiki(_) | Token::Ref { .. } | Token::Cite { .. }
            ) && f.start <= pos.offset
                && pos.offset <= f.end
        })
    }

    /// The link drawn under a point of the screen, with its block.
    fn link_under(&self, at: Pos2) -> Option<(BlockId, inline::Found)> {
        let pos = self.hit(at - self.origin.to_vec2());
        let f = self.link_token(pos)?;
        let (_, b, p) = self.part(pos)?;
        let corner = pos2_of(b) + self.origin.to_vec2();
        parts::selection_rects(p, f.start, f.end, None)
            .iter()
            .any(|r| r.translate(corner.to_vec2()).expand(1.0).contains(at))
            .then_some((pos.block, f))
    }

    /// Follows the link at `pos`; false when there is none.
    fn follow(&mut self, ctx: &egui::Context, token: Option<Token>, pos: Pos) -> bool {
        match token {
            Some(Token::Wiki(w)) => self.request = Some(Request::Follow(w)),
            Some(Token::Ref { label }) => {
                let doc = self.editor.doc();
                let target = doc
                    .blocks()
                    .iter()
                    .find(|b| label_of(b).as_deref() == Some(label.as_str()));
                match target.map(|b| b.id) {
                    Some(id) => self.request = Some(Request::Jump(id)),
                    None => {
                        let what = tr("Nothing in this document has the label");
                        self.notice = Some(format!("{what} {label}."));
                    }
                }
            }
            _ => match self.editor.link_at(pos) {
                Some((_, _, url)) if !url.is_empty() => {
                    ctx.open_url(egui::OpenUrl::new_tab(url));
                }
                _ => return false,
            },
        }
        true
    }

    /// The command: follows the link the caret is on.
    pub(super) fn follow_link(&mut self, ctx: &egui::Context) {
        let head = self.editor.selection().head;
        let token = self.link_token(head).map(|f| f.token);
        if !self.follow(ctx, token, head) {
            self.notice = Some(tr("Put the caret on a link to follow it.").to_owned());
        }
    }

    /// `Ctrl`+click on a wiki link or a cross-reference. False when there is none under the pointer.
    pub(super) fn follow_under(&mut self, ui: &Ui, at: Pos2) -> bool {
        let Some((block, f)) = self.link_under(at) else {
            return false;
        };
        self.follow(ui.ctx(), Some(f.token), Pos::new(block, f.start))
    }

    /// Copies a link to the caret's block, giving the block an id if it needs one.
    pub(super) fn copy_block_link(&mut self, ctx: &egui::Context, now: f64) {
        let name = self.links.path().and_then(|p| {
            let known = self.links.index().and_then(|i| i.link_name(p, None));
            known.or_else(|| Some(p.file_stem()?.to_str()?.to_owned()))
        });
        let block = self.editor.selection().head.block;
        let result = match name {
            None => Err(tr(
                "Only a document with a file can be linked to; this one has none.",
            )),
            Some(name) => match self.editor.link_anchor(block, now) {
                Some(anchor) => Ok(format!("[[{name}#{anchor}]]")),
                None => Err(tr(
                    "Links lead to headings, paragraphs and list items with text, not to this block.",
                )),
            },
        };
        match result {
            Ok(link) => ctx.copy_text(link),
            Err(why) => self.notice = Some(why.to_owned()),
        }
    }

    /// While the pointer is on a link: what a `Ctrl`+click does, and the hand cursor with `Ctrl` held.
    pub(super) fn link_hover(&self, ui: &Ui, response: &egui::Response) {
        let Some(at) = response.hover_pos().filter(|_| self.drag.is_none()) else {
            return;
        };
        let Some((_, f)) = self.link_under(at) else {
            return;
        };
        if let Token::Cite { source } = &f.token {
            if let Some(tip) = self.works_cited(source) {
                response.clone().on_hover_text_at_pointer(tip);
            }
            return;
        }
        if ui.input(|i| i.modifiers.command) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let missing = match &f.token {
            Token::Wiki(w) => Targets::new(&self.links, self.editor.doc()).missing(w),
            Token::Ref { label } => self.numbers().target(label).is_none(),
            _ => false,
        };
        let keys = Command::FollowLink
            .shortcut_text(ui.ctx())
            .unwrap_or_default();
        let ctrl_click = ui.ctx().format_modifiers(egui::Modifiers::COMMAND);
        let how = format!(
            "{} ({ctrl_click}+{}, {keys})",
            tr("Follow link"),
            tr("click")
        );
        let tip = if missing {
            format!("{}\n{how}", tr("This link's target doesn't exist."))
        } else {
            how
        };
        response.clone().on_hover_text_at_pointer(tip);
    }

    /// The works a citation is about, a line for each; `None` for what isn't known to be a citation.
    fn works_cited(&self, source: &str) -> Option<String> {
        let bibliography = self.links.bibliography();
        bibliography.shown(source)?;
        let lines = citations::find(source, &[])
            .into_iter()
            .flat_map(|f| f.items)
            .map(|item| {
                let work = bibliography.works().iter().find(|w| w.key == item.key);
                match work {
                    Some(w) => format!("{} {}", w.name(), w.title).trim().to_owned(),
                    None => format!("{}: {}", tr("Not in the bibliography"), item.key),
                }
            });
        Some(lines.collect::<Vec<_>>().join("\n"))
    }

    /// The links and citations of a visible block as nodes for assistive technology, with whether they lead anywhere.
    pub(super) fn expose_links(&self, ui: &Ui, editor: egui::Id, index: usize) {
        let (Some(b), Some(p)) = (
            self.editor.doc().blocks().get(index),
            self.layout.blocks().get(index),
        ) else {
            return;
        };
        let targets = Targets::new(&self.links, self.editor.doc());
        let corner = pos2_of(p) + self.origin.to_vec2();
        for f in inline::tokens(b) {
            let name = match &f.token {
                Token::Wiki(w) if targets.missing(w) => {
                    format!("{} ({})", w.shown(), tr("target missing"))
                }
                Token::Wiki(w) => w.shown(),
                Token::Cite { source } => match (targets.cited(source), self.works_cited(source)) {
                    (Some(shown), Some(works)) => {
                        format!("{} ({works})", text_of(source, Some(shown)))
                    }
                    _ => continue,
                },
                _ => continue,
            };
            let part = &p.parts[parts::part_of(&p.parts, f.start)];
            let rect = parts::selection_rects(part, f.start, f.end, None)
                .into_iter()
                .fold(Rect::NOTHING, Rect::union);
            if !rect.is_positive() {
                continue;
            }
            let node = editor.with(("link", b.id.0, f.start));
            let r = ui.interact(rect.translate(corner.to_vec2()), node, Sense::hover());
            r.widget_info(|| WidgetInfo::labeled(Role::Link, true, &name));
        }
    }
}

/// The top-left corner of a block's text, in document coordinates.
fn pos2_of(b: &super::layout::Placed) -> Pos2 {
    egui::pos2(b.x, b.top)
}
