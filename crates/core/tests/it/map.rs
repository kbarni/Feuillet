//! The mind map: the tree the document's headings and lists make, and its commands.

use feuillet_core::map::{Map, Refused, Step};
use feuillet_core::{BlockId, BlockKind, Document, Editor, NewBlock};

const TASK: BlockKind = BlockKind::ListItem {
    ordered: false,
    checked: Some(false),
};
const BULLET: BlockKind = BlockKind::ListItem {
    ordered: false,
    checked: None,
};

/// One block per line: `# ` headings, `- ` items nested by two spaces, `[] ` tasks, other lines paragraphs.
fn editor(text: &str) -> Editor {
    Editor::new(Document::from_blocks(text.lines().map(|l| {
        let t = l.trim_start();
        let indent = u8::try_from((l.len() - t.len()) / 2).unwrap_or(0);
        let hashes = t.chars().take_while(|c| *c == '#').count();
        if hashes > 0 {
            let level = u8::try_from(hashes).unwrap_or(6);
            NewBlock::new(BlockKind::Heading(level), t[hashes..].trim())
        } else if let Some(t) = t.strip_prefix("- ") {
            NewBlock::new(BULLET, t).indent(indent)
        } else if let Some(t) = t.strip_prefix("[] ") {
            NewBlock::new(TASK, t).indent(indent)
        } else {
            NewBlock::new(BlockKind::Paragraph, t)
        }
    })))
}

fn text(ed: &Editor) -> String {
    let line = |b: &feuillet_core::Block| {
        let start = match b.kind {
            BlockKind::Heading(l) => "#".repeat(usize::from(l)) + " ",
            BlockKind::ListItem { checked, .. } => {
                let mark = if checked.is_some() { "[] " } else { "- " };
                "  ".repeat(usize::from(b.indent)) + mark
            }
            _ => String::new(),
        };
        start + &b.text
    };
    let lines: Vec<String> = ed.doc().blocks().iter().map(line).collect();
    lines.join("\n")
}

fn block(ed: &Editor, name: &str) -> BlockId {
    let found = ed.doc().blocks().iter().find(|b| b.text == name);
    assert!(found.is_some(), "no block {name}");
    found.unwrap_or(ed.doc().first()).id
}

/// The tree, as `centre(child(…) child)`.
fn tree(ed: &Editor) -> String {
    fn show(map: &Map, doc: &Document, n: usize) -> String {
        let idea = &map.ideas()[n];
        let name = idea.block.and_then(|b| doc.get(b));
        let name = name.map_or("·", |b| b.text.as_str()).to_owned();
        if idea.children.is_empty() {
            return name;
        }
        let inside: Vec<String> = idea.children.iter().map(|c| show(map, doc, *c)).collect();
        format!("{name}({})", inside.join(" "))
    }
    show(&Map::of(ed.doc()), ed.doc(), 0)
}

#[test]
fn headings_and_lists_make_the_tree() {
    let ed = editor("# T\nintro\n- a\n  - b\ntext\n- c\n## S\n#### deep\n[] d\n## U");
    assert_eq!(tree(&ed), "T(a(b) c S(deep(d)) U)");
    // Without a single title at the start, the centre is the document.
    assert_eq!(tree(&editor("# A\n## B\n# C")), "·(A(B) C)");
    assert_eq!(tree(&editor("text\n# A")), "·(A)");
    assert_eq!(tree(&editor("- a\n- b")), "·(a b)");
}

#[test]
fn text_belongs_to_the_idea_before_it() {
    let ed = editor("# T\n## S\nun\n- a\ndeux\n## U");
    let map = Map::of(ed.doc());
    let at = |name| map.idea_at(ed.doc(), block(&ed, name));
    assert_eq!(at("un"), at("S"));
    assert_eq!(at("deux"), at("S"));
    assert_ne!(at("a"), at("S"));
}

#[test]
fn a_map_grows_from_an_empty_document() -> Result<(), Refused> {
    let mut ed = editor("texte");
    let first = ed.add_idea(None, true, 0.0)?;
    ed.type_text("un", 0.0);
    let second = ed.add_idea(Some(first), false, 0.0)?;
    ed.type_text("deux", 0.0);
    let child = ed.add_idea(Some(second), true, 0.0)?;
    ed.type_text("trois", 0.0);
    ed.turn_idea(child, &TASK, 0.0)?;
    ed.add_idea(Some(child), false, 0.0)?;
    ed.type_text("quatre", 0.0);
    assert_eq!(text(&ed), "texte\n# un\n# deux\n[] trois\n[] quatre");
    Ok(())
}

#[test]
fn a_new_idea_comes_after_all_that_the_last_one_holds() -> Result<(), Refused> {
    let mut ed = editor("# T\n- a\n  - b\n## S\ntext\n### X\n## U");
    let (a, s, t) = (block(&ed, "a"), block(&ed, "S"), block(&ed, "T"));
    for (from, child, name) in [
        (a, false, "a2"),
        (a, true, "b2"),
        (s, false, "S2"),
        (s, true, "X2"),
        (t, true, "V"),
    ] {
        ed.add_idea(Some(from), child, 0.0)?;
        ed.insert_text(name, 0.0);
    }
    assert_eq!(tree(&ed), "T(a(b b2) a2 S(X X2) S2 U V)");
    Ok(())
}

#[test]
fn ideas_move_with_what_they_hold() -> Result<(), Refused> {
    let mut ed = editor("# T\n## A\ntext\n### B\n- x\n  - y\n- z\n## C\n- w\n## D");
    let id = |ed: &Editor, n| block(ed, n);
    let (a, b, c, x, w) = (
        id(&ed, "A"),
        id(&ed, "B"),
        id(&ed, "C"),
        id(&ed, "x"),
        id(&ed, "w"),
    );
    ed.put_idea(b, Some(c), 0.0)?;
    assert_eq!(tree(&ed), "T(A C(w B(x(y) z)) D)");
    ed.put_idea(x, Some(w), 0.0)?;
    assert_eq!(tree(&ed), "T(A C(w(x(y)) B(z)) D)");
    ed.move_idea(x, Step::Out, 0.0)?;
    assert_eq!(tree(&ed), "T(A C(w x(y) B(z)) D)");
    ed.move_idea(x, Step::Up, 0.0)?;
    assert_eq!(tree(&ed), "T(A C(x(y) w B(z)) D)");
    ed.move_idea(a, Step::Down, 0.0)?;
    assert_eq!(tree(&ed), "T(C(x(y) w B(z)) A D)");
    ed.move_idea(a, Step::In, 0.0)?;
    assert_eq!(tree(&ed), "T(C(x(y) w B(z) A) D)");
    assert!(text(&ed).contains("### A\ntext"));
    // Out of a heading, an item becomes one: nothing else can be there.
    ed.move_idea(x, Step::Out, 0.0)?;
    assert_eq!(tree(&ed), "T(C(w B(z) A) x(y) D)");
    Ok(())
}

#[test]
fn what_has_no_place_is_refused_and_changes_nothing() {
    let before = "# T\n## A\ntext\n### B\n## C\n- x\n###### deep\n- y";
    let mut ed = editor(before);
    let id = |n| block(&ed, n);
    let (t, a, b, c, x, deep) = (id("T"), id("A"), id("B"), id("C"), id("x"), id("deep"));
    assert_eq!(ed.put_idea(a, Some(x), 0.0), Err(Refused::HasText));
    assert_eq!(ed.put_idea(a, Some(b), 0.0), Err(Refused::Nowhere));
    assert_eq!(ed.put_idea(a, Some(a), 0.0), Err(Refused::Nowhere));
    assert_eq!(ed.put_idea(b, Some(deep), 0.0), Err(Refused::TooDeep));
    assert_eq!(ed.move_idea(a, Step::Up, 0.0), Err(Refused::Nowhere));
    assert_eq!(ed.move_idea(c, Step::Out, 0.0), Err(Refused::Nowhere));
    assert_eq!(ed.delete_idea(t, 0.0), Err(Refused::Nowhere));
    assert_eq!(ed.turn_idea(a, &TASK, 0.0), Err(Refused::HasText));
    assert_eq!(text(&ed), before);
    assert!(!ed.can_undo());
}

#[test]
fn a_heading_and_a_list_item_turn_into_each_other() -> Result<(), Refused> {
    let mut ed = editor("# T\n- a\n  - b\n- c\n## S\n## U\n### V\n[] w");
    let (u, a) = (block(&ed, "U"), block(&ed, "a"));
    ed.turn_idea(u, &TASK, 0.0)?;
    assert_eq!(
        text(&ed),
        "# T\n- a\n  - b\n- c\n[] U\n  [] V\n    [] w\n## S"
    );
    // What follows the item stays where it was.
    ed.turn_idea(a, &BlockKind::Heading(1), 0.0)?;
    assert_eq!(
        text(&ed),
        "# T\n- c\n[] U\n  [] V\n    [] w\n## a\n- b\n## S"
    );
    ed.undo();
    ed.undo();
    assert_eq!(tree(&ed), "T(a(b) c S U(V(w)))");
    Ok(())
}

#[test]
fn deleting_takes_the_branch_and_leaves_the_notes() -> Result<(), Refused> {
    let mut ed = editor("# A\ntext\n- x\n# B");
    ed.delete_idea(block(&ed, "A"), 0.0)?;
    assert_eq!(text(&ed), "# B");
    assert_eq!(ed.selection().head.block, block(&ed, "B"));
    // The last idea of a document leaves an empty one.
    let mut ed = editor("- x");
    ed.delete_idea(block(&ed, "x"), 0.0)?;
    assert_eq!(text(&ed), "");
    Ok(())
}
