//! Random edit sequences: the selection stays valid after each step, undoing everything gives back the
//! original document, and redoing everything gives back the edited one.

use feuillet_core::{BlockKind, Document, Editor, Motion, Pos, Selection};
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
}

fn cmd() -> impl Strategy<Value = Cmd> {
    prop_oneof![
        ((0usize..8, 0usize..12), (0usize..8, 0usize..12)).prop_map(|(a, h)| Cmd::Select { a, h }),
        "[a-zé e\u{301}\n.]{1,6}".prop_map(Cmd::Type),
        Just(Cmd::Newline),
        any::<bool>().prop_map(Cmd::Back),
        any::<bool>().prop_map(Cmd::Del),
        (0u8..8, any::<bool>()).prop_map(|(m, e)| Cmd::Move(m, e)),
        (0u8..4).prop_map(Cmd::Kind),
        Just(Cmd::Undo),
        Just(Cmd::Redo),
    ]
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
        Cmd::Type(s) => ed.insert_text(s, t),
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
