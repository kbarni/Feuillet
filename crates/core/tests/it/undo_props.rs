//! Random edit sequences: the selection stays valid after each step, undoing everything gives back the
//! original document, and redoing everything gives back the edited one.

use feuillet_core::{BlockKind, Document, Editor, Mark, Motion, NewBlock, Pos, Selection, Span};
use proptest::prelude::*;

#[derive(Clone, Debug)]
enum Cmd {
    Select {
        a: (usize, usize),
        h: (usize, usize),
    },
    Type(String),
    Newline,
    Back(bool),
    Del(bool),
    Move(u8, bool),
    Kind(u8),
    Undo,
    Redo,
    Mark(u8),
    Link(bool),
    Indent(bool),
    LineBreak,
    Divider,
    Check,
    CopyPaste((usize, usize)),
    Replace((char, bool)),
    MoveBlocks(bool),
    MoveSection(bool),
    DeleteBlocks,
    Duplicate,
    FrontMatter(Option<String>),
    Reload(Document),
}

fn cmd() -> impl Strategy<Value = Cmd> {
    prop_oneof![
        ((0usize..8, 0usize..12), (0usize..8, 0usize..12)).prop_map(|(a, h)| Cmd::Select { a, h }),
        "[a-zé e\u{301}\n.*_#>`=~-]{1,6}".prop_map(Cmd::Type),
        Just(Cmd::Newline),
        any::<bool>().prop_map(Cmd::Back),
        any::<bool>().prop_map(Cmd::Del),
        (0u8..8, any::<bool>()).prop_map(|(m, e)| Cmd::Move(m, e)),
        (0u8..4).prop_map(Cmd::Kind),
        Just(Cmd::Undo),
        Just(Cmd::Redo),
        (0u8..6).prop_map(Cmd::Mark),
        any::<bool>().prop_map(Cmd::Link),
        any::<bool>().prop_map(Cmd::Indent),
        Just(Cmd::LineBreak),
        Just(Cmd::Divider),
        Just(Cmd::Check),
        (0usize..8, 0usize..12).prop_map(Cmd::CopyPaste),
        (proptest::char::range('a', 'e'), any::<bool>()).prop_map(Cmd::Replace),
        any::<bool>().prop_map(Cmd::MoveBlocks),
        any::<bool>().prop_map(Cmd::MoveSection),
        Just(Cmd::DeleteBlocks),
        Just(Cmd::Duplicate),
        proptest::option::of("[a-z: ]{0,6}").prop_map(Cmd::FrontMatter),
        disk_doc().prop_map(Cmd::Reload),
    ]
}

/// A version of the document another program could have written: few letters, so some blocks match.
fn disk_doc() -> impl Strategy<Value = Document> {
    let block = ("[ab]{0,3}", 0u8..4, any::<bool>()).prop_map(|(text, kind, bold)| {
        let (kind, indent) = match kind {
            0 => (BlockKind::Heading(1), 0),
            1 => (
                BlockKind::ListItem {
                    ordered: true,
                    checked: None,
                },
                1,
            ),
            _ => (BlockKind::Paragraph, 0),
        };
        let spans = if bold {
            vec![Span::new(0, 2, Mark::Bold)]
        } else {
            Vec::new()
        };
        NewBlock::new(kind, text).spans(spans).indent(indent)
    });
    (
        prop::collection::vec(block, 1..6),
        proptest::option::of("[a-z: ]{0,6}"),
    )
        .prop_map(|(blocks, fm)| {
            let mut doc = Document::from_blocks(blocks);
            doc.front_matter = fm;
            doc
        })
}

fn start_doc() -> impl Strategy<Value = Document> {
    prop::collection::vec("[a-zé ]{0,8}", 1..5).prop_map(|lines| {
        Document::from_blocks(lines.into_iter().map(|l| (BlockKind::Paragraph, l)))
    })
}

fn pick(ed: &Editor, (b, o): (usize, usize)) -> Pos {
    let blocks = ed.doc().blocks();
    let blk = &blocks[b % blocks.len()];
    Pos::new(blk.id, o.min(blk.char_len()))
}

/// Everything in the document except block ids, which differ between two reads of a file.
fn content(doc: &Document) -> impl PartialEq + std::fmt::Debug {
    let blocks: Vec<_> = doc
        .blocks()
        .iter()
        .map(|b| (b.kind.clone(), b.text.clone(), b.spans.clone(), b.indent))
        .collect();
    (doc.front_matter.clone(), blocks)
}

fn run(ed: &mut Editor, c: &Cmd, t: f64) {
    const MOTIONS: [Motion; 8] = [
        Motion::Left,
        Motion::Right,
        Motion::WordLeft,
        Motion::WordRight,
        Motion::BlockStart,
        Motion::BlockEnd,
        Motion::DocStart,
        Motion::DocEnd,
    ];
    match c {
        Cmd::Select { a, h } => {
            let sel = Selection {
                anchor: pick(ed, *a),
                head: pick(ed, *h),
            };
            ed.set_selection(sel);
        }
        // Typing char by char also exercises the Markdown shortcuts.
        Cmd::Type(s) => {
            for c in s.chars() {
                ed.type_text(&c.to_string(), t);
            }
        }
        Cmd::Newline => ed.newline(t),
        Cmd::Back(w) => ed.delete_backward(*w, t),
        Cmd::Del(w) => ed.delete_forward(*w, t),
        Cmd::Move(m, e) => ed.move_caret(MOTIONS[*m as usize], *e),
        Cmd::Kind(k) => {
            let kind = match k {
                0 => BlockKind::Paragraph,
                1 => BlockKind::Heading(2),
                2 => BlockKind::ListItem {
                    ordered: false,
                    checked: Some(false),
                },
                _ => BlockKind::Quote,
            };
            ed.set_kind(kind, t);
        }
        Cmd::Undo => ed.undo(),
        Cmd::Redo => ed.redo(),
        Cmd::Mark(m) => {
            let mark = [
                Mark::Bold,
                Mark::Italic,
                Mark::Code,
                Mark::Highlight,
                Mark::Strike,
                Mark::Underline,
            ][*m as usize % 6]
                .clone();
            ed.toggle_mark(mark, t);
        }
        Cmd::Link(on) => ed.set_link(on.then(|| "https://example.org".to_owned()), t),
        Cmd::Indent(i) => ed.indent(if *i { 1 } else { -1 }, t),
        Cmd::LineBreak => ed.line_break(t),
        Cmd::Divider => ed.insert_divider(t),
        Cmd::Check => ed.toggle_checked(t),
        Cmd::MoveBlocks(up) => ed.move_blocks(*up, t),
        Cmd::MoveSection(up) => ed.move_section(None, *up, t),
        Cmd::DeleteBlocks => ed.delete_blocks(t),
        Cmd::Duplicate => ed.duplicate_blocks(t),
        Cmd::FrontMatter(f) => ed.set_front_matter(f.clone(), t),
        Cmd::Reload(disk) => {
            ed.replace_document(disk, t);
            assert_eq!(content(ed.doc()), content(disk));
        }
        Cmd::Replace((c, long)) => {
            let found = feuillet_core::find::find_all(ed.doc(), &c.to_string(), Default::default());
            ed.replace(&found, if *long { "é\nz" } else { "" }, t);
        }
        Cmd::CopyPaste(at) => {
            let frag = ed.selected_fragment();
            let to = pick(ed, *at);
            ed.set_selection(Selection::caret(to));
            ed.insert_fragment(&frag, t);
        }
    }
}

proptest! {
    #[test]
    fn undo_all_restores_and_redo_all_replays(start in start_doc(), cmds in prop::collection::vec(cmd(), 1..40)) {
        let mut ed = Editor::new(start.clone());
        for (i, c) in cmds.iter().enumerate() {
            // Alternate short and long pauses so some steps join bursts and some don't.
            run(&mut ed, c, i as f64 * if i % 3 == 0 { 2.0 } else { 0.2 });
            prop_assert!(ed.selection().is_valid(ed.doc()), "invalid selection after {:?}", c);
            prop_assert!(!ed.doc().is_empty());
        }
        // Trailing undos are part of the sequence: go to the furthest state first.
        while ed.can_redo() {
            ed.redo();
        }
        let edited = ed.doc().clone();
        while ed.can_undo() {
            ed.undo();
            prop_assert!(ed.selection().is_valid(ed.doc()));
        }
        prop_assert!(ed.doc().same_content(&start));
        while ed.can_redo() {
            ed.redo();
        }
        prop_assert!(ed.doc().same_content(&edited));
    }
}
