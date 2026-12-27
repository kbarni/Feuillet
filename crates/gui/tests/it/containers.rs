//! Callouts and toggles, code blocks and footnotes, driven as a user would.

use egui::{Event, Key, Modifiers, OutputCommand, PointerButton, Pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use feuillet_core::{Block, BlockKind, Pos, Selection, footnotes};
use feuillet_gui::app::App;
use feuillet_gui::commands::Command;
use feuillet_store::session::Page as _;

fn harness(md: &str) -> Harness<'static, App> {
    let mut h = Harness::builder().with_size([800.0, 600.0]).build_ui_state(
        |ui, app: &mut App| app.ui(ui),
        App::new(feuillet_md::read(md)),
    );
    h.run();
    h
}

fn blocks(h: &Harness<'_, App>) -> Vec<Block> {
    h.state().view.editor.doc().blocks().to_vec()
}

fn texts(h: &Harness<'_, App>) -> Vec<String> {
    blocks(h).into_iter().map(|b| b.text).collect()
}

fn caret(h: &mut Harness<'_, App>, block: usize, offset: usize) {
    let id = blocks(h)[block].id;
    h.state_mut()
        .view
        .editor
        .set_selection(Selection::caret(Pos::new(id, offset)));
    h.run();
}

/// The caret as (block index, offset).
fn at(h: &Harness<'_, App>) -> (usize, usize) {
    let ed = &h.state().view.editor;
    let head = ed.selection().head;
    let i = ed.doc().index_of(head.block);
    (i.unwrap_or(usize::MAX), head.offset)
}

fn screen(h: &Harness<'_, App>, block: usize, offset: usize) -> Pos2 {
    let view = &h.state().view;
    let id = view.editor.doc().blocks()[block].id;
    view.screen_pos(Pos::new(id, offset)).unwrap_or_default()
}

fn key(h: &mut Harness<'_, App>, key: Key, modifiers: Modifiers) {
    h.key_press_modifiers(modifiers, key);
    h.run();
}

fn type_str(h: &mut Harness<'_, App>, s: &str) {
    for c in s.chars() {
        h.event(Event::Text(c.to_string()));
        h.run();
    }
}

fn run(h: &mut Harness<'_, App>, cmd: Command) {
    let ctx = h.ctx.clone();
    h.state_mut().view.run_command(&ctx, cmd, 0.0);
    h.run();
}

fn click(h: &mut Harness<'_, App>, at: Pos2, modifiers: Modifiers) {
    h.event(Event::PointerMoved(at));
    h.run();
    for pressed in [true, false] {
        h.event_modifiers(
            Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers,
            },
            modifiers,
        );
    }
    // Together: a button held through a `run` is held too long for a click.
    h.run();
}

const TOGGLE: &str = "avant\n\n> [!tip]+ Titre\n> dedans\n>\n> encore\n\naprès\n";

#[test]
fn folding_a_toggle_hides_its_content_and_brings_the_caret_to_the_title() {
    let mut h = harness(TOGGLE);
    let open = screen(&h, 4, 0).y;
    caret(&mut h, 3, 2);
    key(&mut h, Key::T, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(at(&h), (1, 5), "at the end of the title");
    assert!(screen(&h, 4, 0).y < open, "the content takes no room");
    // The caret steps over what is hidden; the document is the same.
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    assert_eq!(at(&h).0, 4);
    assert!(!h.state().view.editor.can_undo());
    // The chevron opens it again.
    h.get_by_label("Unfold").click();
    h.run();
    assert_eq!(screen(&h, 4, 0).y, open);
}

#[test]
fn the_kind_is_picked_with_the_keyboard_and_typing_goes_on_in_the_text() {
    let mut h = harness(TOGGLE);
    caret(&mut h, 2, 6);
    run(&mut h, Command::CalloutKind);
    type_str(&mut h, "dang");
    key(&mut h, Key::Enter, Modifiers::NONE);
    let b = &blocks(&h)[1];
    assert!(
        matches!(&b.kind, BlockKind::Callout { kind, folded: Some(false) } if kind == "danger"),
        "{:?}",
        b.kind
    );
    assert!(h.query_by_label("Toggle: Danger").is_some());
    type_str(&mut h, "!");
    assert_eq!(texts(&h)[2], "dedans!");
}

#[test]
fn a_block_dropped_in_a_box_goes_into_the_callout() {
    let mut h = harness("x\n\n> [!note] T\n> a\n\nb\n");
    let mut drag_to = |y: f32| {
        // The handle, left of the first block.
        let from = screen(&h, 0, 0) - vec2(18.0, 0.0);
        let to = Pos2::new(from.x, y);
        h.event(Event::PointerMoved(from));
        h.run();
        for (p, pressed) in [(from, true), (to, false)] {
            h.event(Event::PointerMoved(p));
            h.run();
            h.event(Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            h.run();
        }
        let shape: Vec<(String, u8)> = blocks(&h).into_iter().map(|b| (b.text, b.depth)).collect();
        h.state_mut().view.editor.undo();
        h.run();
        shape
    };
    let h2 = harness("x\n\n> [!note] T\n> a\n\nb\n");
    let (a, b) = (screen(&h2, 2, 0).y, screen(&h2, 3, 0).y);
    let shape = |v: &[(&str, u8)]| -> Vec<(String, u8)> {
        v.iter().map(|(t, d)| ((*t).to_owned(), *d)).collect()
    };
    // Low on the last line of the callout, then just above the next paragraph.
    assert_eq!(
        drag_to(a + 8.0),
        shape(&[("T", 0), ("a", 1), ("x", 1), ("b", 0)])
    );
    assert_eq!(
        drag_to(b - 8.0),
        shape(&[("T", 0), ("a", 1), ("x", 0), ("b", 0)])
    );
}

#[test]
fn the_list_of_languages_grows_back_after_a_short_one() {
    let mut h = harness("```rust\nlet a;\n```\n");
    caret(&mut h, 0, 0);
    h.get_by_label("Rust").click();
    h.run();
    let all = crate::popup_height(&h.ctx);
    type_str(&mut h, "pyth");
    assert!(crate::popup_height(&h.ctx) < all);
    for _ in 0..4 {
        key(&mut h, Key::Backspace, Modifiers::NONE);
    }
    assert_eq!(crate::popup_height(&h.ctx), all);
}

#[test]
fn a_language_is_picked_and_the_code_copied() {
    let mut h = harness("```rust title=\"a\"\nlet a;\n```\n");
    caret(&mut h, 0, 0);
    h.get_by_label("Rust").click();
    h.run();
    type_str(&mut h, "pyth");
    key(&mut h, Key::Enter, Modifiers::NONE);
    let info = "python title=\"a\"".to_owned();
    assert_eq!(blocks(&h)[0].kind, BlockKind::Code { info });
    h.get_by_label("Copy").click();
    h.step();
    let copied = |c: &OutputCommand| matches!(c, OutputCommand::CopyText(t) if t == "let a;");
    let mut found = h.output().platform_output.commands.iter().any(copied);
    for _ in 0..3 {
        h.step();
        found |= h.output().platform_output.commands.iter().any(copied);
    }
    assert!(found);
}

#[test]
fn down_from_the_end_of_the_last_code_block_makes_a_line() {
    let mut h = harness("```\na\nb\n```\n");
    caret(&mut h, 0, 0);
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    assert_eq!(at(&h), (0, 2), "moves in the code first");
    key(&mut h, Key::End, Modifiers::NONE);
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    type_str(&mut h, "é");
    assert_eq!(texts(&h), ["a\nb", "é"]);
}

#[test]
fn accents_are_typed_and_composed_in_code() {
    let mut h = harness("```python\nx = 1 # fin\n```\n");
    caret(&mut h, 0, 8);
    let x = screen(&h, 0, 8).x;
    h.event(Event::Ime(egui::ImeEvent::Preedit {
        text: "^".into(),
        active_range_chars: None,
    }));
    h.run();
    assert!(screen(&h, 0, 8).x > x, "the composed text is shown");
    assert_eq!(texts(&h)[0], "x = 1 # fin");
    h.event(Event::Ime(egui::ImeEvent::Commit("ê".into())));
    h.run();
    assert_eq!(texts(&h)[0], "x = 1 # êfin");
}

#[test]
fn a_footnote_is_inserted_written_and_undone() {
    let mut h = harness("Un mot\n\nfin\n");
    caret(&mut h, 0, 6);
    type_str(&mut h, " /footn");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(texts(&h), ["Un mot [^1]", "fin", ""]);
    // The popover has the focus: what is typed is the note's text.
    type_str(&mut h, "Voilà.");
    assert_eq!(texts(&h), ["Un mot [^1]", "fin", "Voilà."]);
    key(&mut h, Key::Enter, Modifiers::NONE);
    type_str(&mut h, "!");
    assert_eq!(texts(&h)[0], "Un mot [^1]!");
    // Enter right after a reference still splits the paragraph.
    key(&mut h, Key::Backspace, Modifiers::NONE);
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(blocks(&h).len(), 4);
    while h.state().view.editor.can_undo() {
        h.state_mut().view.editor.undo();
    }
    h.run();
    assert_eq!(texts(&h), ["Un mot", "fin"]);
}

#[test]
fn a_reference_leads_to_its_note_and_back() {
    let mut h = harness("Un mot[^a] ici.\n\nfin\n\n[^a]: La note.\n");
    caret(&mut h, 1, 0);
    let reference = screen(&h, 0, 6) + vec2(3.0, 0.0);
    click(&mut h, reference, Modifiers::NONE);
    assert!(h.query_by_label("Done").is_some(), "a click opens the note");
    type_str(&mut h, " Oui");
    key(&mut h, Key::Escape, Modifiers::NONE);
    let note = |h: &Harness<'_, App>| {
        footnotes::definition(h.state().view.editor.doc(), "a").map(|b| b.text.clone())
    };
    assert_eq!(note(&h).as_deref(), Some("La note. Oui"));
    click(&mut h, reference, Modifiers::COMMAND);
    assert_eq!(at(&h), (2, 12), "Ctrl+click goes to the definition");
    h.get_by_label("Back to the text").click();
    h.run();
    assert_eq!(at(&h), (0, 10));
    // From the keyboard: Enter with the caret inside the reference.
    key(&mut h, Key::ArrowLeft, Modifiers::NONE);
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert!(h.query_by_label("Done").is_some());
    assert_eq!(blocks(&h).len(), 3);
}

#[test]
fn replacing_the_document_closes_an_open_note() {
    let md = "Un mot[^a].\n\n[^a]: La note.\n";
    let mut h = harness(md);
    caret(&mut h, 0, 7);
    run(&mut h, Command::EditFootnote);
    assert!(h.query_by_label("Done").is_some());
    let new = feuillet_md::read(md);
    let new = new.blocks().iter().map(feuillet_core::NewBlock::from);
    h.state_mut()
        .view
        .replace_document(new.collect(), None, 0.0);
    h.run();
    assert!(h.query_by_label("Done").is_none());
    type_str(&mut h, "é");
    assert_eq!(blocks(&h)[1].text, "La note.");
    assert!(
        blocks(&h)[0].text.contains('é'),
        "the page has the keyboard"
    );
}
