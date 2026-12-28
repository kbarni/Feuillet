//! Formulas in the editor: drawn away from the caret, edited as source with a preview, suggestions, labels,
//! and the way out by keyboard.

use egui::accesskit::Role;
use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use feuillet_core::{BlockKind, NewBlock, Pos, Selection};
use feuillet_gui::app::App;
use feuillet_gui::commands::Command;
use feuillet_store::session::Page as _;

fn harness(md: &str) -> Harness<'static, App> {
    // Each drawing that comes from the background asks for frames: on a busy computer, they follow each other.
    let builder = Harness::builder()
        .with_size([800.0, 600.0])
        .with_max_steps(100);
    let mut h = builder.build_ui_state(
        |ui, app: &mut App| app.ui(ui),
        App::new(feuillet_md::read(md)),
    );
    settle(&mut h);
    h
}

/// Runs until the formulas are drawn: that is done in the background.
fn settle(h: &mut Harness<'_, App>) {
    h.run();
    for _ in 0..1000 {
        if h.state().view.formulas_settled() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
        h.run();
    }
    h.run();
}

fn text(h: &Harness<'_, App>, i: usize) -> String {
    h.state().view.editor.doc().blocks()[i].text.clone()
}

fn md(h: &Harness<'_, App>) -> String {
    feuillet_md::write(h.state().view.editor.doc())
}

fn caret(h: &mut Harness<'_, App>, i: usize, offset: usize) {
    let view = &mut h.state_mut().view;
    let id = view.editor.doc().blocks()[i].id;
    view.editor
        .set_selection(Selection::caret(Pos::new(id, offset)));
    settle(h);
}

/// The caret's block and offset.
fn head(h: &Harness<'_, App>) -> (usize, usize) {
    let ed = &h.state().view.editor;
    let head = ed.selection().head;
    let i = ed.doc().blocks().iter().position(|b| b.id == head.block);
    (i.unwrap_or(usize::MAX), head.offset)
}

fn x(h: &Harness<'_, App>, i: usize, offset: usize) -> f32 {
    let view = &h.state().view;
    let id = view.editor.doc().blocks()[i].id;
    view.screen_pos(Pos::new(id, offset))
        .map_or(f32::NAN, |p| p.x)
}

fn typed(h: &mut Harness<'_, App>, s: &str) {
    for c in s.chars() {
        h.event(Event::Text(c.to_string()));
        h.run();
    }
    settle(h);
}

fn key(h: &mut Harness<'_, App>, k: Key, m: Modifiers) {
    h.key_press_modifiers(m, k);
    settle(h);
}

fn formulas(h: &Harness<'_, App>) -> Vec<Option<String>> {
    h.query_all_by_role(Role::Math)
        .map(|n| n.accesskit_node().value())
        .collect()
}

#[test]
fn an_inline_formula_is_drawn_until_the_caret_is_on_it() {
    let line = "Soit $\\frac{a}{b}$ ici.";
    let mut h = harness(&format!("{line}\n"));
    let end = line.find(" ici").unwrap_or_default();
    let drawn = x(&h, 0, end) - x(&h, 0, 5);
    assert_eq!(formulas(&h), [Some("\\frac{a}{b}".to_owned())]);
    caret(&mut h, 0, 8);
    let source = x(&h, 0, end) - x(&h, 0, 5);
    assert!(drawn > 3.0 && drawn < source / 2.0, "{drawn} {source}");
    // The preview shows meanwhile, until Escape.
    assert!(h.query_by_label("Formula preview").is_some());
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert!(h.query_by_label("Formula preview").is_none());
    assert_eq!(head(&h), (0, 8));
    // Typing after it goes after it.
    caret(&mut h, 0, end);
    typed(&mut h, "é");
    assert_eq!(text(&h, 0), "Soit $\\frac{a}{b}$é ici.");
}

#[test]
fn formulas_in_cells_and_captions_are_drawn() {
    let table =
        "Texte\n\n| $a$ | b |\n|---|---|\n| $\\frac{c}{d}$ | $e$ |\n\n: Avec $f$ {#tbl:t}\n";
    let h = harness(table);
    let cells = ["a", "\\frac{c}{d}", "e"].map(|t| Some(t.to_owned()));
    assert_eq!(formulas(&h), cells);
    assert_eq!(md(&h), feuillet_md::write(&feuillet_md::read(table)));
}

#[test]
fn a_wrong_formula_keeps_its_last_drawing_and_says_what_is_wrong() {
    let mut h = harness("$$ a + b $$\n\nfin\n");
    caret(&mut h, 0, 5);
    let height = |h: &Harness<'_, App>| {
        let doc = h.state().view.editor.doc();
        let id = doc.blocks()[1].id;
        h.state().view.screen_pos(Pos::new(id, 0)).map(|p| p.y)
    };
    let good = height(&h);
    typed(&mut h, "\\foo ");
    // The message takes a line more; the drawing kept its room.
    assert!(height(&h) > good, "{:?} {good:?}", height(&h));
    assert_eq!(text(&h, 0), "a + b\\foo ");
}

#[test]
fn a_command_is_completed_by_keyboard() {
    let mut h = harness("$$ x $$\n");
    caret(&mut h, 0, 1);
    typed(&mut h, " + \\fr");
    assert!(h.query_by_label_contains("\\frac").is_some());
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(text(&h, 0), "x + \\frac{}{}");
    typed(&mut h, "é");
    assert_eq!(
        text(&h, 0),
        "x + \\frac{é}{}",
        "the caret is in the first braces"
    );
    // Escape closes the list only: a second one leaves the formula.
    typed(&mut h, "\\al");
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert_eq!(head(&h).0, 0);
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert_eq!(head(&h), (1, 0));
}

#[test]
fn a_display_formula_is_typed_and_left_at_the_end_of_the_document() {
    for out in [
        (Key::ArrowDown, Modifiers::NONE),
        (Key::Escape, Modifiers::NONE),
        (Key::Enter, Modifiers::COMMAND),
    ] {
        let mut h = harness("");
        typed(&mut h, "$$");
        key(&mut h, Key::Enter, Modifiers::NONE);
        typed(&mut h, "x^2");
        key(&mut h, out.0, out.1);
        typed(&mut h, "suite");
        assert_eq!(md(&h), "$$ x^2 $$\n\nsuite\n", "{out:?}");
    }
}

#[test]
fn the_selection_becomes_an_inline_formula() {
    let mut h = harness("Soit x+y ici\n");
    let id = h.state().view.editor.doc().blocks()[0].id;
    h.state_mut().view.editor.set_selection(Selection {
        anchor: Pos::new(id, 5),
        head: Pos::new(id, 8),
    });
    key(&mut h, Key::M, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(text(&h, 0), "Soit $x+y$ ici");
}

#[test]
fn a_label_numbers_the_equation_and_escape_closes_its_popover() {
    let mut h = harness("$$ x $$\n\nVoir @eq:un.\n");
    caret(&mut h, 0, 0);
    let ctx = h.ctx.clone();
    let open = |h: &mut Harness<'_, App>| {
        let view = &mut h.state_mut().view;
        view.run_command(&ctx, Command::EquationLabel, 0.0);
        h.run();
        assert!(h.query_by_label("Remove label").is_some());
    };
    open(&mut h);
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert!(h.query_by_label("Remove label").is_none());
    assert_eq!(
        head(&h),
        (0, 0),
        "Escape closed the popover, not the formula"
    );

    open(&mut h);
    typed(&mut h, "eq:un");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert!(md(&h).starts_with("$$ x $$ {#eq:un}\n"), "{}", md(&h));
    // The keyboard is back in the page.
    typed(&mut h, "y");
    assert_eq!(text(&h, 0), "yx");

    // A document put in its place closes what was open in the old one.
    open(&mut h);
    let new = feuillet_md::read("$$ z $$\n");
    let blocks = new.blocks().iter().map(NewBlock::from).collect();
    h.state_mut().view.replace_document(blocks, None, 1.0);
    settle(&mut h);
    assert!(h.query_by_label("Remove label").is_none());
}

#[test]
fn a_formula_is_read_as_its_latex() {
    let h = harness("texte\n\n$$ \\alpha $$ {#eq:a}\n");
    assert_eq!(formulas(&h), [Some("\\alpha".to_owned())]);
    let kind = &h.state().view.editor.doc().blocks()[1].kind;
    assert!(matches!(kind, BlockKind::Math { .. }));
}
