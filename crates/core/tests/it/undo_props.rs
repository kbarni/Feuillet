//! Random edit sequences: the selection stays valid after each step, undoing everything gives back the
//! original document, and redoing everything gives back the edited one.

use feuillet_core::containers::callout;
use feuillet_core::table::{self, Table};
use feuillet_core::{
    Attrs, BlockKind, Document, Editor, Mark, Motion, NewBlock, Pos, Selection, model,
};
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
    Insert(u8),
    /// The commands of callouts, code blocks and footnotes.
    Block(u8),
    Drop((usize, usize, u8)),
}

fn cmd() -> impl Strategy<Value = Cmd> {
    prop_oneof![
        1 => ((0usize..8, 0usize..12), (0usize..8, 0usize..12)).prop_map(|(a, h)| Cmd::Select { a, h }),
        1 => "[a-zé e\u{301}\n.*_#>`=~-]{1,6}".prop_map(Cmd::Type),
        1 => Just(Cmd::Newline),
        1 => any::<bool>().prop_map(Cmd::Back),
        1 => any::<bool>().prop_map(Cmd::Del),
        1 => (0u8..8, any::<bool>()).prop_map(|(m, e)| Cmd::Move(m, e)),
        1 => (0u8..4).prop_map(Cmd::Kind),
        1 => Just(Cmd::Undo),
        1 => Just(Cmd::Redo),
        1 => (0u8..6).prop_map(Cmd::Mark),
        1 => any::<bool>().prop_map(Cmd::Link),
        1 => any::<bool>().prop_map(Cmd::Indent),
        1 => Just(Cmd::LineBreak),
        1 => Just(Cmd::Divider),
        1 => Just(Cmd::Check),
        1 => (0usize..8, 0usize..12).prop_map(Cmd::CopyPaste),
        1 => (proptest::char::range('a', 'e'), any::<bool>()).prop_map(Cmd::Replace),
        1 => any::<bool>().prop_map(Cmd::MoveBlocks),
        1 => any::<bool>().prop_map(Cmd::MoveSection),
        1 => Just(Cmd::DeleteBlocks),
        1 => Just(Cmd::Duplicate),
        1 => proptest::option::of("[a-z: ]{0,6}").prop_map(Cmd::FrontMatter),
        1 => (0u8..6).prop_map(Cmd::Insert),
        3 => (0u8..12).prop_map(Cmd::Block),
        1 => (0usize..8, 0usize..9, 0u8..4).prop_map(Cmd::Drop),
    ]
}

/// One block of each kind that keeps its text to itself or holds other blocks.
fn special(n: u8) -> NewBlock {
    match n % 6 {
        0 => NewBlock::new(
            BlockKind::Callout {
                kind: "note".into(),
                folded: None,
            },
            "titre",
        ),
        1 => NewBlock::new(
            BlockKind::Code {
                info: "rust".into(),
            },
            "let a;\nb",
        ),
        2 => NewBlock::new(
            BlockKind::Math {
                attrs: Attrs::default(),
            },
            "x^2",
        ),
        3 => NewBlock::new(
            BlockKind::Table(Table {
                aligns: vec![Default::default(); 2],
                ..Table::default()
            }),
            "a\tbc\n\té e",
        ),
        4 => NewBlock::new(
            BlockKind::Image {
                url: "i.png".into(),
                attrs: Attrs::default(),
            },
            "cap",
        ),
        _ => NewBlock::new(BlockKind::FootnoteDef { label: "1".into() }, "note"),
    }
}

fn start_doc() -> impl Strategy<Value = Document> {
    let block = prop_oneof![
        3 => "[a-zé ]{0,8}".prop_map(|l| NewBlock::new(BlockKind::Paragraph, l)),
        1 => (0u8..6).prop_map(special),
    ];
    prop::collection::vec((block, 0u8..3), 1..6)
        .prop_map(|blocks| Document::from_blocks(blocks.into_iter().map(|(b, d)| b.depth(d))))
}

/// What every edit must keep: depths that follow from the blocks above, whole table grids, and no marks
/// in source.
fn check_structure(doc: &Document) -> Result<(), TestCaseError> {
    let mut max = 0;
    for b in doc.blocks() {
        prop_assert!(b.depth <= max, "a block deeper than its place allows");
        max = model::max_depth_after(b);
        if matches!(b.kind, BlockKind::Table(_)) {
            let shape: Vec<usize> = table::grid(&b.text).iter().map(Vec::len).collect();
            prop_assert_eq!(shape, vec![2, 2], "the grid changed: {:?}", &b.text);
            let marked_sep = b.spans.iter().any(|s| {
                let mut marked = b.text.chars().skip(s.start).take(s.end - s.start);
                marked.any(table::is_sep)
            });
            prop_assert!(!marked_sep, "a mark over a separator");
        }
        prop_assert!(!b.kind.is_source() || b.spans.is_empty());
    }
    Ok(())
}

fn pick(ed: &Editor, (b, o): (usize, usize)) -> Pos {
    let blocks = ed.doc().blocks();
    let blk = &blocks[b % blocks.len()];
    Pos::new(blk.id, o.min(blk.char_len()))
}

fn block_command(ed: &mut Editor, n: u8, t: f64) {
    let block = ed.selection().head.block;
    let callout_of = ed.callout_of(block).unwrap_or(block);
    match n {
        0 => ed.wrap_in_callout(callout("tip", false), t),
        1 => ed.wrap_in_callout(callout("note", true), t),
        2 => ed.unwrap_callout(t),
        3 => ed.set_callout_kind(callout_of, "bug", t),
        4 => ed.set_collapsible(callout_of, true, t),
        5 => ed.set_code_language(block, "python", t),
        6 => ed.turn_into_code(t),
        7 => {
            ed.leave_source(t);
        }
        8 => {
            ed.insert_footnote(t);
        }
        9 => ed.set_footnote_text("1", "é $x$", t),
        10 => {
            ed.delete_unused_footnotes(t);
        }
        _ => {
            for c in "```js".chars() {
                ed.type_text(&c.to_string(), t);
            }
            ed.newline(t);
        }
    }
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
        Cmd::Insert(n) => ed.insert_block(special(*n), t),
        Cmd::Block(n) => block_command(ed, *n, t),
        Cmd::Drop((b, to, depth)) => {
            let from = pick(ed, (*b, 0)).block;
            let before = ed.doc().blocks().get(*to).map(|b| b.id);
            ed.drop_blocks(from, from, before, Some(*depth), t);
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
            check_structure(ed.doc())?;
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
