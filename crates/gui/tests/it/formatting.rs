//! M1 editing UI: shortcuts, the `/` menu, the toolbar, the link popover, checklists and the clipboard.

use egui::{Event, Key, Modifiers, PointerButton, Pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use feuillet_core::{BlockKind, Document, Mark, NewBlock, Pos, Selection, Span};
use feuillet_gui::app::App;
use feuillet_gui::commands::{self, Command, EguiCommand as _};

fn harness(blocks: Vec<NewBlock>) -> Harness<'static, App> {
    let mut h = Harness::builder().with_size([800.0, 600.0]).build_ui_state(
        |ui, app: &mut App| app.ui(ui),
        App::new(Document::from_blocks(blocks)),
    );
    h.run();
    h
}

fn para(t: &str) -> NewBlock {
    NewBlock::new(BlockKind::Paragraph, t)
}

fn block(h: &Harness<'_, App>, i: usize) -> feuillet_core::Block {
    h.state().view.editor.doc().blocks()[i].clone()
}

fn pos(h: &Harness<'_, App>, i: usize, offset: usize) -> Pos {
    Pos::new(block(h, i).id, offset)
}

fn select(h: &mut Harness<'_, App>, a: (usize, usize), b: (usize, usize)) {
    let sel = Selection {
        anchor: pos(h, a.0, a.1),
        head: pos(h, b.0, b.1),
    };
    h.state_mut().view.editor.set_selection(sel);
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

fn type_str(h: &mut Harness<'_, App>, s: &str) {
    for c in s.chars() {
        h.event(Event::Text(c.to_string()));
    }
    h.run();
}

fn click(h: &mut Harness<'_, App>, at: Pos2) {
    for pressed in [true, false] {
        h.event(Event::PointerMoved(at));
        h.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    h.run();
}

#[test]
fn shortcuts_format_the_selection_and_typing_follows_markdown_rules() {
    let mut h = harness(vec![para("du gras ici")]);
    select(&mut h, (0, 3), (0, 7));
    key(&mut h, Key::B, Modifiers::COMMAND);
    assert_eq!(block(&h, 0).spans, [Span::new(3, 7, Mark::Bold)]);
    key(&mut h, Key::B, Modifiers::COMMAND);
    assert!(block(&h, 0).spans.is_empty(), "the shortcut toggles");

    // `## ` at the start of a line makes a heading; `**…**` makes bold text.
    let mut h = harness(vec![para("")]);
    type_str(&mut h, "## Titre");
    assert_eq!(block(&h, 0).kind, BlockKind::Heading(2));
    key(&mut h, Key::Enter, Modifiers::NONE);
    type_str(&mut h, "un **mot** fort");
    let b = block(&h, 1);
    assert_eq!(b.text, "un mot fort");
    assert_eq!(b.spans, [Span::new(3, 6, Mark::Bold)]);
}

#[test]
fn the_slash_menu_is_filtered_by_typing_and_picked_with_the_keyboard() {
    let mut h = harness(vec![para("")]);
    type_str(&mut h, "/");
    assert!(
        h.query_by_label("Heading 1").is_some(),
        "the menu lists entries"
    );
    type_str(&mut h, "check");
    assert!(
        h.query_by_label("Heading 1").is_none(),
        "the query filters the list"
    );
    key(&mut h, Key::Enter, Modifiers::NONE);
    let b = block(&h, 0);
    assert_eq!(
        b.kind,
        BlockKind::ListItem {
            ordered: false,
            checked: Some(false)
        }
    );
    assert_eq!(b.text, "", "the typed query is removed");
    assert!(h.query_by_label("Checklist").is_none(), "the menu closed");

    // Escape closes the menu and keeps the text; a `/` inside a word doesn't open it.
    let mut h = harness(vec![para("")]);
    type_str(&mut h, "/h1");
    key(&mut h, Key::Escape, Modifiers::NONE);
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(block(&h, 0).text, "/h1");
    assert_eq!(
        h.state().view.editor.doc().len(),
        2,
        "the editor keeps focus after Escape"
    );
    type_str(&mut h, "et/ou");
    assert_eq!(block(&h, 1).text, "et/ou");
    assert!(h.query_by_label("Text").is_none());
}

#[test]
fn the_slash_menu_inserts_a_divider() {
    let mut h = harness(vec![para("avant")]);
    key(&mut h, Key::End, Modifiers::NONE);
    key(&mut h, Key::Enter, Modifiers::NONE);
    type_str(&mut h, "/divi");
    key(&mut h, Key::Enter, Modifiers::NONE);
    let kinds: Vec<BlockKind> = h
        .state()
        .view
        .editor
        .doc()
        .blocks()
        .iter()
        .map(|b| b.kind.clone())
        .collect();
    assert_eq!(
        kinds,
        [
            BlockKind::Paragraph,
            BlockKind::Divider,
            BlockKind::Paragraph
        ]
    );
    type_str(&mut h, "après");
    assert_eq!(block(&h, 2).text, "après", "the caret is after the divider");
}

#[test]
fn the_toolbar_appears_over_a_selection_and_its_buttons_format() {
    let mut h = harness(vec![para("souligner ce mot")]);
    assert!(
        h.query_by_label("Italic").is_none(),
        "no toolbar at a caret"
    );
    select(&mut h, (0, 13), (0, 16));
    h.get_by_label("Italic").click();
    h.run();
    assert_eq!(block(&h, 0).spans, [Span::new(13, 16, Mark::Italic)]);
    // Typing still goes to the editor after a toolbar click.
    key(&mut h, Key::End, Modifiers::NONE);
    type_str(&mut h, "!");
    assert_eq!(block(&h, 0).text, "souligner ce mot!");
}

#[test]
fn the_link_popover_sets_and_removes_a_link() {
    let mut h = harness(vec![para("voir le site")]);
    select(&mut h, (0, 8), (0, 12));
    key(&mut h, Key::K, Modifiers::COMMAND);
    h.get_by_label("Link address")
        .type_text("https://example.org");
    h.run();
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(
        block(&h, 0).spans,
        [Span::new(
            8,
            12,
            Mark::Link("https://example.org".to_owned())
        )]
    );
    // Typing goes back to the document.
    type_str(&mut h, "x");
    assert!(block(&h, 0).text.contains('x'));

    let mut h = harness(vec![para("voir le site").spans(vec![Span::new(
        8,
        12,
        Mark::Link("https://example.org".to_owned()),
    )])]);
    select(&mut h, (0, 9), (0, 9));
    key(&mut h, Key::K, Modifiers::COMMAND);
    h.get_by_label("Remove link").click();
    h.run();
    assert!(block(&h, 0).spans.is_empty());
}

#[test]
fn clicking_a_checkbox_toggles_it_without_moving_the_caret() {
    let task = BlockKind::ListItem {
        ordered: false,
        checked: Some(false),
    };
    let mut h = harness(vec![para("intro"), NewBlock::new(task.clone(), "tâche")]);
    let text_at = h.state().view.screen_pos(pos(&h, 1, 0)).unwrap_or_default();
    // The box is left of the text, on the same line: try points leftwards until one checks it.
    let mut kept = None;
    for dx in 4..40 {
        let before = h.state().view.editor.selection();
        click(&mut h, text_at - egui::vec2(dx as f32, 0.0));
        if block(&h, 1).kind != task {
            kept = Some(before == h.state().view.editor.selection());
            break;
        }
    }
    assert_eq!(
        kept,
        Some(true),
        "a click on the box checks it and leaves the caret"
    );
    assert_eq!(
        h.get_by_role(egui::Role::ListItem)
            .accesskit_node()
            .toggled(),
        Some(egui::accesskit::Toggled::True),
        "screen readers see the new state"
    );
}

#[test]
fn copy_and_paste_keeps_kinds_and_marks() {
    let item = BlockKind::ListItem {
        ordered: false,
        checked: None,
    };
    let mut h = harness(vec![
        NewBlock::new(item.clone(), "un").spans(vec![Span::new(0, 2, Mark::Bold)]),
        NewBlock::new(item.clone(), "deux"),
        para("fin"),
    ]);
    select(&mut h, (0, 0), (1, 4));
    h.event(Event::Copy);
    h.step();
    let copied = h
        .output()
        .platform_output
        .commands
        .iter()
        .find_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
        .unwrap_or_default();
    h.run();
    assert_eq!(copied, "- **un**\n- deux", "the clipboard holds Markdown");
    select(&mut h, (2, 3), (2, 3));
    key(&mut h, Key::Enter, Modifiers::NONE);
    h.event(Event::Paste(copied));
    h.run();
    let doc = h.state().view.editor.doc();
    assert_eq!(doc.len(), 5);
    assert_eq!(doc.blocks()[3].kind, item);
    assert_eq!(doc.blocks()[3].spans, [Span::new(0, 2, Mark::Bold)]);
    assert_eq!(doc.blocks()[4].text, "deux");
}

#[test]
fn pasting_markdown_from_elsewhere_makes_blocks_but_plain_text_stays_plain() {
    let mut h = harness(vec![para("")]);
    h.event(Event::Paste("# Titre\n\n- [x] fait\n".to_owned()));
    h.run();
    assert_eq!(block(&h, 0).kind, BlockKind::Heading(1));
    assert_eq!(block(&h, 1).text, "fait");

    let mut h = harness(vec![para("")]);
    h.event(Event::Paste("  2 * 3 = 6  ".to_owned()));
    h.run();
    assert_eq!(
        block(&h, 0).text,
        "  2 * 3 = 6  ",
        "plain text is inserted exactly"
    );
}

fn html_harness(blocks: Vec<NewBlock>, html: &str) -> Harness<'static, App> {
    let mut h = harness(blocks);
    h.state_mut().html_clipboard = feuillet_gui::editor::HtmlClipboard::Fixed(html.to_owned());
    h.run();
    h
}

const WEB: &str = "<html><body><!--StartFragment--><h2>Résultats</h2><p>Du <b>gras</b> et un \
                   <a href=\"https://example.org/\">lien</a>.</p><ul><li>un</li><li>deux</li></ul>\
                   <p><img src=\"https://example.org/x.png\" alt=\"x\"></p>\
                   <p><img src=\"file:///photos/y.png\" alt=\"y\"></p><!--EndFragment--></body></html>";

#[test]
fn pasting_html_from_a_browser_makes_blocks_and_says_what_it_left_out() {
    let mut h = html_harness(vec![para("")], WEB);
    h.event(Event::Paste(
        "Résultats\nDu gras et un lien.\nun\ndeux".to_owned(),
    ));
    h.run();
    assert_eq!(block(&h, 0).kind, BlockKind::Heading(2));
    assert_eq!(block(&h, 0).text, "Résultats");
    let p = block(&h, 1);
    assert!(p.spans.iter().any(|s| s.mark == Mark::Bold));
    assert!(
        p.spans
            .iter()
            .any(|s| s.mark == Mark::Link("https://example.org/".into()))
    );
    assert!(matches!(block(&h, 2).kind, BlockKind::ListItem { .. }));
    // A picture on the web stays a link to it; a file on this computer isn't read.
    assert!(
        matches!(&block(&h, 4).kind, BlockKind::Image { url, .. } if url == "https://example.org/x.png"),
        "{:?}",
        block(&h, 4).kind
    );
    assert!(
        h.state().notice().is_some_and(|n| n.contains("images (1)")),
        "{:?}",
        h.state().notice()
    );
    // One paste is one undo step.
    h.state_mut().view.editor.undo();
    h.run();
    assert_eq!(h.state().view.editor.doc().len(), 1);
    assert_eq!(block(&h, 0).text, "");
}

#[test]
fn plain_html_and_a_plain_paste_insert_the_text() {
    // HTML that is only plain text: the text, exactly.
    let mut h = html_harness(vec![para("")], "<span style=\"color:red\">  2 * 3  </span>");
    h.event(Event::Paste("  2 * 3  ".to_owned()));
    h.run();
    assert_eq!(block(&h, 0).text, "  2 * 3  ");

    // Ctrl+Shift+V ignores the HTML.
    let mut h = html_harness(vec![para("")], WEB);
    key(&mut h, Key::V, Modifiers::COMMAND | Modifiers::SHIFT);
    h.event(Event::Paste("Résultats".to_owned()));
    h.run();
    assert_eq!(h.state().view.editor.doc().len(), 1);
    assert_eq!(block(&h, 0).kind, BlockKind::Paragraph);
    assert_eq!(block(&h, 0).text, "Résultats");
}

#[test]
fn no_shortcut_belongs_to_two_commands() {
    let mut seen: Vec<(egui::KeyboardShortcut, Command)> = Vec::new();
    for c in commands::ALL {
        // `Tab` and `Shift+Tab` do one thing in a table and another elsewhere.
        if matches!(c, Command::Table(_)) {
            continue;
        }
        assert_eq!(c.keys().is_some(), c.shortcut().is_some(), "{c:?}");
        let Some(s) = c.keys() else { continue };
        if c.is_idea() {
            // The mind map has keys of its own, which must never reach it from the page.
            let (key, m) = (s.logical_key, s.modifiers);
            assert_eq!(commands::for_map_key(key, m), Some(c), "{c:?}");
            assert_ne!(commands::for_key(key, m), Some(c), "{c:?}");
            continue;
        }
        let other = seen.iter().find(|(o, _)| *o == s);
        assert!(other.is_none(), "{c:?} and {other:?}");
        seen.push((s, c));
    }
}
