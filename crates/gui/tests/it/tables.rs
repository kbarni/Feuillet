//! The table editor: keys, the menu, pastes, column layout, and what a screen reader gets.

use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use feuillet_core::{Align, Block, BlockKind, Pos, Selection, Table, table};
use feuillet_gui::app::App;
use feuillet_gui::commands::Command;
use feuillet_gui::editor::HtmlClipboard;

const DOC: &str = "Avant.

| Plot | Notes about the irrigation |    n |
|------|----------------------------|-----:|
| A    | yes                        |  8,2 |
| B    | no                         | 10,5 |

Après.
";

fn harness(md: &str) -> Harness<'static, App> {
    let mut h = Harness::builder()
        .with_size([900.0, 700.0])
        // Short enough for two clicks in a row to be a double click.
        .with_step_dt(1.0 / 30.0)
        .build_ui_state(
            |ui, app: &mut App| app.ui(ui),
            App::new(feuillet_md::read(md)),
        );
    h.run();
    h
}

fn block<'a>(h: &'a Harness<'_, App>, i: usize) -> &'a Block {
    &h.state().view.editor.doc().blocks()[i]
}

/// The block's table; an empty one when it isn't a table.
fn table_of(b: &Block) -> Table {
    match &b.kind {
        BlockKind::Table(t) => t.clone(),
        _ => Table::default(),
    }
}

/// The end of a cell of block 1.
fn cell(h: &Harness<'_, App>, row: usize, col: usize) -> Pos {
    let b = block(h, 1);
    Pos::new(b.id, table::grid(&b.text)[row][col].end)
}

fn caret(h: &mut Harness<'_, App>, at: Pos) {
    h.state_mut()
        .view
        .editor
        .set_selection(Selection::caret(at));
    h.run();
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

fn text(h: &mut Harness<'_, App>, s: &str) {
    h.event(Event::Text(s.to_owned()));
    h.run();
}

#[test]
fn a_table_from_the_slash_menu_is_filled_with_tab_and_left_with_enter() {
    let mut h = harness("");
    for c in "/tableau".chars() {
        text(&mut h, &c.to_string());
    }
    key(&mut h, Key::Enter, Modifiers::NONE);
    text(&mut h, "é");
    key(&mut h, Key::Tab, Modifiers::NONE);
    text(&mut h, "/");
    // A slash in a cell is a slash: no menu, so Tab still moves.
    key(&mut h, Key::Tab, Modifiers::NONE);
    text(&mut h, "c");
    key(&mut h, Key::Tab, Modifiers::SHIFT);
    text(&mut h, "h");
    assert_eq!(block(&h, 0).text, "é\t/h\tc\n\t\t\n\t\t");
    for _ in 0..3 {
        key(&mut h, Key::Enter, Modifiers::NONE);
    }
    text(&mut h, "suite");
    assert_eq!(block(&h, 1).text, "suite");
}

#[test]
fn typing_in_a_long_table_lays_out_only_the_table() {
    let row = "| un | deux | trois |\n";
    let md = format!(
        "Avant.\n\n{row}|---|---|---|\n{}\nAprès.\n",
        row.repeat(100)
    );
    let mut h = harness(&md);
    let at = cell(&h, 50, 1);
    caret(&mut h, at);
    h.event(Event::Text("x".to_owned()));
    let mut laid_out = 0;
    for _ in 0..3 {
        h.step();
        laid_out += h.state().view.stats.laid_out;
    }
    assert!(laid_out <= 1, "{laid_out} blocks laid out for one key");
    assert!(block(&h, 1).text.contains("deuxx"));
}

#[test]
fn columns_follow_their_content_and_alignment() {
    let h = harness(DOC);
    let x = |r, c| {
        let p = h.state().view.screen_pos(cell(&h, r, c));
        p.map_or(f32::NAN, |p| p.x)
    };
    // "8,2" and "10,5" end at the same place: the column is right-aligned.
    assert!((x(1, 2) - x(2, 2)).abs() < 1.0);
    // The column of long text is wider than the others, and the table narrower than the page.
    let table = h.get_by_role(Role::Table).rect();
    assert!(x(0, 1) - x(0, 0) > x(0, 2) - x(0, 1), "wide middle column");
    assert!(table.width() < 600.0, "{table:?}");
}

#[test]
fn text_too_wide_for_the_page_wraps_inside_its_column() {
    let long = "un texte assez long pour ne pas tenir ".repeat(12);
    let h = harness(&format!("Avant.\n\n| a | b |\n|---|---|\n| 12 | {long}|\n"));
    let page = h.get_by_role(Role::Table).rect();
    assert!(page.width() <= 720.5, "{page:?}");
    assert!(page.height() > 100.0, "the long cell has several lines");
    let at = h.state().view.screen_pos(cell(&h, 1, 1));
    assert!(at.is_some_and(|p| page.contains(p)));
}

#[test]
fn the_button_opens_a_menu_with_actions_and_caption_fields() {
    let mut h = harness(DOC);
    let at = cell(&h, 1, 1);
    caret(&mut h, at);
    h.get_by_label("Table options…").click();
    h.run();
    h.get_by_label("Align column right").click();
    h.run();
    h.get_by_label("Insert row below").click();
    h.run();
    assert_eq!(table_of(block(&h, 1)).aligns.get(1), Some(&Align::Right));
    assert_eq!(table::grid(&block(&h, 1).text).len(), 4);

    let fill = |h: &mut Harness<'_, App>, field: &str, s: &str| {
        let node = h.get_by_role_and_label(Role::TextInput, field);
        node.focus();
        h.run();
        text(h, s);
        key(h, Key::Enter, Modifiers::NONE);
    };
    fill(&mut h, "Label", "a b");
    assert_eq!(table_of(block(&h, 1)).attrs.id, None);
    h.get_by_label_contains("A label is tbl:");
    // The menu stays open to correct it; Escape leaves without the change.
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert!(h.query_by_label("Caption").is_none(), "closed");

    // The same by keyboard only, from the command.
    let ctx = h.ctx.clone();
    h.state_mut()
        .view
        .run_command(&ctx, Command::TableMenu, 0.0);
    h.run();
    fill(&mut h, "Caption", "Essai de *juillet*");
    assert!(h.query_by_label("Caption").is_none(), "Enter closes it");
    text(&mut h, "z");
    let b = block(&h, 1);
    assert_eq!(table_of(b).caption, "Essai de *juillet*");
    assert!(b.text.contains('z'), "typing goes on in the cell");
}

#[test]
fn a_labelled_table_shows_its_number() {
    let first = "| a |\n|---|\n| b |\n\n: {#tbl:a}\n\n";
    let mut h = harness(&format!(
        "{first}| c |\n|---|\n| d |\n\n: Rendement {{#tbl:b}}\n"
    ));
    h.get_by_label("Table\u{a0}2 — Rendement");
    // Without the first one it becomes table 1.
    let ed = &mut h.state_mut().view.editor;
    let id = ed.doc().first().id;
    ed.set_selection(Selection::caret(Pos::new(id, 0)));
    ed.delete_blocks(0.0);
    h.run();
    h.get_by_label("Table\u{a0}1 — Rendement");
}

#[test]
fn table_commands_outside_a_table_say_so_and_keep_the_usual_keys() {
    let mut h = harness(DOC);
    let first = block(&h, 0).id;
    caret(&mut h, Pos::new(first, 6));
    let before = h.state().view.editor.doc().clone();
    let ctx = h.ctx.clone();
    let delete = Command::Table(feuillet_core::TableAction::DeleteRow);
    h.state_mut().view.run_command(&ctx, delete, 0.0);
    h.run();
    assert!(h.state().view.editor.doc().same_content(&before));
    assert!(h.state().notice().is_some_and(|n| n.contains("table")));

    // Alt+Shift+arrow moves a column in a table, and selects a word elsewhere.
    let alt_shift = Modifiers::ALT | Modifiers::SHIFT;
    h.state_mut().view.focus();
    h.run();
    key(&mut h, Key::ArrowLeft, alt_shift);
    assert!(!h.state().view.editor.selection().is_caret());
    let at = cell(&h, 0, 1);
    caret(&mut h, at);
    key(&mut h, Key::ArrowLeft, alt_shift);
    assert!(
        block(&h, 1)
            .text
            .starts_with("Notes about the irrigation\tPlot")
    );
}

#[test]
fn copied_cells_fill_the_table_from_text_and_from_html() {
    let mut h = harness(DOC);
    let at = cell(&h, 2, 2);
    caret(&mut h, at);
    // "- 1" would be a list as Markdown.
    h.event(Event::Paste("- 1\tx\n*2*\ty\n".to_owned()));
    h.run();
    assert!(block(&h, 1).text.ends_with("B\tno\t- 1\tx\n\t\t*2*\ty"));

    let html = "<table><tr><th>p</th><th>q</th></tr><tr><td><b>r</b></td><td>s</td></tr></table>";
    h.state_mut().html_clipboard = HtmlClipboard::Fixed(html.to_owned());
    let at = cell(&h, 1, 0);
    caret(&mut h, at);
    h.event(Event::Paste("p\tq\nr\ts".to_owned()));
    h.run();
    let b = block(&h, 1);
    assert!(
        b.text.contains("\np\tq\t8,2\t\nr\ts\t- 1\tx"),
        "{:?}",
        b.text
    );
}

#[test]
fn a_triple_click_selects_the_cell() {
    let mut h = harness(DOC);
    let at = h.state().view.screen_pos(cell(&h, 1, 1));
    let at = at.unwrap_or_default() - vec2(4.0, 0.0);
    for _ in 0..3 {
        for pressed in [true, false] {
            h.event(Event::PointerMoved(at));
            h.event(Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            h.step();
        }
    }
    assert_eq!(h.state().view.editor.selected_text(), "yes");
}

#[test]
fn a_screen_reader_gets_the_place_of_each_cell() {
    let h = harness(DOC);
    let table = h.get_by_role(Role::Table);
    let node = table.accesskit_node();
    let data = node.data();
    assert_eq!((data.row_count(), data.column_count()), (Some(3), Some(3)));
    assert_eq!(h.query_all_by_role(Role::ColumnHeader).count(), 3);
    let places: Vec<_> = h
        .query_all_by_role(Role::Cell)
        .map(|c| {
            let c = c.accesskit_node();
            (c.data().row_index(), c.data().column_index())
        })
        .collect();
    assert_eq!(places.len(), 6);
    assert!(places.contains(&(Some(2), Some(1))));
}

#[test]
fn many_columns_of_numbers_keep_each_number_on_one_line() {
    let row = |first: &str, cell: &str| format!("| {first} |{}\n", format!(" {cell} |").repeat(9));
    let table = |cell: &str| {
        let md = format!(
            "Avant.\n\n{}{}{}",
            row("Yield", "1899 Heavy"),
            row("---", "--:"),
            row("Straw", cell)
        );
        harness(&md).get_by_role(Role::Table).rect()
    };
    let (short, long) = (table("7"), table("−17.442"));
    assert!(long.width() <= 720.5, "{long:?}");
    // The longer numbers take no more lines than one digit does.
    assert!(long.height() <= short.height() + 1.0, "{short:?} {long:?}");
}

#[test]
fn one_long_address_does_not_make_the_table_smaller() {
    let height = |word: &str| {
        let h = harness(&format!(
            "Avant.\n\n| a | b |\n|---|---|\n| 12 | {word} |\n"
        ));
        let line = |r| {
            h.state()
                .view
                .screen_pos(cell(&h, r, 0))
                .map_or(f32::NAN, |p| p.y)
        };
        line(1) - line(0)
    };
    let address = format!("x{}", "abcdefgh".repeat(20));
    assert!(height("short") > 10.0);
    // The head is as high above a short word as above the first line of the address, or higher.
    assert!(height(&address) >= height("short"));
}

#[test]
fn cells_are_merged_and_split_and_the_grid_follows() {
    let mut h = harness(DOC);
    let run = |h: &mut Harness<'_, App>, action| {
        let ctx = h.ctx.clone();
        let command = Command::Table(action);
        h.state_mut().view.run_command(&ctx, command, 0.0);
        h.run();
    };
    let at = cell(&h, 1, 1);
    caret(&mut h, at);
    run(&mut h, feuillet_core::TableAction::MergeCells);
    let notice = h.state().notice().map(str::to_owned);
    assert!(notice.is_some_and(|n| n.contains("Select")), "one cell");

    let (anchor, head) = (cell(&h, 1, 1), cell(&h, 1, 2));
    let editor = &mut h.state_mut().view.editor;
    editor.set_selection(Selection { anchor, head });
    run(&mut h, feuillet_core::TableAction::MergeCells);
    assert_eq!(table_of(block(&h, 1)).merged.len(), 1);
    // A screen reader is told the cell takes two columns, and the row below still has three cells.
    let wide = h.get_by(|n| n.data().column_span() == Some(2));
    let wide = wide.rect();
    let below = h.get_by(|n| {
        let d = n.data();
        d.role() == Role::Cell && d.row_index() == Some(2) && d.column_index() == Some(2)
    });
    assert!((wide.right() - below.rect().right()).abs() < 1.0);
    assert!(wide.width() > below.rect().width());

    run(&mut h, feuillet_core::TableAction::SplitCells);
    assert!(table_of(block(&h, 1)).merged.is_empty());
}
