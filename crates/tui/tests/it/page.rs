use super::*;

#[test]
fn typed_text_with_accents_is_shown_and_saved() -> Res {
    let mut b = Bench::new(&[("a.md", "")])?;
    b.type_text("# Été à Noël\nL");
    // A dead key or an input method can send a cluster in one paste.
    b.event(Event::Paste("a forêt où naît l'œuvre".to_owned()));
    assert!(b.shows("Été à Noël"), "{}", b.screen());
    assert!(
        !b.shows("# Été"),
        "no Markdown on the page:\n{}",
        b.screen()
    );
    b.wait(30.0);
    assert_eq!(b.file("a.md"), "# Été à Noël\n\nLa forêt où naît l'œuvre\n");
    Ok(())
}

#[test]
fn the_cursor_is_where_the_next_character_goes() -> Res {
    let mut b = Bench::new(&[("a.md", "日本語 et **gras** ici\n\n- une puce\n")])?;
    for _ in 0..30 {
        let before = b.cursor();
        b.type_text("x");
        let cell = b.terminal.backend().buffer().cell(before).ok_or("a cell")?;
        assert_eq!(cell.symbol(), "x", "{}", b.screen());
        b.key(KeyCode::Backspace);
        b.key(KeyCode::Right);
    }
    Ok(())
}

#[test]
fn moving_and_folding_change_nothing_in_the_file() -> Res {
    let text = "---\ntitle: T\n---\n\n# A\n\n> [!tip]- Plié\n> dedans\n\n| a | b |\n| - | - |\n| 1 | 2 |\n\n<div>brut</div>\n\n![x](y.png)\n\n$$\nx^2\n$$\n\n```rust\nfn f() {}\n```\n\nfin\n";
    let mut b = Bench::new(&[("a.md", text)])?;
    let before = b.app.page.editor.doc().revision();
    assert!(!b.shows("dedans"), "folded:\n{}", b.screen());
    for code in [
        KeyCode::Down,
        KeyCode::Up,
        KeyCode::PageDown,
        KeyCode::PageUp,
        KeyCode::End,
    ] {
        for _ in 0..12 {
            b.key(code);
        }
    }
    b.press(KeyCode::Home, CTRL);
    b.key(KeyCode::Down);
    b.alt('t');
    assert!(b.shows("dedans"), "{}", b.screen());
    assert_eq!(b.app.page.editor.doc().revision(), before);
    b.wait(30.0);
    assert_eq!(b.file("a.md"), text);
    Ok(())
}

#[test]
fn up_and_down_go_through_wrapped_lines_and_keep_the_column() -> Res {
    let long = "mot ".repeat(60);
    let mut b = Bench::sized(&[("a.md", &format!("{long}\n\nx\n\n{long}\n"))], 40, 24)?;
    for _ in 0..10 {
        b.key(KeyCode::Right);
    }
    let start = b.app.page.editor.selection().head;
    let x = b.cursor().x;
    b.key(KeyCode::Down);
    let next = b.app.page.editor.selection().head;
    assert!(next.block == start.block && next.offset > start.offset);
    let blocks: Vec<_> = b
        .app
        .page
        .editor
        .doc()
        .blocks()
        .iter()
        .map(|b| b.id)
        .collect();
    while b.app.page.editor.selection().head.block != blocks[2] {
        b.key(KeyCode::Down);
    }
    assert_eq!(b.cursor().x, x);
    while b.app.page.editor.selection().head.block != blocks[0] {
        b.key(KeyCode::Up);
    }
    for _ in 0..20 {
        b.key(KeyCode::Up);
    }
    assert_eq!(b.app.page.editor.selection().head.offset, 0);
    Ok(())
}

#[test]
fn the_slash_menu_changes_the_block_and_leaves_no_slash() -> Res {
    let mut b = Bench::new(&[("a.md", "")])?;
    b.type_text("/quote");
    assert!(b.shows("Quote"), "{}", b.screen());
    b.key(KeyCode::Enter);
    b.type_text("dit");
    assert_eq!(b.text(), "> dit\n");
    Ok(())
}

#[test]
fn keys_of_an_old_terminal_reach_the_formatting() -> Res {
    let mut b = Bench::new(&[("a.md", "titre\n\ncorps\n")])?;
    b.alt('é');
    b.key(KeyCode::Down);
    b.press(KeyCode::End, SHIFT);
    b.press(KeyCode::Home, NONE);
    b.press(KeyCode::End, SHIFT);
    b.alt('i');
    assert_eq!(b.text(), "## titre\n\n*corps*\n");
    b.ctrl('z');
    b.ctrl('z');
    assert_eq!(b.text(), "titre\n\ncorps\n");
    Ok(())
}

#[test]
fn a_table_is_filled_with_tab_and_arrows_stay_in_the_column() -> Res {
    let mut b = Bench::new(&[("a.md", "| a | b |\n| --- | --- |\n| 1 | 2 |\n")])?;
    b.key(KeyCode::Tab);
    b.key(KeyCode::Down);
    b.type_text("X");
    b.key(KeyCode::Tab);
    b.type_text("neuf");
    let text = b.text();
    let cells = |l: &str| {
        l.split('|')
            .map(|c| c.trim().to_owned())
            .collect::<Vec<_>>()
    };
    let rows: Vec<_> = text.lines().map(cells).collect();
    assert_eq!(rows[2][1], "1", "{text}");
    assert!(
        rows[2][2].contains('X') && rows[2][2].contains('2'),
        "{text}"
    );
    assert_eq!(rows[3][1], "neuf", "{text}");
    Ok(())
}

#[test]
fn what_is_copied_here_is_pasted_whole_and_other_text_is_markdown() -> Res {
    let mut b = Bench::new(&[("a.md", "- [ ] un **gras**\n")])?;
    b.ctrl('a');
    b.ctrl('c');
    b.press(KeyCode::End, CTRL);
    b.key(KeyCode::Enter);
    b.ctrl('v');
    assert_eq!(
        b.text().matches("- [ ] un **gras**").count(),
        2,
        "{}",
        b.text()
    );
    b.key(KeyCode::Enter);
    b.key(KeyCode::Enter);
    // Terminals paste line ends as carriage returns.
    b.event(Event::Paste("## Titre\r\rcorps".to_owned()));
    assert!(
        b.text().ends_with("\n\n## Titre\n\ncorps\n"),
        "{}",
        b.text()
    );
    Ok(())
}

#[test]
fn find_and_replace_all() -> Res {
    let mut b = Bench::new(&[("a.md", "Un été, deux étés.\n\nÉté\n")])?;
    b.alt('r');
    b.type_text("ete");
    assert!(b.shows("1/3"), "{}", b.screen());
    b.key(KeyCode::Tab);
    b.type_text("hiver");
    b.alt('a');
    assert_eq!(b.text(), "Un hiver, deux hivers.\n\nhiver\n");
    b.key(KeyCode::Esc);
    b.ctrl('z');
    assert_eq!(b.text(), "Un été, deux étés.\n\nÉté\n");
    Ok(())
}

#[test]
fn the_mouse_places_the_caret_selects_words_and_checks_boxes() -> Res {
    let mut b = Bench::new(&[("a.md", "un deux trois\n\n- [ ] faire\n")])?;
    let (x, y) = b.find("deux")?;
    b.click(x + 1, y);
    b.click(x + 1, y);
    assert_eq!(b.app.page.editor.selected_text(), "deux");
    let (x, y) = b.find("faire")?;
    b.click(x - 3, y);
    assert!(
        b.text().contains("- [x] faire"),
        "{}\n{}",
        b.text(),
        b.screen()
    );
    Ok(())
}

#[test]
fn a_footnote_is_written_from_its_reference() -> Res {
    let mut b = Bench::new(&[("a.md", "mot\n")])?;
    b.key(KeyCode::End);
    b.command("Insert footnote");
    b.type_text("la note");
    b.key(KeyCode::Enter);
    let text = b.text();
    assert!(
        text.contains("la note") && text.contains("[^"),
        "{text}\n{}",
        b.screen()
    );
    Ok(())
}

#[test]
fn a_link_is_put_on_the_selection_and_opened_only_when_it_is_a_web_address() -> Res {
    let mut b = Bench::new(&[("a.md", "ici\n\n[x](file:///etc/passwd)\n")])?;
    b.press(KeyCode::End, SHIFT);
    b.ctrl('k');
    b.type_text("https://example.org");
    b.key(KeyCode::Enter);
    assert!(
        b.text().starts_with("[ici](https://example.org)"),
        "{}",
        b.text()
    );
    b.app.open_url = |_| Err(std::io::Error::other("opened"));
    b.press(KeyCode::Home, CTRL);
    b.command("Follow link");
    assert!(b.app.notice().is_some_and(|n| n.contains("opened")));
    b.press(KeyCode::End, CTRL);
    b.command("Follow link");
    assert!(b.app.notice().is_some_and(|n| !n.contains("opened")));
    Ok(())
}

#[test]
fn every_size_of_window_can_be_drawn_with_everything_open() -> Res {
    let text = "# T\n\n> [!note] n\n> - a\n>   - b\n\n| aaaa | bbbb | cccc |\n| - | - | - |\n| 1 | 2 | 3 |\n\n日本語 [[a]] [^1]\n\n[^1]: note\n";
    for (w, h) in [
        (1, 1),
        (4, 2),
        (9, 4),
        (14, 6),
        (30, 8),
        (97, 12),
        (200, 50),
    ] {
        let mut b = Bench::sized(&[("a.md", text)], w, h)?;
        for c in ['p', 'f', 'k', 'e', ','] {
            b.ctrl(c);
            b.key(KeyCode::Down);
            b.key(KeyCode::Esc);
        }
        for c in ['o', 'p', 'y', 'l', 'f', 'r', 'e', ',', 's'] {
            b.alt(c);
            b.key(KeyCode::Down);
            b.key(KeyCode::Esc);
        }
        b.press(KeyCode::End, CTRL);
        b.type_text("/");
        // Looking at things changed nothing.
        let same = feuillet_md::write(&feuillet_md::read(text));
        assert_eq!(b.text(), same.trim_end().to_owned() + "/\n");
    }
    Ok(())
}

#[test]
fn commands_are_suggested_in_formulas_only() -> Res {
    let mut b = Bench::new(&[("a.md", "")])?;
    // The closing dollar is still to come.
    b.type_text("été $\\alp");
    assert!(b.shows("\\alpha"), "{}", b.screen());
    b.key(KeyCode::Tab);
    b.type_text(" + \\fra");
    b.key(KeyCode::Enter);
    // The caret is in the first pair of braces.
    b.type_text("1");
    b.key(KeyCode::Right);
    b.key(KeyCode::Right);
    b.type_text("2");
    b.key(KeyCode::Right);
    b.type_text("$ et \\alp");
    assert!(!b.shows("\\alpha  "), "{}", b.screen());
    assert!(
        b.text().starts_with("été $\\alpha + \\frac{1}{2}$ et"),
        "{}",
        b.text()
    );
    Ok(())
}

#[test]
fn enter_after_a_whole_command_goes_to_the_next_line_of_a_formula() -> Res {
    let mut b = Bench::new(&[("a.md", "$$\nx\n$$\n")])?;
    b.key(KeyCode::End);
    b.type_text(" = \\beta\ny \\bet");
    b.key(KeyCode::Down);
    b.key(KeyCode::Up);
    b.key(KeyCode::Enter);
    assert_eq!(b.text(), "$$\nx = \\beta\ny \\beta\n$$\n");
    // Escape leaves what was typed.
    b.type_text(" \\gam");
    b.key(KeyCode::Esc);
    b.key(KeyCode::Enter);
    assert!(b.text().contains("\\gam\n"), "{}", b.text());
    Ok(())
}

#[test]
fn a_picture_is_aligned_from_its_properties() -> Res {
    let before = "![Vue](v.png){width=50%}\n";
    let mut b = Bench::new(&[("a.md", before)])?;
    b.command("Image properties");
    b.key(KeyCode::End);
    b.key(KeyCode::Enter);
    assert!(b.shows("Right"), "{}", b.screen());
    assert!(b.text().contains("align=right"), "{}", b.text());
    b.key(KeyCode::Enter);
    assert!(b.text().contains("align=left"), "{}", b.text());
    // Centred is how a picture is: nothing in the file says it.
    b.key(KeyCode::Enter);
    assert_eq!(b.text(), before);
    Ok(())
}

#[test]
fn characters_are_counted_where_there_is_room() -> Res {
    let files = [("a.md", "été là\n")];
    let mut b = Bench::sized(&files, 100, 24)?;
    assert!(b.shows("2 words · 6 characters"), "{}", b.screen());
    b.press(KeyCode::Right, SHIFT);
    assert!(b.shows("1/6 characters"), "{}", b.screen());
    let narrow = Bench::sized(&files, 40, 24)?;
    assert!(narrow.shows("2 words"), "{}", narrow.screen());
    assert!(!narrow.shows("characters"));
    Ok(())
}

#[test]
fn a_number_in_a_table_is_never_cut() -> Res {
    let cells = [
        "Straw from hard seed",
        "10.71",
        "12.4825",
        "−21.64",
        "15.927",
    ];
    let line = |c: &[&str]| format!("| {} |\n", c.join(" | "));
    let head = ["Yield", "1899 Light", "1899 Heavy", "1900 Light", "Average"];
    let text = line(&head) + &line(&["---"; 5]) + &line(&cells);
    for wide in (40..100).step_by(3) {
        let b = Bench::sized(&[("a.md", &text)], wide, 60)?;
        for n in &cells[1..] {
            assert!(b.shows(n), "{n} at {wide}:\n{}", b.screen());
        }
    }
    Ok(())
}

#[test]
fn merged_cells_are_drawn_as_one_and_arrows_go_through_them() -> Res {
    let md = "\
+------+-------------+
| Plot | Yield       |
|      +------+------+
|      | 2025 | 2026 |
+======+======+======+
| A    | 8    | 9    |
+------+------+------+
";
    let mut b = Bench::new(&[("a.md", md)])?;
    let screen = b.screen();
    let line = |word: &str| screen.lines().find(|l| l.contains(word)).unwrap_or("");
    let bars = |l: &str| l.matches('│').count();
    assert_eq!(bars(line("2025")) - bars(line("Yield")), 1, "{screen}");
    // The header ends after its second row.
    let rule = screen.lines().position(|l| l.contains('┼'));
    let years = screen.lines().position(|l| l.contains("2025"));
    assert_eq!(rule, years.map(|y| y + 1), "{screen}");

    // Up from the last column: 2026, then Yield, which is over it.
    for _ in 0..5 {
        b.key(KeyCode::Tab);
    }
    b.key(KeyCode::Up);
    b.key(KeyCode::Up);
    b.type_text("X");
    let text = b.text();
    let yields = text.lines().find(|l| l.contains("ield")).unwrap_or("");
    assert!(yields.contains('X'), "{text}");
    Ok(())
}
