//! Random edit sequences: the selection stays valid after each step, undoing everything gives back the
//! original document, and redoing everything gives back the edited one.

use feuillet_core::containers::callout;
use feuillet_core::count::{Counter, count_document};
use feuillet_core::map::Step;
use feuillet_core::table::{self, Table};
use feuillet_core::typography::{Options, Typography};
use feuillet_core::{
    Align, Attrs, BlockId, BlockKind, Document, Editor, Mark, Motion, NewBlock, Pos, Selection,
    TableAction, model,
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
    InlineMath,
    LeaveBlock,
    EquationLabel(u8),
    Command(usize),
    ReplaceDocument(Document),
    Image(u8),
    Table(TableAction),
    PasteTabs(String),
    Caption(String, String),
    LinkAnchor,
    Complete((usize, usize)),
    /// A command of the mind map on a block, and the block it is put under.
    Idea((u8, usize, usize)),
}

const TABLE_ACTIONS: [TableAction; 18] = [
    TableAction::NextCell,
    TableAction::PreviousCell,
    TableAction::RowAbove,
    TableAction::RowBelow,
    TableAction::ColumnLeft,
    TableAction::ColumnRight,
    TableAction::DeleteRow,
    TableAction::DeleteColumn,
    TableAction::MoveRowUp,
    TableAction::MoveRowDown,
    TableAction::MoveColumnLeft,
    TableAction::MoveColumnRight,
    TableAction::SortAscending,
    TableAction::SortDescending,
    TableAction::Align(Align::Right),
    TableAction::MergeCells,
    TableAction::MergeCells,
    TableAction::SplitCells,
];

/// The number of cells in each row of a table.
fn shape(text: &str) -> Vec<usize> {
    table::grid(text).iter().map(Vec::len).collect()
}

/// The tables of a document and their shapes.
fn shapes(doc: &Document) -> Vec<(BlockId, Vec<usize>)> {
    let tables = doc.blocks().iter();
    tables
        .filter(|b| matches!(b.kind, BlockKind::Table(_)))
        .map(|b| (b.id, shape(&b.text)))
        .collect()
}

fn cmd() -> impl Strategy<Value = Cmd> {
    prop_oneof![
        ((0usize..8, 0usize..12), (0usize..8, 0usize..12)).prop_map(|(a, h)| Cmd::Select { a, h }),
        "[a-zé e\u{301}\n.*_#>`=~\"':;!?$<\\[-]{1,6}".prop_map(Cmd::Type),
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
        (0u8..6).prop_map(Cmd::Insert),
        Just(Cmd::InlineMath),
        Just(Cmd::LeaveBlock),
        (0u8..3).prop_map(Cmd::EquationLabel),
        (0usize..4).prop_map(Cmd::Command),
        start_doc().prop_map(Cmd::ReplaceDocument),
        (0u8..5).prop_map(Cmd::Image),
        // Three of them, to have enough on the few tables there are.
        prop::sample::select(TABLE_ACTIONS.to_vec()).prop_map(Cmd::Table),
        prop::sample::select(TABLE_ACTIONS.to_vec()).prop_map(Cmd::Table),
        prop::sample::select(TABLE_ACTIONS.to_vec()).prop_map(Cmd::Table),
        "[a-c1-3\t\n]{1,8}".prop_map(Cmd::PasteTabs),
        ("[a-c ]{0,4}", "[a-c:]{0,3}").prop_map(|(c, l)| Cmd::Caption(c, l)),
        Just(Cmd::LinkAnchor),
        (0usize..8, 0usize..12).prop_map(Cmd::Complete),
        (0u8..9, 0usize..8, 0usize..8).prop_map(Cmd::Idea),
        // More of these too: there are twelve of them.
        (0u8..12).prop_map(Cmd::Block),
        (0u8..12).prop_map(Cmd::Block),
        (0usize..8, 0usize..9, 0u8..4).prop_map(Cmd::Drop),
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

pub fn start_doc() -> impl Strategy<Value = Document> {
    let block = prop_oneof![
        3 => "[a-zé ]{0,8}".prop_map(|l| NewBlock::new(BlockKind::Paragraph, l)),
        1 => (0u8..6).prop_map(special),
    ];
    prop::collection::vec((block, 0u8..3), 1..6)
        .prop_map(|blocks| Document::from_blocks(blocks.into_iter().map(|(b, d)| b.depth(d))))
}

/// What every edit must keep: depths that follow from the blocks above, whole table grids, and no marks
/// in source.
pub fn check_structure(doc: &Document) -> Result<(), TestCaseError> {
    let mut max = 0;
    for b in doc.blocks() {
        prop_assert!(b.depth <= max, "a block deeper than its place allows");
        max = model::max_depth_after(b);
        if let BlockKind::Table(t) = &b.kind {
            let cols = t.aligns.len();
            let grid = table::grid(&b.text);
            let mut taken = vec![vec![0; cols]; grid.len()];
            let places: Vec<_> = t.places(&grid).into_iter().flatten().collect();
            for a in &places {
                let inside = a.bottom() <= grid.len() && a.right() <= cols;
                prop_assert!(inside, "{:?} is out of {:?}", a, &b.text);
                for row in &mut taken[a.row..a.bottom()] {
                    row[a.col..a.right()].iter_mut().for_each(|n| *n += 1);
                }
            }
            let whole = cols > 0 && taken.iter().flatten().all(|n| *n == 1);
            prop_assert!(whole, "not one cell for each place: {:?} {:?}", t, &b.text);
            let merged: Vec<_> = places.iter().copied().filter(|a| a.is_merged()).collect();
            prop_assert_eq!(&merged, &t.merged, "in reading order");
            let starts = (0..cols).all(|c| places.iter().any(|a| a.col == c));
            prop_assert!(starts, "a column nobody can see: {:?}", t);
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
        Cmd::Idea((what, a, b)) => {
            let at = |n: &usize| ed.doc().blocks()[n % ed.doc().len()].id;
            let (a, b) = (at(a), at(b));
            let task = BlockKind::ListItem {
                ordered: false,
                checked: Some(false),
            };
            // What is refused must change nothing, which the checks after each command see.
            let _ = match what {
                0 | 1 => ed.add_idea(Some(a), *what == 0, t).map(|_| ()),
                2 => ed.put_idea(a, Some(b), t),
                3 => ed.move_idea(a, Step::Up, t),
                4 => ed.move_idea(a, Step::Down, t),
                5 => ed.move_idea(a, Step::In, t),
                6 => ed.move_idea(a, Step::Out, t),
                7 => ed.turn_idea(a, &task, t),
                _ => ed.turn_idea(a, &BlockKind::Heading(1), t),
            };
        }
        Cmd::DeleteBlocks => ed.delete_blocks(t),
        Cmd::Duplicate => ed.duplicate_blocks(t),
        Cmd::FrontMatter(f) => ed.set_front_matter(f.clone(), t),
        Cmd::Table(a) => {
            ed.table_action(*a, t);
        }
        Cmd::PasteTabs(s) => ed.insert_text(s, t),
        Cmd::Caption(caption, label) => {
            let _ = ed.set_table_caption(ed.selection().head.block, caption, label, t);
        }
        Cmd::Insert(n) => ed.insert_block(special(*n), t),
        Cmd::Block(n) => block_command(ed, *n, t),
        Cmd::Drop((b, to, depth)) => {
            let from = pick(ed, (*b, 0)).block;
            let before = ed.doc().blocks().get(*to).map(|b| b.id);
            ed.drop_blocks(from, from, before, Some(*depth), t);
        }
        Cmd::InlineMath => ed.toggle_inline_math(t),
        Cmd::LeaveBlock => ed.leave_block(t),
        Cmd::EquationLabel(n) => {
            let block = ed.selection().head.block;
            // Refused labels must leave the document alone: covered by the undo check.
            let _ = ed.set_equation_label(block, ["", "a", "é b"][*n as usize % 3], t);
        }
        // Like a suggestion accepted: not across a table's separators, which it never is asked to be.
        Cmd::Command(n) => {
            let head = ed.selection().head;
            let from = head.offset.saturating_sub(*n);
            let ok = ed.doc().get(head.block).is_some_and(|b| {
                let mut typed = b.text.chars().skip(from).take(head.offset - from);
                b.kind != BlockKind::Divider && !typed.any(table::is_sep)
            });
            if ok {
                ed.complete_command(from, head.offset, "\\frac{}{}", 6, t);
            }
        }
        Cmd::ReplaceDocument(d) => {
            let blocks = d.blocks().iter().map(NewBlock::from).collect();
            ed.replace_document(blocks, d.front_matter.clone(), t);
        }
        Cmd::Image(n) => {
            // On the caret's block, whatever it is: only a picture changes.
            let id = ed.selection().head.block;
            match n {
                0 => ed.set_image_attr(id, "width", Some("50%"), t),
                1 => ed.set_image_attr(id, "width", None, t),
                2 => ed.set_image_caption(id, "é\nz", t),
                3 => ed.set_image_url(id, "b.png", t),
                _ => {
                    let _ = ed.set_image_label(id, "x", t);
                }
            }
        }
        Cmd::LinkAnchor => {
            ed.link_anchor(ed.selection().head.block, t);
        }
        Cmd::Complete(at) => {
            let to = pick(ed, *at);
            let from = Pos::new(to.block, to.offset.saturating_sub(3));
            // Links are completed where text is typed, inside one cell of a table.
            let one_text = ed.doc().get(to.block).is_some_and(|b| {
                let typed = b
                    .text
                    .chars()
                    .skip(from.offset)
                    .take(to.offset - from.offset);
                b.kind.is_text() && !typed.into_iter().any(table::is_sep)
            });
            if one_text {
                ed.complete_typed(from, to, "[[N]]", true, t);
            }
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
        let mut counter = Counter::default();
        ed.set_typography(Typography::new(["fr", "en", "sv"][cmds.len() % 3], Options::ALL));
        for (i, c) in cmds.iter().enumerate() {
            // Alternate short and long pauses so some steps join bursts and some don't.
            let before = shapes(ed.doc());
            run(&mut ed, c, i as f64 * if i % 3 == 0 { 2.0 } else { 0.2 });
            prop_assert!(ed.selection().is_valid(ed.doc()), "invalid selection after {:?}", c);
            prop_assert!(!ed.doc().is_empty());
            check_structure(ed.doc())?;
            prop_assert_eq!(counter.count(ed.doc()), count_document(ed.doc()), "after {:?}", c);
            // Only the table commands, pastes and a replaced document change a grid.
            let may_change = matches!(
                c,
                Cmd::Table(_) | Cmd::PasteTabs(_) | Cmd::CopyPaste(_) | Cmd::ReplaceDocument(_) | Cmd::Undo | Cmd::Redo
            );
            for (id, shape) in shapes(ed.doc()) {
                let old = before.iter().find(|(b, _)| *b == id);
                prop_assert!(
                    may_change || old.is_none_or(|(_, s)| *s == shape),
                    "{:?} changed the grid",
                    c
                );
            }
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
