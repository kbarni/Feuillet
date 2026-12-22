//! Callouts, code blocks and footnotes: what their commands do, and how blocks move around callouts.

use feuillet_core::containers::callout;
use feuillet_core::{
    BlockAction, BlockKind, Document, Editor, Mark, NewBlock, Pos, Selection, Span, footnotes,
    model, slash,
};
use proptest::prelude::*;

const ITEM: BlockKind = BlockKind::ListItem {
    ordered: false,
    checked: None,
};

fn note(title: &str) -> NewBlock {
    NewBlock::new(callout("note", false), title)
}

fn para(text: &str) -> NewBlock {
    NewBlock::new(BlockKind::Paragraph, text)
}

fn heading(level: u8, text: &str) -> NewBlock {
    NewBlock::new(BlockKind::Heading(level), text)
}

fn code(info: &str, text: &str) -> NewBlock {
    NewBlock::new(BlockKind::Code { info: info.into() }, text)
}

fn def(label: &str, text: &str) -> NewBlock {
    NewBlock::new(
        BlockKind::FootnoteDef {
            label: label.into(),
        },
        text,
    )
}

fn editor(blocks: Vec<NewBlock>) -> Editor {
    Editor::new(Document::from_blocks(blocks))
}

fn select(ed: &mut Editor, a: (usize, usize), h: (usize, usize)) {
    let at = |ed: &Editor, (b, o): (usize, usize)| Pos::new(ed.doc().blocks()[b].id, o);
    let sel = Selection {
        anchor: at(ed, a),
        head: at(ed, h),
    };
    ed.set_selection(sel);
}

fn caret(ed: &mut Editor, b: usize, o: usize) {
    select(ed, (b, o), (b, o));
}

fn type_str(ed: &mut Editor, s: &str) {
    for c in s.chars() {
        ed.type_text(&c.to_string(), 0.0);
    }
}

/// The outline of a document: each block's text, indented by its depth.
fn shape(ed: &Editor) -> String {
    let line = |b: &model::Block| format!("{}{}", ">".repeat(b.depth.into()), b.text);
    let lines: Vec<String> = ed.doc().blocks().iter().map(line).collect();
    lines.join(" ")
}

#[test]
fn a_block_moves_through_a_callout_one_step_at_a_time() {
    let mut ed = editor(vec![para("x"), note("T"), para("a").depth(1), para("b")]);
    caret(&mut ed, 0, 0);
    let steps = ["T >x >a b", "T >a >x b", "T >a x b", "T >a b x"];
    for s in steps {
        ed.move_blocks(false, 0.0);
        assert_eq!(shape(&ed), s);
    }
    ed.move_blocks(false, 0.0);
    assert_eq!(shape(&ed), steps[3], "nothing below");
    for s in steps.iter().rev().skip(1).chain(&["x T >a b"]) {
        ed.move_blocks(true, 0.0);
        assert_eq!(shape(&ed), *s);
    }
}

#[test]
fn a_callout_moves_with_its_content_and_enters_another_one_whole() {
    let mut ed = editor(vec![
        note("T"),
        para("t").depth(1),
        note("U"),
        para("u").depth(1),
    ]);
    caret(&mut ed, 0, 0);
    ed.move_blocks(false, 0.0);
    assert_eq!(shape(&ed), "U >T >>t >u");
    // A selection that starts in a callout and ends after it takes the callout whole.
    let mut ed = editor(vec![para("x"), note("T"), para("t").depth(1), para("y")]);
    select(&mut ed, (2, 0), (3, 1));
    ed.move_blocks(true, 0.0);
    assert_eq!(shape(&ed), "T >t y x");
}

#[test]
fn a_drop_takes_the_depth_of_its_place() {
    let start = || {
        editor(vec![
            para("x"),
            note("T"),
            para("a").depth(1),
            para("b"),
            def("1", "n"),
        ])
    };
    let ids = |ed: &Editor| -> Vec<_> { ed.doc().blocks().iter().map(|b| b.id).collect() };
    let mut ed = start();
    let id = ids(&ed);
    ed.move_blocks_to(id[0], id[0], Some(id[2]), 0.0);
    assert_eq!(shape(&ed), "T >x >a b n");
    // The end of the callout and the place after it are the same gap, told apart by the depth.
    for (depth, want) in [(1, "T >a >x b n"), (0, "T >a x b n"), (9, "T >a >x b n")] {
        let mut ed = start();
        let id = ids(&ed);
        ed.drop_blocks(id[0], id[0], Some(id[3]), Some(depth), 0.0);
        assert_eq!(shape(&ed), want);
    }
    // At the end of the document: before the notes. Notes don't go into callouts.
    let mut ed = start();
    let id = ids(&ed);
    ed.move_blocks_to(id[0], id[0], None, 0.0);
    assert_eq!(shape(&ed), "T >a b x n");
    ed.move_blocks_to(id[4], id[4], Some(id[2]), 1.0);
    assert_eq!(shape(&ed), "T >a n b x");
    // Not into itself.
    let before = shape(&ed);
    ed.move_blocks_to(id[1], id[1], Some(id[2]), 2.0);
    assert_eq!(shape(&ed), before);
}

#[test]
fn sections_stay_in_their_callout_and_above_the_notes() {
    let mut ed = editor(vec![
        heading(2, "A"),
        note("T"),
        heading(2, "C1").depth(1),
        para("c").depth(1),
        heading(2, "C2").depth(1),
        heading(2, "B"),
        def("1", "n"),
    ]);
    let id: Vec<_> = ed.doc().blocks().iter().map(|b| b.id).collect();
    let start = shape(&ed);
    // C2 is the last heading of the callout: B, outside, isn't its sibling.
    ed.move_section(Some(id[4]), false, 0.0);
    ed.move_section_to(id[4], Some(id[0]), 0.0);
    ed.move_section_to(id[0], Some(id[4]), 0.0);
    assert_eq!(shape(&ed), start);
    ed.move_section(Some(id[2]), false, 0.0);
    assert_eq!(shape(&ed), "A T >C2 >C1 >c B n");
    // The section of A holds the whole callout, and the notes stay at the end.
    ed.move_section(Some(id[0]), false, 0.0);
    assert_eq!(shape(&ed), "B A T >C2 >C1 >c n");
    // A caret in a callout without headings is in the section around it.
    let mut ed = editor(vec![
        heading(1, "A"),
        heading(1, "B"),
        note("T"),
        para("c").depth(1),
    ]);
    caret(&mut ed, 3, 0);
    ed.move_section(None, true, 0.0);
    assert_eq!(shape(&ed), "B T >c A");
}

#[test]
fn wrapping_and_unwrapping_are_inverse_and_keep_what_is_inside() {
    let mut ed = editor(vec![
        para("a"),
        note("T"),
        para("t").depth(1),
        NewBlock::new(ITEM, "i"),
        para("b"),
    ]);
    select(&mut ed, (0, 0), (3, 1));
    ed.wrap_in_callout(callout("tip", false), 0.0);
    assert_eq!(shape(&ed), " >a >T >>t >i b");
    assert_eq!(ed.selection().head, Pos::new(ed.doc().first().id, 0));
    ed.unwrap_callout(1.0);
    assert_eq!(shape(&ed), "a T >t i b");
    // The nearest callout, and a title with text stays as a paragraph.
    caret(&mut ed, 2, 0);
    ed.unwrap_callout(2.0);
    assert_eq!(shape(&ed), "a T t i b");
    assert_eq!(ed.doc().blocks()[1].kind, BlockKind::Paragraph);
}

#[test]
fn an_unwrapped_callout_after_another_one_doesnt_join_it() {
    let mut ed = editor(vec![
        note("T"),
        para("t").depth(1),
        note(""),
        para("u").depth(1),
    ]);
    caret(&mut ed, 3, 0);
    ed.unwrap_callout(0.0);
    assert_eq!(shape(&ed), "T >t u");
}

#[test]
fn typing_the_markdown_of_a_callout_or_a_code_block_makes_one() {
    for (typed, folded) in [("> [!warning] Gare", None), ("[!faq]- Q", Some(true))] {
        let mut ed = editor(vec![para("")]);
        type_str(&mut ed, typed);
        let b = ed.doc().first();
        assert!(
            matches!(&b.kind, BlockKind::Callout { folded: f, .. } if *f == folded),
            "{typed}: {:?}",
            b.kind
        );
        assert!(!b.text.contains('['), "the title only: {}", b.text);
    }
    let mut ed = editor(vec![para("")]);
    type_str(&mut ed, "```rust");
    ed.newline(0.0);
    let info = "rust".to_owned();
    assert_eq!(ed.doc().first().kind, BlockKind::Code { info });
    assert_eq!(ed.doc().first().text, "");
    ed.undo();
    assert_eq!(ed.doc().first().text, "```rust");
}

#[test]
fn enter_around_a_callout_title_and_after_a_list_inside() {
    let mut ed = editor(vec![note("T"), NewBlock::new(ITEM, "i").depth(1)]);
    caret(&mut ed, 0, 0);
    ed.newline(0.0);
    assert_eq!(shape(&ed), " T >i", "an empty line above the callout");
    // From the end of a list: an empty item becomes a line of the callout, then leaves it.
    caret(&mut ed, 2, 1);
    for _ in 0..3 {
        ed.newline(1.0);
    }
    assert_eq!(shape(&ed), " T >i ");
    assert_eq!(ed.doc().last().kind, BlockKind::Paragraph);
}

#[test]
fn the_slash_menu_makes_a_callout_around_the_block() {
    let action = |name| {
        let e = slash::entries().into_iter().find(|e| e.name == name);
        e.map_or(BlockAction::Divider, |e| e.action)
    };
    let mut ed = editor(vec![para("texte /call")]);
    let id = ed.doc().first().id;
    ed.convert_typed(Pos::new(id, 6), Pos::new(id, 11), action("Callout"), 0.0);
    assert_eq!(shape(&ed), " >texte ");
    assert_eq!(ed.selection().head, Pos::new(id, 6), "goes on in the text");
    ed.undo();
    assert_eq!(shape(&ed), "texte /call");
    ed.convert_typed(Pos::new(id, 5), Pos::new(id, 11), action("Footnote"), 1.0);
    assert_eq!(shape(&ed), "texte[^1] ");
    assert_eq!(ed.selection().head, Pos::new(id, 9));
}

#[test]
fn code_lines_are_indented_and_enter_keeps_the_indentation() {
    let mut ed = editor(vec![code("", "a\n  b\n\nc")]);
    select(&mut ed, (0, 0), (0, 5));
    ed.indent(1, 0.0);
    assert_eq!(ed.doc().first().text, "  a\n    b\n\nc");
    ed.indent(-1, 1.0);
    ed.indent(-1, 2.0);
    assert_eq!(ed.doc().first().text, "a\nb\n\nc", "never cuts text");
    ed.undo();
    caret(&mut ed, 0, 5);
    ed.newline(3.0);
    assert_eq!(ed.doc().first().text, "a\n  b\n  \n\nc");
    // Enter over a selection stays in the block.
    select(&mut ed, (0, 0), (0, 5));
    ed.newline(4.0);
    assert_eq!(ed.doc().len(), 1);
}

#[test]
fn leaving_code_goes_below_or_makes_a_line_in_the_same_callout() {
    let mut ed = editor(vec![note("T"), code("", "x").depth(1), para("après")]);
    caret(&mut ed, 1, 1);
    ed.toggle_checked(0.0);
    assert_eq!(shape(&ed), "T >x > après");
    caret(&mut ed, 1, 1);
    ed.toggle_checked(1.0);
    assert_eq!(shape(&ed), "T >x > après", "goes to the line already there");
    assert_eq!(ed.selection().head.block, ed.doc().blocks()[2].id);
}

#[test]
fn selected_blocks_become_one_code_block() {
    let mut ed = editor(vec![
        para("x"),
        NewBlock::new(ITEM, "a").spans(vec![Span::new(0, 1, Mark::Bold)]),
        para("b"),
        para("y"),
    ]);
    select(&mut ed, (1, 0), (2, 1));
    ed.turn_into_code(0.0);
    assert_eq!(shape(&ed), "x a\nb y");
    assert!(ed.doc().blocks()[1].spans.is_empty());
    ed.undo();
    assert_eq!(shape(&ed), "x a b y");
}

#[test]
fn a_footnote_gets_a_free_number_and_one_undo_step() {
    let mut ed = editor(vec![
        para("mot[^1] fin").spans(vec![Span::new(3, 7, Mark::Raw)]),
        code("", "x"),
        def("3", "trois"),
    ]);
    caret(&mut ed, 0, 5);
    // Inside a reference: the new one goes after it.
    assert!(ed.insert_footnote(0.0).is_some());
    assert_eq!(ed.doc().first().text, "mot[^1][^2] fin");
    let label = "2".to_owned();
    assert_eq!(ed.doc().last().kind, BlockKind::FootnoteDef { label });
    ed.undo();
    assert_eq!(ed.doc().len(), 3);
    assert_eq!(ed.doc().first().text, "mot[^1] fin");
    // Not in code, nor in a note.
    for b in [1, 2] {
        caret(&mut ed, b, 1);
        assert_eq!(ed.insert_footnote(1.0), None);
    }
    assert_eq!(ed.doc().len(), 3);
}

#[test]
fn a_notes_text_edited_from_outside_keeps_its_marks_and_the_selection() {
    let mut ed = editor(vec![
        para("mot[^1]").spans(vec![Span::new(3, 7, Mark::Raw)]),
        def("1", "un gras ici").spans(vec![Span::new(3, 7, Mark::Bold)]),
    ]);
    caret(&mut ed, 0, 2);
    let sel = ed.selection();
    ed.set_footnote_text("1", "un gras et là", 0.0);
    let b = ed.doc().last();
    assert_eq!(b.text, "un gras et là");
    assert_eq!(b.spans, [Span::new(3, 7, Mark::Bold)]);
    assert_eq!(ed.selection(), sel);
    // A formula completed by the last char typed is marked as one.
    ed.set_footnote_text("1", "un $x", 5.0);
    ed.set_footnote_text("1", "un $x$", 6.0);
    assert_eq!(ed.doc().last().spans, [Span::new(3, 6, Mark::Raw)]);
    // A reference without a definition gets one.
    ed.set_footnote_text("b", "neuve", 9.0);
    assert!(footnotes::definition(ed.doc(), "b").is_some_and(|b| b.text == "neuve"));
}

#[test]
fn deleting_a_reference_keeps_the_note_until_unused_ones_are_deleted() {
    let mut ed = editor(vec![
        para("a[^1]").spans(vec![Span::new(1, 5, Mark::Raw)]),
        def("1", "gardée"),
        def("2", "voir[^3]").spans(vec![Span::new(4, 8, Mark::Raw)]),
        para("suite").depth(1),
        def("3", "seulement par 2"),
    ]);
    // Two notes go: 2, and 3 which only 2 used.
    assert_eq!(ed.delete_unused_footnotes(0.0), 2);
    assert_eq!(shape(&ed), "a[^1] gardée");
    select(&mut ed, (0, 1), (0, 5));
    ed.delete_selection(1.0);
    assert_eq!(shape(&ed), "a gardée");
    assert_eq!(ed.delete_unused_footnotes(2.0), 1);
    ed.undo();
    ed.undo();
    ed.undo();
    assert_eq!(ed.doc().len(), 5);
}

#[test]
fn text_doesnt_join_a_note_nor_a_note_the_text() {
    let mut ed = editor(vec![para("texte"), def("1", "note")]);
    caret(&mut ed, 1, 0);
    ed.delete_backward(false, 0.0);
    caret(&mut ed, 0, 5);
    ed.delete_forward(false, 1.0);
    ed.select_all();
    ed.set_kind(BlockKind::Heading(1), 2.0);
    assert_eq!(shape(&ed), "texte note");
    assert!(footnotes::definition(ed.doc(), "1").is_some());
}

fn block() -> impl Strategy<Value = NewBlock> {
    let kind = prop_oneof![
        3 => Just(BlockKind::Paragraph),
        2 => Just(callout("note", false)),
        1 => (1u8..3).prop_map(BlockKind::Heading),
        1 => Just(ITEM),
        1 => Just(BlockKind::FootnoteDef { label: "1".into() }),
    ];
    (kind, 0u8..4).prop_map(|(k, d)| NewBlock::new(k, "x").depth(d))
}

/// What each callout and note holds: block and depth in it, leaving out `without`.
type Held = Vec<(u64, Vec<(u64, u8)>)>;

fn held(doc: &Document, without: &[u64]) -> Held {
    let mut out: Held = Vec::new();
    for (i, c) in doc.blocks().iter().enumerate() {
        if !c.kind.is_container() {
            continue;
        }
        let inside = doc.blocks()[doc.group(i)].iter().skip(1);
        // A moved callout keeps everything; the others may only gain or lose the moved blocks.
        let moved = without.contains(&c.id.0);
        let list = inside
            .filter(|b| moved || !without.contains(&b.id.0))
            .map(|b| (b.id.0, b.depth - c.depth))
            .collect();
        out.push((c.id.0, list));
    }
    out.sort();
    out
}

fn places(doc: &Document) -> Vec<(u64, u8)> {
    doc.blocks().iter().map(|b| (b.id.0, b.depth)).collect()
}

proptest! {
    #[test]
    fn a_move_never_loses_a_block_or_changes_what_other_callouts_hold(
        blocks in prop::collection::vec(block(), 1..10),
        (a, len, to, depth) in (0usize..10, 0usize..3, 0usize..11, 0u8..4),
        how in 0u8..6,
    ) {
        let mut ed = editor(blocks);
        let ids: Vec<_> = ed.doc().blocks().iter().map(|b| b.id).collect();
        let n = ids.len();
        let (a, b) = (a % n, (a % n + len).min(n - 1));
        select(&mut ed, (a, 0), (b, 0));
        // The blocks that move: whole callouts, from the level the selection reaches.
        let blocks = ed.doc().blocks();
        let level = blocks[a..=b].iter().map(|b| b.depth).min().unwrap_or(0);
        let first = (0..=a).rev().find(|i| blocks[*i].depth <= level).unwrap_or(0);
        let end = (b + 1..n).find(|i| blocks[*i].depth <= level).unwrap_or(n);
        let mut moved: Vec<u64> = ids[first..end].iter().map(|i| i.0).collect();
        let section = ed.section_range(ids[a]);
        if how >= 4 {
            let Some(r) = section else { return Ok(()) };
            moved = ids[r].iter().map(|i| i.0).collect();
        }
        let before = ids.get(to).copied();
        let start = ed.doc().clone();
        match how {
            0 | 1 => ed.move_blocks(how == 0, 0.0),
            2 => ed.move_blocks_to(ids[a], ids[b], before, 0.0),
            3 => ed.drop_blocks(ids[a], ids[b], before, Some(depth), 0.0),
            4 => ed.move_section(Some(ids[a]), depth > 1, 0.0),
            _ => ed.move_section_to(ids[a], before, 0.0),
        }
        let doc = ed.doc();
        let mut now: Vec<u64> = doc.blocks().iter().map(|b| b.id.0).collect();
        now.sort_unstable();
        prop_assert_eq!(now, ids.iter().map(|i| i.0).collect::<Vec<_>>());
        if how >= 4 {
            // A section moves past siblings: they are not in the other callouts, before or after.
            let parent = |d: &Document| {
                let i = d.index_of(ids[a])?;
                d.container_of(i).map(|c| d.blocks()[c].id)
            };
            prop_assert_eq!(parent(&start), parent(doc));
        }
        prop_assert_eq!(held(&start, &moved), held(doc, &moved));
        // A step and the step back.
        let notes = doc.blocks().iter().any(|b| matches!(b.kind, BlockKind::FootnoteDef { .. }));
        if how < 2 && !notes && places(&start) != places(doc) {
            ed.move_blocks(how != 0, 1.0);
            prop_assert_eq!(places(&start), places(ed.doc()));
        }
        while ed.can_undo() {
            ed.undo();
        }
        prop_assert!(ed.doc().same_content(&start));
    }
}
