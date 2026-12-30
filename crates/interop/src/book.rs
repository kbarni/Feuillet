//! The text of a book or a manuscript (`layout:` in the properties): exports that look like a novel instead of
//! a report. Their first pages are in [`crate::layout`].
//!
//! What each paragraph is (the text of the book, the first paragraph after something else, a scene break) is
//! worked out here once, as the paragraph's style in the flow, so all the formats agree. PDF, EPUB and HTML
//! draw it in their own writers; Word and OpenDocument get the styles themselves, for the writer to change.

use craft_flow::{FBlock, Flow, Fmt, Inline, Kind, Para};
use craft_wordmodel::props::{CharProps, LineSpacing, ParaProps, TextColor};
use craft_wordmodel::styles::{Style, StyleKind};
use craft_wordmodel::{Align, Block, Document};

use crate::Format;
use crate::layout::{Layout, Look, PLAIN, PLAIN_SIZE};

/// A paragraph of the text, its first line indented.
const TEXT: &str = "BookText";
/// The same after anything that isn't one: not indented.
const FIRST: &str = "BookFirst";
const SCENE: &str = "BookScene";

/// The mark of a scene break, in place of a rule.
const BREAK: &str = "* * *";
/// The same in a manuscript.
const PLAIN_BREAK: &str = "#";

/// Marks the paragraphs of a book, and puts scene breaks in place of its rules.
pub fn mark(flow: &mut Flow, format: Format, look: Look) {
    let is_manuscript = look == Look::Manuscript;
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
            let shown = if is_manuscript { PLAIN_BREAK } else { BREAK };
            p.push_text(shown, &Fmt::default());
            set_style(p, SCENE);
        } else if text {
            set_style(p, if after_text { TEXT } else { FIRST });
        } else if p.kind == Kind::Heading(1) && format == Format::Odt {
            // Set here: the style of a heading can't be changed in this format.
            let heading = chapter(look);
            p.align = heading.align;
            p.page_break = true;
            p.spacing.before = heading.space_before;
            p.spacing.after = heading.space_after;
        }
        after_text = text;
    }
    if is_manuscript && format == Format::Odt {
        plain_faces(&mut flow.blocks);
    }
}

/// Sets the typeface of a manuscript on the text itself, and double spacing on what has no style of a book:
/// OpenDocument gets no change to the usual styles.
fn plain_faces(blocks: &mut [FBlock]) {
    for b in blocks {
        let p = match b {
            FBlock::Para(p) => p,
            FBlock::Table(t) => {
                for cell in t.rows.iter_mut().flatten() {
                    plain_faces(&mut cell.blocks);
                }
                continue;
            }
        };
        if style(p).is_none() && !matches!(p.kind, Kind::Heading(_) | Kind::Code) {
            p.extra.get_or_insert_default().line_spacing = Some(LineSpacing::Multiple(2.0));
        }
        let is_heading = matches!(p.kind, Kind::Heading(_));
        for i in &mut p.inlines {
            match i {
                Inline::Text(_, f) if !f.code => {
                    f.font = Some(PLAIN.into());
                    if is_heading {
                        f.size = Some(PLAIN_SIZE);
                        f.color = Some(Default::default());
                    }
                }
                Inline::Note { blocks, .. } => plain_faces(blocks),
                _ => {}
            }
        }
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
fn chapter(look: Look) -> ParaProps {
    ParaProps {
        align: Some(Align::Center),
        page_break_before: Some(true),
        // A manuscript's chapters start a third of the way down.
        space_before: Some(if look == Look::Manuscript {
            170.0
        } else {
            72.0
        }),
        space_after: Some(36.0),
        ..ParaProps::default()
    }
}

pub fn paragraph_style(id: &str, name: &str, para: ParaProps) -> Style {
    Style {
        id: id.to_owned(),
        name: name.to_owned(),
        kind: StyleKind::Paragraph,
        based_on: Some("Normal".to_owned()),
        para,
        quick: true,
        ..Style::default()
    }
}

/// Adds the styles of a book or a manuscript to a word-processor document, on A4 pages. A book's text is
/// justified and hyphenated; a manuscript's is neither.
pub fn dress(doc: &mut Document, look: Look) {
    let is_manuscript = look == Look::Manuscript;
    let text = paragraph_style;
    let body = ParaProps {
        align: Some(if is_manuscript {
            Align::Left
        } else {
            Align::Justify
        }),
        indent_first: Some(if is_manuscript { 36.0 } else { 18.0 }),
        space_before: Some(0.0),
        space_after: Some(0.0),
        line_spacing: Some(LineSpacing::Multiple(if is_manuscript {
            2.0
        } else {
            1.15
        })),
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
        let set = chapter(look);
        heading.para.align = set.align;
        heading.para.page_break_before = set.page_break_before;
        heading.para.space_before = set.space_before;
        heading.para.space_after = set.space_after;
        heading.next = Some(FIRST.to_owned());
    }
    if is_manuscript {
        let plain = |c: &mut CharProps| {
            (c.font, c.size) = (Some(PLAIN.to_owned()), Some(PLAIN_SIZE));
            (c.font_ascii_theme, c.font_hansi_theme) = (None, None);
        };
        if let Some(normal) = styles.get_mut("Normal") {
            plain(&mut normal.chr);
            normal.para.line_spacing = Some(LineSpacing::Multiple(2.0));
            normal.para.space_after = Some(0.0);
        }
        for n in 1..=6 {
            if let Some(heading) = styles.get_mut(&format!("Heading{n}")) {
                plain(&mut heading.chr);
                heading.chr.bold = Some(true);
                heading.chr.color = Some(TextColor::default());
            }
        }
    }
    // A4, as the PDF; craft's own default is US Letter.
    (doc.last_section.page_w, doc.last_section.page_h) = (595.3, 841.9);
    if is_manuscript {
        return;
    }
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

/// The article craft writes as a `book` or a manuscript, with its first pages. In a book a level 1 heading is
/// a chapter, and each level under it one higher.
pub fn latex(tex: &str, layout: &Layout) -> String {
    let text = craft_latex::escape_text;
    let front = layout.front.as_ref();
    if layout.look == Look::Manuscript {
        let mut tex = tex
            .replacen(
                "\\documentclass{article}",
                "\\documentclass[12pt,a4paper]{article}",
                1,
            )
            .replace("\\section*{", "\\manuscriptchapter{");
        let running = text(&layout.running);
        let setup = format!(
            "\\usepackage[margin=2.5cm]{{geometry}}
\\linespread{{1.66}}
\\raggedright
\\setlength{{\\parindent}}{{1.27cm}}
\\setlength{{\\parskip}}{{0pt}}
\\pagestyle{{myheadings}}
\\markright{{{running}}}
\\newcommand{{\\manuscriptchapter}}[1]{{\\clearpage\\vspace*{{6cm}}{{\\centering\\bfseries #1\\par}}\\vspace{{1cm}}}}

\\begin{{document}}
"
        );
        let mut start = setup;
        if let Some(f) = front {
            let sender: Vec<String> = f.sender().iter().map(|l| text(l)).collect();
            let lines = [&f.title, &f.subtitle, &f.author].map(|l| text(l));
            let shown: Vec<String> = lines
                .iter()
                .enumerate()
                .filter(|(_, l)| !l.is_empty())
                .map(|(i, l)| match i {
                    0 => format!("\\textbf{{{l}}}\\par"),
                    _ => format!("{l}\\par"),
                })
                .collect();
            start.push_str(&format!(
                "\\thispagestyle{{empty}}
{{\\linespread{{1}}\\selectfont\\noindent\\begin{{tabular}}[t]{{@{{}}l@{{}}}}{}\\end{{tabular}}\\hfill {}\\par}}
\\vspace*{{6cm}}
{{\\centering {}}}
\\vspace{{1cm}}
",
                sender.join("\\\\"),
                text(&f.length),
                shown.join("\n")
            ));
        }
        tex = tex.replacen("\\begin{document}\n", &start, 1);
        return tex;
    }
    let mut tex = tex.replacen("\\documentclass{article}", "\\documentclass{book}", 1);
    // With contents, the headings must be known to LaTeX, though without numbers.
    let star = if layout.contents.is_some() { "" } else { "*" };
    // In this order, so none is raised twice. Braces and backslashes of the text are escaped: these are commands.
    for (from, to) in [
        ("section", "chapter"),
        ("subsection", "section"),
        ("subsubsection", "subsection"),
        ("paragraph", "subsubsection"),
        ("subparagraph", "paragraph"),
    ] {
        tex = tex.replace(&format!("\\{from}*{{"), &format!("\\{to}{star}{{"));
    }
    if layout.contents.is_some() {
        let lines = tex.split_inclusive('\n');
        tex = lines.map(without_note).collect();
    }
    let mut start = String::from("\\begin{document}\n");
    if layout.contents.is_some() {
        start = format!(
            "\\setcounter{{secnumdepth}}{{-2}}\n\\setcounter{{tocdepth}}{{{}}}\n\n{start}",
            crate::layout::DEPTH - 1
        );
    }
    if let Some(f) = front {
        start.push_str("\n\\begin{titlepage}\n\\centering\n\\vspace*{\\stretch{1}}\n");
        for (size, line) in [
            ("\\Huge\\bfseries", &f.title),
            ("\\Large", &f.subtitle),
            ("\\Large", &f.author),
        ] {
            if !line.is_empty() {
                start.push_str(&format!(
                    "{{{size} {}\\par}}\n\\vspace{{1cm}}\n",
                    text(line)
                ));
            }
        }
        start.push_str("\\vspace*{\\stretch{2}}\n\\end{titlepage}\n");
    }
    if layout.contents.is_some() {
        start.push_str("\n\\tableofcontents\n\\clearpage\n");
    }
    tex.replacen("\\begin{document}\n", &start, 1)
}

/// A heading's line with, for the contents, the heading without the numbers of its notes.
fn without_note(line: &str) -> String {
    const NOTE: &str = "\\textsuperscript{";
    let heading = ["\\chapter{", "\\section{"]
        .into_iter()
        .find_map(|cmd| Some((cmd, line.strip_prefix(cmd)?.trim_end().strip_suffix('}')?)));
    let Some((cmd, text)) = heading.filter(|(_, t)| t.contains(NOTE)) else {
        return line.to_owned();
    };
    let mut short = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(NOTE) {
        short.push_str(before);
        match after.split_once('}') {
            Some((n, end)) if n.chars().all(|c| c.is_ascii_digit()) => rest = end,
            _ => {
                short.push_str(NOTE);
                rest = after;
            }
        }
    }
    short.push_str(rest);
    // The braces keep a `]` of the heading in it.
    let cmd = cmd.trim_end_matches('{');
    format!("{cmd}[{{{short}}}]{{{text}}}\n")
}
