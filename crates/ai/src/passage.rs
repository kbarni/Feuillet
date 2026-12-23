//! What is sent of a document, and how the answer goes back into it.
//!
//! Each block of the passage is sent as a paragraph of Markdown. What the model has no business with is
//! replaced by a number: the addresses of links (which can be file names and paths), formulas, notes,
//! references, wiki links and inline pictures. Tables, code, formulas and Markdown the editor can't
//! represent are not sent at all. An answer is used only if it has the same paragraphs and all the numbers,
//! so it can't lose a note or change what the document is made of.

use feuillet_core::inline::{self, Token};
use feuillet_core::text::{byte_of, char_len};
use feuillet_core::{Block, BlockId, BlockKind, Document, Mark, NewBlock, Selection, Span, spans};

/// The brackets around the number that stands for an element.
const OPEN: char = '\u{27e6}';
const CLOSE: char = '\u{27e7}';

/// Some text with its marks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Rich {
    text: String,
    spans: Vec<Span>,
}

impl Rich {
    fn slice(text: &str, marks: &[Span], from: usize, to: usize) -> Rich {
        Rich {
            text: text[byte_of(text, from)..byte_of(text, to)].to_owned(),
            spans: spans::extract(marks, from, to),
        }
    }

    fn push(&mut self, other: &Rich) {
        self.spans = spans::concat(&self.spans, char_len(&self.text), &other.spans);
        self.text.push_str(&other.text);
    }

    fn paragraph(&self) -> NewBlock {
        NewBlock::new(BlockKind::Paragraph, self.text.clone()).spans(self.spans.clone())
    }
}

/// The part of a block that is sent.
#[derive(Clone, Debug)]
struct Piece {
    block: BlockId,
    from: usize,
    to: usize,
    was: Rich,
}

/// The part of a document a command works on.
#[derive(Clone, Debug)]
pub struct Passage {
    pieces: Vec<Piece>,
    /// What the numbers in brackets stand for.
    elements: Vec<Rich>,
    /// What the numbered addresses stand for.
    links: Vec<String>,
    sent: String,
    whole: bool,
    left_out: bool,
}

/// An answer, ready to take the place of the passage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rewrite(Vec<Rich>);

/// The answer has other paragraphs than the text, or lacks a link, a note or a formula of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unusable;

impl Passage {
    /// The selected text, or the caret's block. `None` when there is nothing to send in it.
    pub fn new(doc: &Document, sel: Selection) -> Option<Passage> {
        let mut p = Passage {
            pieces: Vec::new(),
            elements: Vec::new(),
            links: Vec::new(),
            sent: String::new(),
            whole: true,
            left_out: false,
        };
        let mut blocks = Vec::new();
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
            }
        }
        p.sent = feuillet_md::write_blocks(None, &blocks)
            .trim_end()
            .to_owned();
        (!p.pieces.is_empty()).then_some(p)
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

    /// Reads an answer.
    pub fn read(&self, answer: &str) -> Result<Rewrite, Unusable> {
        let mut parsed = feuillet_md::parse(answer);
        // The whole answer in a code block, in spite of the instructions.
        if let [b] = parsed.blocks.as_slice()
            && matches!(b.kind, BlockKind::Code { .. })
        {
            parsed = feuillet_md::parse(&b.text.clone());
        }
        if parsed.front_matter.is_some() || parsed.blocks.len() != self.pieces.len() {
            return Err(Unusable);
        }
        let mut elements = vec![0; self.elements.len()];
        let mut links = vec![false; self.links.len()];
        let mut out = Vec::new();
        for (b, piece) in parsed.blocks.into_iter().zip(&self.pieces) {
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
            marks.retain_mut(|s| match &mut s.mark {
                Mark::Raw => false,
                Mark::Link(url) => {
                    let n = url.strip_prefix('#').and_then(|n| n.parse::<usize>().ok());
                    match n.and_then(|n| Some((n - 1, self.links.get(n.checked_sub(1)?)?))) {
                        Some((i, known)) => {
                            links[i] = true;
                            known.clone_into(url);
                            true
                        }
                        None => false,
                    }
                }
                _ => true,
            });
            spans::normalize(&mut marks);
            out.push(self.restore(&text, &marks, &mut elements)?);
        }
        if elements.iter().any(|n| *n != 1) || links.contains(&false) {
            return Err(Unusable);
        }
        Ok(Rewrite(out))
    }

    /// Puts the elements back in place of their numbers, and counts them.
    fn restore(&self, text: &str, marks: &[Span], seen: &mut [usize]) -> Result<Rich, Unusable> {
        let chars: Vec<char> = text.chars().collect();
        let mut out = Rich::default();
        let mut at = 0;
        while let Some(open) = (at..chars.len()).find(|&i| chars[i] == OPEN) {
            let close = (open..chars.len())
                .find(|&i| chars[i] == CLOSE)
                .ok_or(Unusable)?;
            let number: String = chars[open + 1..close].iter().collect();
            let n: usize = number.trim().parse().map_err(|_| Unusable)?;
            let i = n.checked_sub(1).ok_or(Unusable)?;
            let element = self.elements.get(i).ok_or(Unusable)?;
            seen[i] += 1;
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

    /// The passage as it was, in Markdown, to compare.
    pub fn before(&self) -> String {
        markdown(self.pieces.iter().map(|p| &p.was))
    }

    /// The passage with the answer in it.
    pub fn after(&self, rewrite: &Rewrite) -> String {
        markdown(rewrite.0.iter())
    }

    /// Whether the passage is still in the document as it was sent.
    pub fn is_current(&self, doc: &Document) -> bool {
        self.pieces.iter().all(|p| {
            doc.get(p.block).is_some_and(|b| {
                sendable(&b.kind)
                    && p.to <= b.char_len()
                    && Rich::slice(&b.text, &b.spans, p.from, p.to) == p.was
            })
        })
    }

    /// The document's blocks with the answer in them; `None` when the passage has changed since.
    pub fn applied(&self, doc: &Document, rewrite: &Rewrite) -> Option<Vec<NewBlock>> {
        if !self.is_current(doc) {
            return None;
        }
        let mut blocks: Vec<NewBlock> = doc.blocks().iter().map(NewBlock::from).collect();
        for (p, new) in self.pieces.iter().zip(&rewrite.0) {
            let b = &mut blocks[doc.index_of(p.block)?];
            let mut out = Rich::slice(&b.text, &b.spans, 0, p.from);
            out.push(new);
            out.push(&Rich::slice(&b.text, &b.spans, p.to, char_len(&b.text)));
            spans::normalize(&mut out.spans);
            (b.text, b.spans) = (out.text, out.spans);
        }
        Some(blocks)
    }
}

fn markdown<'a>(texts: impl Iterator<Item = &'a Rich>) -> String {
    let blocks: Vec<NewBlock> = texts.map(Rich::paragraph).collect();
    feuillet_md::write_blocks(None, &blocks)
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
        for t in inline::tokens(b) {
            if matches!(t.token, Token::Attrs(_) | Token::BlockId(_)) {
                to = to.min(t.start);
            } else {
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
fn citations(chars: &[char]) -> Vec<(usize, usize)> {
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
fn joined(mut ranges: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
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
