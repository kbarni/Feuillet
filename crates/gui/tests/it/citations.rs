//! Citations in the editor: shown in the document's style, completed from the bibliography, inserted.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use feuillet_core::{Pos, Selection};
use feuillet_gui::app::App;
use feuillet_gui::commands::Command;
use feuillet_gui::editor::Desk;

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;
type H = Harness<'static, App>;

const BIB: &str = "@article{smith2020, author = {Smith, Anna and Martin, Paul and Durand, Claire}, \
                   title = {Stomatal conductance}, journal = {J}, year = {2020}}\n\
                   @book{doe2019, author = {Doe, John}, title = {Vines}, publisher = {P}, year = {2019}}\n";
const FRONT: &str = "---\nbibliography: refs.bib\n---\n\n";

fn open(dir: &Path, text: &str) -> Res<H> {
    fs::write(dir.join("refs.bib"), BIB)?;
    let doc = dir.join("a.md");
    fs::write(&doc, text)?;
    let app = App::with_library(Some(dir.to_path_buf()), Some(doc), None);
    let mut h = Harness::builder()
        .with_size([1200.0, 600.0])
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    wait(&mut h, "the index", |h| h.state().is_indexed())?;
    Ok(h)
}

fn wait(h: &mut H, what: &str, ok: impl Fn(&H) -> bool) -> Result<(), String> {
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end {
        h.run_steps(2);
        if ok(h) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    Err(format!("waited too long for {what}"))
}

fn caret(h: &mut H, block: usize, offset: usize) {
    let ed = &mut h.state_mut().view.editor;
    let id = ed.doc().blocks()[block].id;
    ed.set_selection(Selection::caret(Pos::new(id, offset)));
    h.state_mut().view.focus();
    h.run_steps(3);
}

fn press(h: &mut H, key: Key) {
    h.event(Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(2);
}

fn text(h: &H, block: usize) -> String {
    h.state().view.editor.doc().blocks()[block].text.clone()
}

fn is_named(h: &H, part: &str) -> bool {
    h.query_all_by(|n| n.label().is_some_and(|l| l.contains(part)))
        .next()
        .is_some()
}

#[test]
fn citations_are_shown_in_their_style_and_unknown_ones_named() -> Res {
    let dir = tempfile::tempdir()?;
    let body = "Début.\n\nVu [@smith2020] et [@nobody].\n\n| A          |\n|------------|\n| [@doe2019] |\n";
    let mut h = open(dir.path(), &format!("{FRONT}{body}"))?;
    wait(&mut h, "the citations", |h| {
        is_named(h, "(Smith et al., 2020)")
    })?;
    assert!(is_named(&h, "(Doe, 2019)"), "in a cell");
    assert!(is_named(&h, "Not in the bibliography: nobody"));
    // Reading them changed nothing.
    let doc = h.state().view.editor.doc();
    assert_eq!(feuillet_md::write(doc), format!("{FRONT}{body}"));
    Ok(())
}

#[test]
fn a_work_is_found_by_its_author_and_the_bracket_is_closed() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = open(dir.path(), &format!("{FRONT}Vu.\n\nReste.\n"))?;
    caret(&mut h, 0, 2);
    h.event(Event::Text(" ".into()));
    for c in ["[", "@", "m", "a", "r", "t"] {
        h.event(Event::Text(c.into()));
        h.run_steps(1);
    }
    wait(&mut h, "the works", |h| {
        is_named(h, "Smith, Martin & Durand (2020)")
    })?;
    assert!(!is_named(&h, "Doe (2019)"));
    press(&mut h, Key::Enter);
    assert_eq!(text(&h, 0), "Vu [@smith2020].");
    // A second work goes in the same brackets.
    caret(&mut h, 0, 6);
    let ctx = h.ctx.clone();
    let view = &mut h.state_mut().view;
    view.run_command(&ctx, Command::InsertCitation, 0.0);
    h.run_steps(2);
    press(&mut h, Key::Enter);
    assert_eq!(text(&h, 0), "Vu [@smith2020; @doe2019].");
    Ok(())
}

#[test]
fn an_at_sign_in_prose_leaves_enter_alone_when_no_work_has_the_word() -> Res {
    let dir = tempfile::tempdir()?;
    let mut h = open(dir.path(), &format!("{FRONT}Vu [@doe2019]\n"))?;
    wait(&mut h, "the citations", |h| is_named(h, "(Doe, 2019)"))?;
    caret(&mut h, 0, 0);
    for c in "@sth".chars() {
        h.event(Event::Text(c.into()));
        h.run_steps(1);
    }
    press(&mut h, Key::Enter);
    assert_eq!(text(&h, 0), "@sth");
    Ok(())
}

#[test]
fn insert_citation_asks_for_a_bibliography_inside_the_library() -> Res {
    let (dir, other) = (tempfile::tempdir()?, tempfile::tempdir()?);
    let mut h = open(dir.path(), "Vu\n")?;
    let outside = other.path().join("x.bib");
    fs::write(&outside, BIB)?;
    let insert = |h: &mut H, file: PathBuf| {
        h.state_mut().desk = Desk::Fixed {
            picked: vec![file],
            copied: vec![],
        };
        caret(h, 0, 2);
        let ctx = h.ctx.clone();
        let view = &mut h.state_mut().view;
        view.run_command(&ctx, Command::InsertCitation, 0.0);
        h.run_steps(2);
    };
    insert(&mut h, outside);
    assert_eq!(h.state().view.editor.doc().front_matter, None);
    assert_eq!(text(&h, 0), "Vu");
    insert(&mut h, dir.path().join("refs.bib"));
    wait(&mut h, "the works", |h| is_named(h, "Doe (2019)"))?;
    press(&mut h, Key::Enter);
    let written = feuillet_md::write(h.state().view.editor.doc());
    assert_eq!(written, format!("{FRONT}Vu [@doe2019]\n"));
    Ok(())
}
