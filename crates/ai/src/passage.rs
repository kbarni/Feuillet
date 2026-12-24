//! What is sent of a document, and how the answer goes back into it.
//!
//! Each block of the passage is sent as a paragraph of Markdown. What the model has no business with is
//! replaced by a number: the addresses of links (which can be file names and paths), formulas, notes,
//! references, wiki links and inline pictures. Tables, code, formulas and Markdown the editor can't
//! represent are not sent at all. An answer is used only if it has the same paragraphs and all the numbers,
//! so it can't lose a note or change what the document is made of. Only an idea being developed can get more
//! paragraphs, which follow its own.

use crate::suggestions::Suggestions;
use crate::task::Task;
use feuillet_core::inline::{self, Token};
use feuillet_core::text::{byte_of, char_len};
use feuillet_core::{Block, BlockId, BlockKind, Document, Mark, NewBlock, Selection, Span, spans};

/// The brackets around the number that stands for an element.
pub(crate) const OPEN: char = '\u{27e6}';
pub(crate) const CLOSE: char = '\u{27e7}';

/// Some text with its marks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Rich {
    pub(crate) text: String,
    pub(crate) spans: Vec<Span>,
}

impl Rich {
    pub(crate) fn slice(text: &str, marks: &[Span], from: usize, to: usize) -> Rich {
        Rich {
            text: text[byte_of(text, from)..byte_of(text, to)].to_owned(),
            spans: spans::extract(marks, from, to),
        }
    }

    pub(crate) fn push(&mut self, other: &Rich) {
        self.spans = spans::concat(&self.spans, char_len(&self.text), &other.spans);
        self.text.push_str(&other.text);
    }

    pub(crate) fn paragraph(&self) -> NewBlock {
        NewBlock::new(BlockKind::Paragraph, self.text.clone()).spans(self.spans.clone())
    }
}

/// The part of a block that is sent.
#[derive(Clone, Debug)]
pub(crate) struct Piece {
    block: BlockId,
    kind: BlockKind,
    from: usize,
    to: usize,
    pub(crate) was: Rich,
}

/// The part of a document a command works on.
#[derive(Clone, Debug)]
pub struct Passage {
    pub(crate) pieces: Vec<Piece>,
    /// What the numbers in brackets stand for.
    elements: Vec<Rich>,
    /// What the numbered addresses stand for.
    links: Vec<String>,
    sent: String,
    whole: bool,
    left_out: bool,
    /// One block, or paragraphs that follow each other: more of them can follow.
    grows: bool,
    /// The blocks a change can replace by others of any kind; empty when it can only reword them.
    pub(crate) blocks: Vec<NewBlock>,
    /// All of the document, to be read.
    document: bool,
}

const EMPTY: Passage = Passage {
    pieces: Vec::new(),
    elements: Vec::new(),
    links: Vec::new(),
    sent: String::new(),
    whole: true,
    left_out: false,
    grows: true,
    blocks: Vec::new(),
    document: false,
};

/// An answer, ready to take the place of the passage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rewrite(pub(crate) New);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum New {
    /// A text for each block of it, then those to add.
    Texts(Vec<Rich>),
    /// Blocks instead of its own.
    Blocks(Vec<NewBlock>),
}

/// The answer doesn't have the paragraphs it should, or lacks a link, a note or a formula of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unusable;

impl Passage {
    /// The selected text, or the caret's block. `None` when there is nothing to send in it.
    pub fn new(doc: &Document, sel: Selection) -> Option<Passage> {
        let mut p = EMPTY;
        let mut blocks = Vec::new();
        let mut last: Option<(usize, u8)> = None;
        for (i, b) in doc.blocks().iter().enumerate() {
            let range = if sel.is_caret() {
                (b.id == sel.head.block).then(|| (0, b.char_len()))
            } else {
                sel.range_in_block(doc, i).map(|(from, to, _)| (from, to))
            };
            let all = Part::of(b, 0, b.char_len());
            let part = range.and_then(|(from, to)| Part::of(b, from, to));
            p.left_out |= range.is_some_and(|(from, to)| from < to)
                && !sendable(&b.kind)
                && b.kind != BlockKind::Divider;
            p.whole &=
                all.as_ref().map(|a| (a.from, a.to)) == part.as_ref().map(|a| (a.from, a.to));
            if let Some(part) = part {
                blocks.push(p.add(b, &part).paragraph());
                if let Some(last) = last.replace((i, b.depth)) {
                    p.grows &= last == (i - 1, b.depth)
                        && p.pieces.iter().all(|p| p.kind == BlockKind::Paragraph);
                }
            }
        }
        p.finish(&blocks)
    }

    /// The selected text, or the caret's block, for a change in the user's own words. Whole blocks that follow
    /// each other can become others; an empty paragraph can be written.
    pub fn to_change(doc: &Document, sel: Selection) -> Option<Passage> {
        let Some(p) = Passage::new(doc, sel) else {
            let b = doc.get(sel.head.block).filter(|_| sel.is_caret())?;
            if b.kind != BlockKind::Paragraph || !b.text.trim().is_empty() {
                return None;
            }
            let mut p = EMPTY;
            p.whole = false;
            p.pieces.push(Piece {
                block: b.id,
                kind: b.kind.clone(),
                from: 0,
                to: 0,
                was: Rich::default(),
            });
            p.blocks = vec![b.into()];
            return Some(p);
        };
        let first = doc.index_of(p.pieces.first()?.block)?;
        let last = doc.index_of(p.pieces.last()?.block)?;
        let blocks = &doc.blocks()[first..=last];
        let whole = |(b, piece): (&Block, &Piece)| {
            // A label, or the content of a callout, stays with its block.
            label_start(b).is_none()
                && !b.kind.is_container()
                && b.depth == blocks[0].depth
                && Part::of(b, 0, b.char_len())
                    .is_some_and(|all| (all.from, all.to) == (piece.from, piece.to))
        };
        if blocks.len() != p.pieces.len() || !blocks.iter().zip(&p.pieces).all(whole) {
            return Some(p);
        }
        let mut free = EMPTY;
        (free.whole, free.left_out) = (p.whole, p.left_out);
        free.blocks = blocks.iter().map(NewBlock::from).collect();
        let base = free.indent();
        let mut sent = Vec::new();
        for b in blocks {
            let part = Part::of(b, 0, b.char_len())?;
            let mut block = free.add(b, &part).paragraph();
            block.kind = b.kind.clone();
            block.indent = b.indent.saturating_sub(base);
            sent.push(block);
        }
        free.finish(&sent)
    }

    /// How far in its list the passage is.
    fn indent(&self) -> u8 {
        let nested = self.blocks.iter().filter(|b| b.kind.nests());
        nested.map(|b| b.indent).min().unwrap_or(0)
    }

    /// Whether a change can have other blocks than the passage.
    pub fn shapes(&self) -> bool {
        !self.blocks.is_empty()
    }

    /// Whether this is the document, rather than what was selected.
    pub fn is_document(&self) -> bool {
        self.document
    }

    /// All the document's text, to be read: with its headings, lists and quotes.
    pub fn document(doc: &Document) -> Option<Passage> {
        let mut p = EMPTY;
        p.document = true;
        let mut blocks = Vec::new();
        for b in doc.blocks() {
            p.left_out |= !sendable(&b.kind) && b.kind != BlockKind::Divider;
            let Some(part) = Part::of(b, 0, b.char_len()) else {
                continue;
            };
            let mut block = p.add(b, &part).paragraph();
            if matches!(
                b.kind,
                BlockKind::Heading(_) | BlockKind::ListItem { .. } | BlockKind::Quote
            ) {
                block.kind = b.kind.clone();
                block.indent = b.indent;
            }
            blocks.push(block);
        }
        p.finish(&blocks)
    }

    fn finish(mut self, blocks: &[NewBlock]) -> Option<Passage> {
        self.sent = feuillet_md::write_blocks(None, blocks)
            .trim_end()
            .to_owned();
        (!self.pieces.is_empty()).then_some(self)
    }

    /// Takes a part of a block into the passage; returns it as it is sent.
    fn add(&mut self, b: &Block, part: &Part) -> Rich {
        let mut out = Rich::default();
        let mut at = part.from;
        for &(from, to) in &part.elements {
            out.push(&Rich::slice(&b.text, &b.spans, at, from));
            let element = Rich::slice(&b.text, &b.spans, from, to);
            self.elements.push(element.clone());
            let number = format!("{OPEN}{}{CLOSE}", self.elements.len());
            // The formatting around it stays; what makes it an element goes.
            let len = char_len(&number);
            let around = element.spans.into_iter().filter(|s| {
                (s.start, s.end) == (0, to - from) && !matches!(s.mark, Mark::Raw | Mark::Code)
            });
            out.push(&Rich {
                text: number,
                spans: around.map(|s| Span::new(0, len, s.mark)).collect(),
            });
            at = to;
        }
        out.push(&Rich::slice(&b.text, &b.spans, at, part.to));
        for s in &mut out.spans {
            if let Mark::Link(url) = &mut s.mark {
                let known = self.links.iter().position(|l| l == url);
                let n = known.unwrap_or_else(|| {
                    self.links.push(url.clone());
                    self.links.len() - 1
                });
                *url = format!("#{}", n + 1);
            }
        }
        self.pieces.push(Piece {
            block: b.id,
            kind: b.kind.clone(),
            from: part.from,
            to: part.to,
            was: Rich::slice(&b.text, &b.spans, part.from, part.to),
        });
        out
    }

    /// The text to send.
    pub fn text(&self) -> &str {
        &self.sent
    }

    /// It is all the document's text, for which the user is asked first.
    pub fn is_whole_document(&self) -> bool {
        self.whole
    }

    /// Something selected is not sent: a table, code, a formula, a picture.
    pub fn leaves_out(&self) -> bool {
        self.left_out
    }

    /// The title that is all the passage: what is written about it goes under it.
    fn title(&self) -> Option<&Piece> {
        match self.pieces.as_slice() {
            [p] if matches!(p.kind, BlockKind::Heading(_) | BlockKind::Callout { .. }) => Some(p),
            _ => None,
        }
    }

    /// Reads the answer to a task that rewrites the passage.
    pub fn read(&self, task: Task, answer: &str) -> Result<Rewrite, Unusable> {
        let parsed = parse(answer);
        if self.shapes() {
            return self.read_blocks(parsed);
        }
        // The user may have asked for less text; what goes is in the comparison they see.
        let loses = task == Task::Change;
        let (n, needed) = (parsed.blocks.len(), self.pieces.len());
        let more = task == Task::Develop && self.grows;
        if parsed.front_matter.is_some() || n < needed || (n > needed && !more) {
            return Err(Unusable);
        }
        let title = self.title().filter(|_| task == Task::Develop);
        let mut elements = vec![0; self.elements.len()];
        let mut links = vec![false; self.links.len()];
        let mut out = Vec::new();
        for (i, b) in parsed.blocks.into_iter().enumerate() {
            let piece = &self.pieces[i.min(needed - 1)];
            if b.kind != BlockKind::Paragraph {
                return Err(Unusable);
            }
            let mut text = b.text;
            if !piece.was.text.contains('\n') {
                text = text.replace('\n', " ");
            }
            let mut marks = b.spans;
            // Source the text didn't have (HTML, a picture) comes in as plain text, a new link without its
            // address.
            self.relink(&mut marks, &mut links);
            out.push(self.restore(&text, &marks, Some(&mut elements))?);
        }
        if let Some(title) = title {
            // The title stays, with what it holds, whether the answer repeats it or not.
            if out.len() > 1 && out[0].text == title.was.text {
                out.remove(0);
            }
            out.insert(0, title.was.clone());
            return if elements.iter().all(|n| *n <= 1) {
                Ok(Rewrite(New::Texts(out)))
            } else {
                Err(Unusable)
            };
        }
        if elements.iter().any(|n| *n > 1)
            || !loses && (elements.contains(&0) || links.contains(&false))
        {
            return Err(Unusable);
        }
        Ok(Rewrite(New::Texts(out)))
    }

    /// Gives the numbered links their addresses back, and notes which ones are there.
    fn relink(&self, marks: &mut Vec<Span>, seen: &mut [bool]) {
        marks.retain_mut(|s| match &mut s.mark {
            Mark::Raw => false,
            Mark::Link(url) => {
                let n = url.strip_prefix('#').and_then(|n| n.parse::<usize>().ok());
                match n.and_then(|n| Some((n - 1, self.links.get(n.checked_sub(1)?)?))) {
                    Some((i, known)) => {
                        seen[i] = true;
                        known.clone_into(url);
                        true
                    }
                    None => false,
                }
            }
            _ => true,
        });
        spans::normalize(marks);
    }

    /// Reads an answer whose blocks take the place of the passage's.
    fn read_blocks(&self, parsed: feuillet_md::Parsed) -> Result<Rewrite, Unusable> {
        if parsed.front_matter.is_some() || parsed.blocks.is_empty() {
            return Err(Unusable);
        }
        let mut elements = vec![0; self.elements.len()];
        let mut links = vec![false; self.links.len()];
        let (depth, base) = (self.blocks[0].depth, self.indent());
        let mut out = Vec::new();
        for mut b in parsed.blocks {
            if b.depth > 0 {
                return Err(Unusable);
            }
            match &mut b.kind {
                BlockKind::Paragraph
                | BlockKind::Heading(_)
                | BlockKind::ListItem { .. }
                | BlockKind::Quote
                | BlockKind::Divider => {}
                // A label it makes up could be another block's.
                BlockKind::Table(t) => t.attrs.id = None,
                BlockKind::Math { attrs } => attrs.id = None,
                BlockKind::Code { .. } => {}
                // HTML, as the text it is.
                BlockKind::Raw => {
                    b = NewBlock::new(BlockKind::Paragraph, b.text.replace('\n', " "));
                }
                BlockKind::Callout { .. }
                | BlockKind::Image { .. }
                | BlockKind::FootnoteDef { .. } => return Err(Unusable),
            }
            if b.kind.is_source() {
                if b.text.contains(OPEN) {
                    return Err(Unusable);
                }
            } else {
                self.relink(&mut b.spans, &mut links);
                let rich = self.restore(&b.text, &b.spans, Some(&mut elements))?;
                (b.text, b.spans) = (rich.text, rich.spans);
            }
            b.depth = depth;
            if b.kind.nests() {
                b.indent = b.indent.saturating_add(base);
            }
            out.push(b);
        }
        if elements.iter().any(|n| *n > 1) {
            return Err(Unusable);
        }
        Ok(Rewrite(New::Blocks(out)))
    }

    /// Reads an answer that is about the document, to be shown beside it: text, with the elements it speaks
    /// of, but no link and nothing to fetch.
    pub fn comments(&self, answer: &str) -> Vec<NewBlock> {
        let mut out = Vec::new();
        for mut b in parse(answer).blocks {
            if b.kind == BlockKind::Divider {
                continue;
            }
            if !matches!(
                b.kind,
                BlockKind::Paragraph
                    | BlockKind::Heading(_)
                    | BlockKind::ListItem { .. }
                    | BlockKind::Quote
            ) {
                // A table, a picture…: its source.
                let source = feuillet_md::write_blocks(None, &[b]);
                b = NewBlock::new(BlockKind::Paragraph, source.trim_end());
            }
            b.spans
                .retain(|s| !matches!(s.mark, Mark::Raw | Mark::Link(_)));
            if let Ok(rich) = self.restore(&b.text, &b.spans, None) {
                (b.text, b.spans) = (rich.text, rich.spans);
            }
            b.spans.retain(|s| s.mark != Mark::Raw);
            b.depth = 0;
            out.push(b);
        }
        out
    }

    /// Puts the elements back in place of their numbers, and counts them in `seen`; without it, a number that
    /// stands for nothing is text.
    fn restore(
        &self,
        text: &str,
        marks: &[Span],
        mut seen: Option<&mut [usize]>,
    ) -> Result<Rich, Unusable> {
        let chars: Vec<char> = text.chars().collect();
        let mut out = Rich::default();
        let mut at = 0;
        while let Some(open) = (at..chars.len()).find(|&i| chars[i] == OPEN) {
            let Some((close, i)) = self.number_at(&chars, open) else {
                if seen.is_some() {
                    return Err(Unusable);
                }
                out.push(&Rich::slice(text, marks, at, open + 1));
                at = open + 1;
                continue;
            };
            let element = &self.elements[i];
            if let Some(seen) = &mut seen {
                seen[i] += 1;
            }
            out.push(&Rich::slice(text, marks, at, open));
            // Its own marks, and the formatting the answer has there.
            let len = char_len(&element.text);
            let mut own = element.spans.clone();
            own.retain(|s| {
                matches!(s.mark, Mark::Raw | Mark::Code) || (s.start, s.end) != (0, len)
            });
            own.extend(
                spans::extract(marks, open, close + 1)
                    .into_iter()
                    .map(|s| Span::new(0, len, s.mark)),
            );
            spans::normalize(&mut own);
            out.push(&Rich {
                text: element.text.clone(),
                spans: own,
            });
            at = close + 1;
        }
        out.push(&Rich::slice(text, marks, at, chars.len()));
        spans::normalize(&mut out.spans);
        Ok(out)
    }

    /// The element whose number is in the brackets that open at `open`: where they close, and its index.
    fn number_at(&self, chars: &[char], open: usize) -> Option<(usize, usize)> {
        let close = (open..chars.len()).find(|&i| chars[i] == CLOSE)?;
        let number: String = chars[open + 1..close].iter().collect();
        let i = number.trim().parse::<usize>().ok()?.checked_sub(1)?;
        (i < self.elements.len()).then_some((close, i))
    }

    /// The passage as it was, in Markdown, to compare.
    pub fn before(&self) -> String {
        if self.shapes() {
            return shown(&self.blocks);
        }
        markdown(self.pieces.iter().map(|p| &p.was))
    }

    /// The passage with the answer in it.
    pub fn after(&self, rewrite: &Rewrite) -> String {
        match &rewrite.0 {
            New::Texts(texts) => markdown(texts.iter()),
            New::Blocks(blocks) => shown(blocks),
        }
    }

    /// What the answer changes, to be taken whole or in part.
    pub fn suggestions(&self, task: Task, rewrite: Rewrite) -> Suggestions {
        Suggestions::new(self, task, rewrite)
    }

    /// Whether the passage is still in the document as it was sent.
    pub fn is_current(&self, doc: &Document) -> bool {
        if self.shapes() {
            return self.place(doc).is_some();
        }
        self.pieces.iter().all(|p| {
            doc.get(p.block).is_some_and(|b| {
                sendable(&b.kind)
                    && p.to <= b.char_len()
                    && Rich::slice(&b.text, &b.spans, p.from, p.to) == p.was
            })
        })
    }

    /// Where the blocks to replace are, if they are all there as they were.
    fn place(&self, doc: &Document) -> Option<std::ops::Range<usize>> {
        let from = doc.index_of(self.pieces.first()?.block)?;
        let range = from..from + self.blocks.len();
        let now = doc.blocks().get(range.clone())?;
        let same = now.iter().zip(&self.blocks);
        same.into_iter()
            .all(|(b, was)| NewBlock::from(b) == *was)
            .then_some(range)
    }

    /// The document's blocks with the answer in them; `None` when the passage has changed since.
    pub fn applied(&self, doc: &Document, rewrite: &Rewrite) -> Option<Vec<NewBlock>> {
        if !self.is_current(doc) {
            return None;
        }
        let mut blocks: Vec<NewBlock> = doc.blocks().iter().map(NewBlock::from).collect();
        let texts = match &rewrite.0 {
            New::Texts(texts) => texts,
            New::Blocks(new) => {
                blocks.splice(self.place(doc)?, new.iter().cloned());
                return Some(blocks);
            }
        };
        for (p, new) in self.pieces.iter().zip(texts) {
            let b = &mut blocks[doc.index_of(p.block)?];
            let mut out = Rich::slice(&b.text, &b.spans, 0, p.from);
            out.push(new);
            out.push(&Rich::slice(&b.text, &b.spans, p.to, char_len(&b.text)));
            spans::normalize(&mut out.spans);
            (b.text, b.spans) = (out.text, out.spans);
        }
        let added = texts.get(self.pieces.len()..).unwrap_or_default();
        if !added.is_empty() {
            self.add_after(doc, &mut blocks, added)?;
        }
        Some(blocks)
    }

    /// Puts the texts an answer adds after the passage's last block.
    fn add_after(&self, doc: &Document, blocks: &mut Vec<NewBlock>, added: &[Rich]) -> Option<()> {
        let p = self.pieces.last()?;
        let i = doc.index_of(p.block)?;
        let was = &doc.blocks()[i];
        let mut new: Vec<NewBlock> = added
            .iter()
            .map(|r| {
                let mut b = r.paragraph();
                b.kind = was.kind.continuation();
                b.indent = was.indent;
                b.depth = was.depth + u8::from(was.kind.is_container());
                b
            })
            .collect();
        // Text after a selection goes on after what was added to it.
        let after = Rich::slice(&was.text, &was.spans, p.to, was.char_len());
        let end = label_start(was).unwrap_or(was.char_len());
        let goes_on = was.text.chars().take(end).skip(p.to);
        if self.title().is_none()
            && goes_on.into_iter().any(|c| !c.is_whitespace())
            && let Some(last) = new.last_mut()
        {
            let b = &mut blocks[i];
            let kept = char_len(&b.text) - char_len(&after.text);
            let before = Rich::slice(&b.text, &b.spans, 0, kept);
            (b.text, b.spans) = (before.text, before.spans);
            let mut all = Rich {
                text: std::mem::take(&mut last.text),
                spans: std::mem::take(&mut last.spans),
            };
            all.push(&after);
            spans::normalize(&mut all.spans);
            (last.text, last.spans) = (all.text, all.spans);
        }
        // The items under an item stay its own.
        let nested = blocks[i + 1..].iter().take_while(|b| {
            was.kind.nests() && b.kind.nests() && b.depth == was.depth && b.indent > was.indent
        });
        let at = i + 1 + nested.count();
        blocks.splice(at..at, new);
        Some(())
    }
}

pub(crate) fn markdown<'a>(texts: impl Iterator<Item = &'a Rich>) -> String {
    let blocks: Vec<NewBlock> = texts.map(Rich::paragraph).collect();
    feuillet_md::write_blocks(None, &blocks)
}

/// Blocks in Markdown, without how deep they are in the document.
pub(crate) fn shown(blocks: &[NewBlock]) -> String {
    let mut blocks = blocks.to_vec();
    for b in &mut blocks {
        b.depth = 0;
    }
    feuillet_md::write_blocks(None, &blocks)
}

fn parse(answer: &str) -> feuillet_md::Parsed {
    let parsed = feuillet_md::parse(answer);
    // The whole answer in a code block, in spite of the instructions.
    match parsed.blocks.as_slice() {
        [b] if matches!(b.kind, BlockKind::Code { .. }) => feuillet_md::parse(&b.text),
        _ => parsed,
    }
}

/// Where the label at the end of a block starts: `{#sec:x}`, ` ^id`.
fn label_start(b: &Block) -> Option<usize> {
    let label = |t: &Token| matches!(t, Token::Attrs(_) | Token::BlockId(_));
    let tokens = inline::tokens(b);
    tokens.iter().find(|t| label(&t.token)).map(|t| t.start)
}

fn sendable(kind: &BlockKind) -> bool {
    kind.is_text() && !kind.is_isolated()
}

/// What can be sent of a block's `from..to`: without the blanks around it, nor the label at its end.
struct Part {
    from: usize,
    to: usize,
    /// The elements to number, in order.
    elements: Vec<(usize, usize)>,
}

impl Part {
    fn of(b: &Block, mut from: usize, mut to: usize) -> Option<Part> {
        if !sendable(&b.kind) || from >= to {
            return None;
        }
        let chars: Vec<char> = b.text.chars().collect();
        let mut elements = Vec::new();
        to = to.min(label_start(b).unwrap_or(to));
        for t in inline::tokens(b) {
            if !matches!(t.token, Token::Attrs(_) | Token::BlockId(_)) {
                elements.push((t.start, t.end));
            }
        }
        // Source with no form of its own (HTML…).
        for s in b.spans.iter().filter(|s| s.mark == Mark::Raw) {
            elements.push((s.start, s.end));
        }
        elements.extend(citations(&chars));
        // Our own brackets, if the text has them.
        let brackets = chars.iter().enumerate();
        elements.extend(
            brackets
                .filter(|(_, c)| [OPEN, CLOSE].contains(c))
                .map(|(i, _)| (i, i + 1)),
        );
        let elements = joined(elements);
        // An element is taken whole.
        for &(a, z) in &elements {
            if a < from && from < z {
                from = a;
            }
            if a < to && to < z {
                to = z;
            }
        }
        while from < to && chars[from].is_whitespace() {
            from += 1;
        }
        while from < to && chars[to - 1].is_whitespace() {
            to -= 1;
        }
        let elements: Vec<_> = elements
            .into_iter()
            .filter(|(a, z)| from <= *a && *z <= to)
            .collect();
        let covered = |i: usize| elements.iter().any(|(a, z)| (*a..*z).contains(&i));
        let words = (from..to).any(|i| chars[i].is_alphabetic() && !covered(i));
        words.then_some(Part { from, to, elements })
    }
}

/// Citations: `[@smith2020, p. 3]`.
pub(crate) fn citations(chars: &[char]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut open = None;
    let mut cites = false;
    for (i, c) in chars.iter().enumerate() {
        match c {
            '[' => (open, cites) = (Some(i), false),
            '\n' => open = None,
            '@' => cites = true,
            ']' => {
                if let Some(from) = open.take().filter(|_| cites) {
                    out.push((from, i + 1));
                }
            }
            _ => {}
        }
    }
    out
}

/// Ranges in order, those that overlap made one.
pub(crate) fn joined(mut ranges: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    ranges.sort_unstable();
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (a, z) in ranges {
        match out.last_mut() {
            Some(last) if a < last.1 => last.1 = last.1.max(z),
            _ => out.push((a, z)),
        }
    }
    out
}
