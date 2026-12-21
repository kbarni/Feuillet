//! Moving blocks: `Alt+↑/↓`, the drag handle and its menu, and sections in the outline.

use egui::{Event, Key, Modifiers, Pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use feuillet_core::{BlockKind, Document, Pos};
use feuillet_gui::app::App;

fn harness(blocks: Vec<(BlockKind, &str)>) -> Harness<'static, App> {
    let doc = Document::from_blocks(blocks.into_iter().map(|(k, t)| (k, t.to_owned())));
    let mut h = Harness::builder()
        .with_size([900.0, 600.0])
        .build_ui_state(|ui, app: &mut App| app.ui(ui), App::new(doc));
    h.run();
    h
}

fn paragraphs(lines: &[&'static str]) -> Harness<'static, App> {
    harness(lines.iter().map(|l| (BlockKind::Paragraph, *l)).collect())
}

fn key(h: &mut Harness<'_, App>, key: Key, modifiers: Modifiers) {
    h.event(Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    });
    h.run();
}

fn texts(h: &Harness<'_, App>) -> Vec<String> {
    h.state()
        .view
        .editor
        .doc()
        .blocks()
        .iter()
        .map(|b| b.text.clone())
        .collect()
}

/// The start of block `i` on screen.
fn block_pos(h: &Harness<'_, App>, i: usize) -> Option<Pos2> {
    let doc = h.state().view.editor.doc();
    let id = doc.blocks().get(i)?.id;
    h.state().view.screen_pos(Pos::new(id, 0))
}

#[test]
fn alt_arrows_move_the_caret_block_and_typing_continues() {
    let mut h = paragraphs(&["un", "deux", "trois"]);
    key(&mut h, Key::ArrowDown, Modifiers::NONE); // caret in "deux"
    key(&mut h, Key::ArrowDown, Modifiers::ALT);
    assert_eq!(texts(&h), ["un", "trois", "deux"]);
    key(&mut h, Key::ArrowUp, Modifiers::ALT);
    key(&mut h, Key::ArrowUp, Modifiers::ALT);
    assert_eq!(texts(&h), ["deux", "un", "trois"]);
    h.event(Event::Text("é".to_owned()));
    h.run();
    assert_eq!(texts(&h)[0], "édeux", "the caret moved with its block");
    // Typing, then each move, undo one by one.
    for _ in 0..4 {
        key(&mut h, Key::Z, Modifiers::COMMAND);
    }
    assert_eq!(texts(&h), ["un", "deux", "trois"]);
}

#[test]
fn dragging_a_handle_moves_the_block() -> Result<(), Box<dyn std::error::Error>> {
    let mut h = paragraphs(&["un", "deux", "trois", "quatre"]);
    let first = block_pos(&h, 0).ok_or("no block 0")?;
    let last = block_pos(&h, 3).ok_or("no block 3")?;
    // The handle shows in the margin left of the hovered block.
    h.hover_at(first + vec2(5.0, 0.0));
    h.run();
    let handle = h.get_by_label("Move or change this block").rect().center();
    h.hover_at(handle);
    h.run();
    h.drag_at(handle);
    h.run();
    for step in 1..=6 {
        let y = handle.y + (last.y + 6.0 - handle.y) * step as f32 / 6.0;
        h.hover_at(Pos2::new(handle.x, y));
        h.run();
    }
    h.drop_at(Pos2::new(handle.x, last.y + 6.0));
    h.run();
    assert_eq!(texts(&h), ["deux", "trois", "quatre", "un"]);
    Ok(())
}

#[test]
fn the_block_menu_duplicates_and_deletes() -> Result<(), Box<dyn std::error::Error>> {
    let mut h = paragraphs(&["un", "deux"]);
    let second = block_pos(&h, 1).ok_or("no block 1")?;
    h.hover_at(second + vec2(5.0, 0.0));
    h.run();
    h.get_by_label("Move or change this block").click();
    h.run();
    h.get_by_label_contains("Duplicate block").click();
    h.run();
    assert_eq!(texts(&h), ["un", "deux", "deux"]);
    assert!(
        h.query_by_label_contains("Delete block").is_none(),
        "the menu closed"
    );
    // The command also works from the keyboard, on the caret's block.
    key(&mut h, Key::K, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(texts(&h), ["un", "deux"]);
    Ok(())
}

#[test]
fn sections_move_in_the_outline_with_alt_arrows() {
    let h1 = BlockKind::Heading(1);
    let mut h = harness(vec![
        (h1.clone(), "A"),
        (BlockKind::Paragraph, "a"),
        (h1.clone(), "B"),
        (BlockKind::Paragraph, "b"),
    ]);
    key(&mut h, Key::O, Modifiers::COMMAND | Modifiers::SHIFT);
    key(&mut h, Key::ArrowDown, Modifiers::ALT);
    assert_eq!(texts(&h), ["B", "b", "A", "a"]);
    // Focus stays on the moved heading: moving it back up works at once.
    key(&mut h, Key::ArrowUp, Modifiers::ALT);
    assert_eq!(texts(&h), ["A", "a", "B", "b"]);
}
