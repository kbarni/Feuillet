//! The book layout (`layout: book` in the properties): exports that look like a novel instead of a report.
//!
//! What each paragraph is (the text of the book, the first paragraph after something else, a scene break) is
//! worked out here once, as the paragraph's style in the flow, so all the formats agree. PDF, EPUB and HTML
//! draw it in their own writers; Word and OpenDocument get the styles themselves, for the writer to change.

use craft_flow::{FBlock, Flow, Fmt, Inline, Kind, Para};
use craft_wordmodel::props::{LineSpacing, ParaProps};
use craft_wordmodel::styles::{Style, StyleKind};
use craft_wordmodel::{Align, Block, Document};

use crate::Format;

/// A paragraph of the text, its first line indented.
const TEXT: &str = "BookText";
/// The same after anything that isn't one: not indented.
const FIRST: &str = "BookFirst";
const SCENE: &str = "BookScene";

/// The mark of a scene break, in place of a rule.
const BREAK: &str = "* * *";

/// Marks the paragraphs of a book, and puts scene breaks in place of its rules.
pub fn mark(flow: &mut Flow, format: Format) {
    let mut after_text = false;
    for b in &mut flow.blocks {
        let FBlock::Para(p) = b else {
            after_text = false;
            continue;
        };
        let text = is_text(p);
        if p.kind == Kind::Rule {
            *p = Para {
                align: Some(Align::Center),
                keep_next: true,
                ..Para::default()
            };
            p.push_text(BREAK, &Fmt::default());
            set_style(p, SCENE);
        } else if text {
            set_style(p, if after_text { TEXT } else { FIRST });
        } else if p.kind == Kind::Heading(1) && format == Format::Odt {
            // Set here: the style of a heading can't be changed in this format.
            let heading = chapter();
            p.align = heading.align;
            p.page_break = true;
            p.spacing.before = heading.space_before;
            p.spacing.after = heading.space_after;
        }
        after_text = text;
    }
}

/// Whether this is a paragraph of the text: not a figure, a displayed formula or something set apart.
pub fn is_text(p: &Para) -> bool {
    p.kind == Kind::Normal
        && p.list.is_none()
        && p.align.is_none()
        && !p.keep_next
        && p.inlines
            .iter()
            .any(|i| matches!(i, Inline::Text(t, _) if !t.trim().is_empty()))
}

fn set_style(p: &mut Para, style: &str) {
    p.extra.get_or_insert_default().style = Some(style.to_owned());
}

fn style(p: &Para) -> Option<&str> {
    p.extra.as_ref()?.style.as_deref()
}

/// Whether the first line of the paragraph is indented.
pub fn is_indented(p: &Para) -> bool {
    style(p) == Some(TEXT)
}

pub fn is_scene_break(p: &Para) -> bool {
    style(p) == Some(SCENE)
}

/// How a chapter's heading is set.
fn chapter() -> ParaProps {
    ParaProps {
        align: Some(Align::Center),
        page_break_before: Some(true),
        space_before: Some(72.0),
        space_after: Some(36.0),
        ..ParaProps::default()
    }
}

/// Adds the styles of a book to a word-processor document, on A4 pages, and has its text hyphenated.
pub fn dress(doc: &mut Document) {
    let text = |id: &str, name: &str, para: ParaProps| Style {
        id: id.to_owned(),
        name: name.to_owned(),
        kind: StyleKind::Paragraph,
        based_on: Some("Normal".to_owned()),
        para,
        quick: true,
        ..Style::default()
    };
    let body = ParaProps {
        align: Some(Align::Justify),
        indent_first: Some(18.0),
        space_before: Some(0.0),
        space_after: Some(0.0),
        line_spacing: Some(LineSpacing::Multiple(1.15)),
        ..ParaProps::default()
    };
    let mut first = body.clone();
    first.indent_first = Some(0.0);
    let scene = ParaProps {
        align: Some(Align::Center),
        space_before: Some(12.0),
        space_after: Some(12.0),
        keep_next: Some(true),
        ..ParaProps::default()
    };
    let styles = std::sync::Arc::make_mut(&mut doc.styles);
    let mut first = text(FIRST, "Book First Paragraph", first);
    // Enter at the end of a first paragraph goes on with an indented one.
    first.next = Some(TEXT.to_owned());
    let mut scene = text(SCENE, "Book Scene Break", scene);
    scene.next = Some(FIRST.to_owned());
    styles.upsert(text(TEXT, "Book Text", body));
    styles.upsert(first);
    styles.upsert(scene);
    if let Some(heading) = styles.get_mut("Heading1") {
        let set = chapter();
        heading.para.align = set.align;
        heading.para.page_break_before = set.page_break_before;
        heading.para.space_before = set.space_before;
        heading.para.space_after = set.space_after;
        heading.next = Some(FIRST.to_owned());
    }
    // A4, as the PDF; craft's own default is US Letter.
    (doc.last_section.page_w, doc.last_section.page_h) = (595.3, 841.9);
    doc.settings.auto_hyphenation = true;
    // OpenDocument has it on each paragraph.
    for block in &mut doc.body {
        if let Block::Para(p) = std::sync::Arc::make_mut(block)
            && matches!(p.props.style.as_deref(), Some(TEXT | FIRST))
        {
            p.props.suppress_hyphens = Some(false);
        }
    }
}

/// The article craft writes as a `book`: a level 1 heading is a chapter, and each level under it one higher.
pub fn latex(tex: &str) -> String {
    let mut tex = tex.replacen("\\documentclass{article}", "\\documentclass{book}", 1);
    // In this order, so none is raised twice. Braces and backslashes of the text are escaped: these are commands.
    for (from, to) in [
        ("section", "chapter"),
        ("subsection", "section"),
        ("subsubsection", "subsection"),
        ("paragraph", "subsubsection"),
        ("subparagraph", "paragraph"),
    ] {
        tex = tex.replace(&format!("\\{from}*{{"), &format!("\\{to}*{{"));
    }
    tex
}
