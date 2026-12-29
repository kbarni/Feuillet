use feuillet_core::table::Table;
use feuillet_core::{BlockKind, Mark, NewBlock, Span};
use feuillet_md::{read, write, write_blocks};

/// A file in canonical form: reading and writing it gives the same bytes.
const CANONICAL: &str = "---
title: Vine water stress, 2026 season
lang: fr
---

# Results

Stomatal conductance dropped after day 40, as **predicted** by the *model*.

## Notes de terrain

Un paragraphe avec du `code`, du ==surligné==, du ~~barré~~, du <u>souligné</u> et un [lien](https://example.org).

Une ligne\\
puis une autre après un saut de ligne.

> Une citation
>
> sur deux paragraphes.

---

- premier point
- second point
  - sous-point
    1. numéro un
    2. numéro deux
- [ ] tâche à faire
- [x] tâche faite

1. un
2. deux

| Plot | Yield |
|------|------:|
| A    | 8.2   |

```rust
fn main() {}
```

![Stomatal conductance](attachments/gs.png){#fig:gs width=70%}

Voir [[Calibration notes#2026]] et la note[^1], avec $g_s = g_0$.

[^1]: Une note de bas de page.

> [!note] Draft
> Figures still use the July data.

# References

::: {#refs}
:::
";

#[test]
fn a_canonical_file_round_trips_byte_for_byte() {
    let out = write(&read(CANONICAL));
    if out != CANONICAL {
        for (i, (a, b)) in CANONICAL.lines().zip(out.lines()).enumerate() {
            assert_eq!(a, b, "first difference at line {}", i + 1);
        }
        assert_eq!(out, CANONICAL);
    }
}

#[test]
fn the_canonical_file_has_the_expected_structure() {
    let doc = read(CANONICAL);
    let kinds: Vec<&BlockKind> = doc.blocks().iter().map(|b| &b.kind).collect();
    assert_eq!(kinds[0], &BlockKind::Heading(1));
    assert!(kinds.contains(&&BlockKind::Divider));
    let count = |f: fn(&BlockKind) -> bool| kinds.iter().filter(|k| f(k)).count();
    assert_eq!(
        count(|k| *k == BlockKind::Raw),
        1,
        "only the fenced div stays raw"
    );
    assert_eq!(count(|k| matches!(k, BlockKind::Table(_))), 1);
    assert_eq!(count(|k| matches!(k, BlockKind::Code { .. })), 1);
    assert_eq!(count(|k| matches!(k, BlockKind::FootnoteDef { .. })), 1);
    assert_eq!(count(|k| matches!(k, BlockKind::Callout { .. })), 1);
    let nested: Vec<u8> = doc
        .blocks()
        .iter()
        .filter(|b| matches!(b.kind, BlockKind::ListItem { .. }))
        .map(|b| b.indent)
        .collect();
    assert_eq!(nested, [0, 0, 1, 2, 2, 0, 0, 0, 0]);
    let marks = doc
        .blocks()
        .iter()
        .find(|b| b.text.starts_with("Un paragraphe"))
        .map(|b| b.spans.clone())
        .unwrap_or_default();
    for m in [
        Mark::Code,
        Mark::Highlight,
        Mark::Strike,
        Mark::Underline,
        Mark::Link("https://example.org".into()),
    ] {
        assert!(marks.iter().any(|s| s.mark == m), "missing {m:?}");
    }
    let image = doc
        .blocks()
        .iter()
        .find(|b| matches!(b.kind, BlockKind::Image { .. }));
    assert_eq!(
        image.map(|b| b.text.as_str()),
        Some("Stomatal conductance"),
        "the picture is a block, its text the caption"
    );
    let inside = doc.blocks().iter().find(|b| b.depth == 1);
    assert_eq!(
        inside.map(|b| b.text.as_str()),
        Some("Figures still use the July data.")
    );
}

/// Files written by other apps: not canonical, but nothing may be lost, and a second save is stable.
const FOREIGN: &[&str] = &[
    // Setext headings, `*` bullets, `__bold__`, hard-wrapped paragraph, reference link and definition.
    "Title\n=====\n\n* one\n* two\n\nSome __bold__ and _italic_ text\nwrapped over two lines with a [ref link][r].\n\n[r]: https://example.org \"Title\"\n",
    // Loose list, list starting at 3, list item with two paragraphs, indented code.
    "- a\n\n- b\n\n3. three\n4. four\n\n- item\n\n  second paragraph\n\n    indented code\n",
    // Inline HTML, autolink, entities, escaped characters, emphasis edge cases.
    "<div>block html</div>\n\nSee <https://example.org> &amp; &copy; \\*not emphasis\\* and 2*3*4 and snake_case_name.\n",
    // Quote with a list inside, nested quote, Obsidian embeds and block ids.
    "> - in a quote\n> > nested\n\n![[image.png]] and a block ^abc123\n\nText with trailing spaces  \nhard break.\n",
    // Windows line endings and a math block.
    "Line one\r\n\r\n$$\r\nx^2\r\n$$\r\n",
];

#[test]
fn foreign_files_keep_their_content_and_a_second_save_is_stable() {
    for src in FOREIGN {
        let once = write(&read(src));
        let twice = write(&read(&once));
        assert_eq!(once, twice, "second save changed the output of {src:?}");
        for keep in [
            "block html",
            "https://example.org",
            "indented code",
            "image.png",
            "^abc123",
            "x^2",
            "nested",
        ] {
            if src.contains(keep) {
                assert!(once.contains(keep), "{keep:?} lost from {src:?}:\n{once}");
            }
        }
    }
}

/// Content that used to be dropped or changed by a save.
#[test]
fn what_the_editor_has_no_form_for_is_kept_as_written() {
    for src in [
        // Formatting tags that nothing closes in their block, or with nothing in them.
        "a <b>bold\n",
        "Press <b>Enter\n\nThen</b> go.\n",
        "x <u></u> y <b>one <b></b> two\n",
        "# A <mark>title\n",
        "| a <i>b | c |\n|--------|---|\n| d      | e |\n",
        // Notes defined in a quote or a list.
        "> Quoted.[^1]\n>\n> [^1]: The note.\n",
        "> [^1]: Alone.\n",
        "- item[^1]\n\n  [^1]: The note.\n\nAfter.\n",
        "- 1. [^1]: In a list in a list.\n",
        // Pandoc's subscript, beside what is struck out.
        "H~2~O, x^2^ and ~~gone~~.\n",
        // Addresses that look like they hold a character reference, or an escape.
        "[x](a&amp;copy;b) and [y](http://e.org/?a=1&copy=3)\n",
        "[x](<a \\\\(b.md>)\n",
        "![p](a&amp;lt;b.png)\n",
        // Links around nothing.
        "a [](http://e.org/x) b\n",
        // Formatting around source on two lines.
        "**bold <span\nclass=\"x\">more**\n",
    ] {
        assert_eq!(write(&read(src)), src);
    }
}

#[test]
fn formatting_part_of_a_link_does_not_break_it() {
    let text = "Voir [[Une note]] ici";
    let marks = |m: Mark| vec![Span::new(5, 17, Mark::Raw), Span::new(0, 9, m)];
    for (mark, expected) in [
        (Mark::Underline, "<u>Voir [[Une note]]</u> ici\n"),
        (Mark::Bold, "**Voir [[Une note]]** ici\n"),
    ] {
        let b = NewBlock::new(BlockKind::Paragraph, text).spans(marks(mark));
        assert_eq!(write_blocks(None, &[b]), expected);
    }
}

#[test]
fn source_left_open_by_an_edit_does_not_take_in_what_follows() {
    let raw = |text: &str| NewBlock::new(BlockKind::Raw, text);
    let after = NewBlock::new(BlockKind::Paragraph, "After.");
    for text in ["code\n  ```\n\n  tail", "<!-- a note", "````\nx\n```"] {
        let md = write_blocks(None, &[raw(text), after.clone()]);
        assert!(md.contains(text), "{md}");
        let doc = read(&md);
        assert_eq!(doc.last().text, "After.", "{md}");
        assert_eq!(doc.last().kind, BlockKind::Paragraph, "{md}");
        let words = |s: &str| s.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        let again = write(&doc);
        assert_eq!(words(&again), words(&md));
        assert_eq!(write(&read(&again)), again);
        // At the end of the file there is nothing to protect.
        assert_eq!(write_blocks(None, &[raw(text)]), format!("{text}\n"));
    }
}

#[test]
fn entities_are_decoded_into_their_characters() {
    let out = write(&read(FOREIGN[2]));
    assert!(out.contains("& ©"), "{out}");
}

#[test]
fn reference_links_and_definitions_are_kept_as_written() {
    let out = write(&read(FOREIGN[0]));
    assert!(out.contains("[ref link][r]"), "{out}");
    assert!(out.contains("[r]: https://example.org \"Title\""), "{out}");
}

#[test]
fn a_list_starting_at_three_stays_raw_so_its_numbers_survive() {
    let out = write(&read(FOREIGN[1]));
    assert!(out.contains("3. three\n4. four"), "{out}");
}

#[test]
fn pandoc_fenced_divs_keep_their_lines() {
    for src in [
        // Content inside, a class instead of attributes, colons after the attributes.
        "::: warning\nTwo lines\nof text.\n\n- and a list\n:::\n",
        "::::: {.note #n1} :::::\nOuter\n\n::: inner\nInner\n:::\n:::::\n",
        // A closing fence right after the text, then more text.
        "Before.\n\n::: {#refs}\n:::\n\nAfter.\n",
    ] {
        let once = write(&read(src));
        assert_eq!(once, src, "{src:?}");
    }
    let doc = read("::: {#refs}\n:::\n");
    assert_eq!(doc.blocks().len(), 1);
    assert_eq!(doc.blocks()[0].kind, BlockKind::Raw);
}

#[test]
fn colons_that_are_not_a_fenced_div_are_read_as_usual() {
    // Unclosed: an ordinary paragraph. In a code block: code.
    let doc = read("::: not closed\n\nText.\n");
    assert_eq!(doc.blocks()[0].kind, BlockKind::Paragraph);
    let src = "```\n::: inside code\n:::\n```\n\nText.\n";
    let doc = read(src);
    assert_eq!(doc.blocks().len(), 2);
    assert_eq!(write(&doc), src);
}

/// Canonical files for the blocks of M2 and M3, one per case.
const BLOCKS: &[&str] = &[
    // Callouts: other kinds, folded, empty, nested, with every sort of content.
    "> [!warning]- Attention à *ça*\n> Texte.\n>\n> - un\n>   - deux\n>\n> ```sh\n> ls\n>\n> cd\n> ```\n>\n> > [!tip]+\n> > Dedans.\n\nAprès.\n",
    "> [!abstract]\n\n> Une citation, pas le contenu.\n",
    "> [!note]\n> ---\n>\n> | a | b |\n> |---|---|\n> | 1 | 2 |\n>\n> : Légende {#tbl:x}\n",
    // Footnotes: several paragraphs and blocks, a label in words, a note in a callout.
    "Texte[^1] et[^long-note].\n\n[^1]: Premier paragraphe.\n\n    Second, avec `code`.\n\n    - liste\n\n[^long-note]: Autre.\n",
    "> [!note]\n> Voir[^1].\n\n[^1]: Une note.\n",
    // A note nothing refers to, and one defined twice: both stay.
    "Rien.\n\n[^seule]: Jamais citée.\n",
    "Texte[^1].\n\n[^1]: Une.\n\n[^1]: Deux fois.\n",
    // Display math: on one line, on several, with lines that look like lists or headings.
    "$$ g_s = g_0 + m \\frac{A \\cdot h}{c_s} $$ {#eq:model}\n",
    "$$\na\n- b\n= c \\\\\n# d\n$$\n\nSuite.\n",
    // Tables: alignment, empty cells, pipes, marks, math, line breaks; text that looks like a caption.
    "| a |\n|---|\n| b |\n\n: En $\\mu$g \\{#x}\n",
    "| a |\n|---|\n| b |\n\n: En $\\mu$g {#tbl:mu}\n",
    "| Plot | Irrigation | Yield (t/ha) |\n|------|:----------:|-------------:|\n| A    | yes        | 8.2          |\n| B    | no         | 6.9          |\n\n: Yield per plot {#tbl:yield}\n",
    "| a \\| b | **c**      | `d\\|e`    |\n|--------|:-----------|----------|\n|        | $x_1$[^1]  | un<br>deux |\n\n[^1]: n\n",
    "| a |\n|---|\n| 1 |\n\n\\: pas une légende\n",
    "| [[Note\\|alias]] | b |\n|-----------------|---|\n| 1               | 2 |\n",
    // Merged cells: a header on two rows, line breaks beside lines that go through, pipes, wide characters.
    "+------+-------------+\n| Plot | Yield       |\n|      +------+------+\n|      | 2025 | 2026 |\n+:=====+=====:+:====:+\n| A é  | 8.2  | 9\\   |\n|      |      | b    |\n+------+------+------+\n| **all** of  | c    |\n+-------------+------+\n\n: Yield {#tbl:y}\n",
    "+----+----+\n| 日 | b  |\n+====+====+\n| a\\ | 1  |\n| b\\ +----+\n| c  | 2  |\n+----+----+\n| [[N|n]] |\n+---------+\n\nSuite.\n",
    "> [!note]\n> +---+---+\n> | a | b |\n> +===+===+\n> | c     |\n> +-------+\n",
    // Code: no language, tildes for an info string with a backtick, a long fence.
    "```\n\nligne\n\n```\n\n````md\n```\nx\n```\n````\n",
    // Pictures: formatted caption, spaces in the path, none.
    "![Une *belle* image](<a b.png>)\n\n![](attachments/x.png){width=50% align=center}\n",
    // Inline elements stay as written.
    "Voir @fig:gs, [[Note#Titre|ici]] et $a$$b$ [^1][^2].\n\n[^1]: a\n\n[^2]: b\n",
    // A quote whose text looks like a callout.
    "> \\[!note] cité\n",
];

#[test]
fn canonical_blocks_round_trip_byte_for_byte() {
    for src in BLOCKS {
        // The table with a line break is padded by the writer: compare from the second save on.
        let once = write(&read(src));
        if src.contains("<br>") {
            assert_eq!(write(&read(&once)), once);
            assert!(
                once.contains("un<br>deux") && once.contains("`d\\|e`"),
                "{once}"
            );
        } else {
            assert_eq!(&once, src);
        }
    }
}

#[test]
fn the_new_blocks_are_not_raw() {
    for src in BLOCKS {
        for b in read(src).blocks() {
            let twice = b.text.starts_with("[^1]: Deux fois");
            assert!(b.kind != BlockKind::Raw || twice, "{:?} in {src:?}", b.text);
        }
    }
}

#[test]
fn a_table_row_with_too_many_cells_stays_raw() {
    let src = "| a | b |\n|---|---|\n| 1 | 2 | 3 |\n";
    assert_eq!(write(&read(src)), src);
}

/// Grid tables other programs write. Those the editor has no form for stay as they are, caption included.
#[test]
fn grid_tables_are_read_or_kept_never_flattened() {
    let kept = [
        "+---+---+\n| a | b |\n+---+---+\n\n: No header {#tbl:n}\n",
        "+---+---+\n| a | b |\n+---+---+\n| c | d |\n+===+===+\n| 1 | 2 |\n+---+---+\n",
        "+-----+---+\n| a   | b |\n+=====+===+\n| - x | 1 |\n| - y |   |\n+-----+---+\n",
        "+---+---+\n| a | b |\n+===+===+\n| p | 1 |\n|   |   |\n| q |   |\n+---+---+\n",
        "+---+---+\n| a | b |\n+===+===+\n| 1 | 2 |\n+===+===+\n| f | g |\n+===+===+\n",
        "+---+---+\n| a | b |\n+===+===+\n| crooked | 2 |\n+---+---+\n",
        "> +---+---+\n> | a | b |\n> +===+===+\n> | 1 | 2 |\n> +---+---+\n",
        "- +---+---+\n  | a | b |\n  +===+===+\n  | 1 | 2 |\n  +---+---+\n",
    ];
    for src in kept {
        assert_eq!(write(&read(src)), src);
    }
    // One with nothing a GFM table can't hold becomes one; wrapped text is on one line.
    let simple = "+------+----+\n| a    | b  |\n+:=====+===:+\n| some | 2  |\n| text | \\| |\n+------+----+\n\n: Cap\n";
    let gfm = "| a         | b    |\n|:----------|-----:|\n| some text | 2 \\| |\n\n: Cap\n";
    assert_eq!(write(&read(simple)), gfm);
    // Counted in characters instead of columns.
    let doc = read("+----+---+\n| 日本 | b |\n+====+===+\n| c      |\n+--------+\n");
    assert!(matches!(&doc.blocks()[0].kind, BlockKind::Table(t) if t.merged.len() == 1));
}

/// Lines that open, close and interrupt blocks, to put together at random.
const LINES: &[&str] = &[
    "",
    "",
    "",
    "alpha beta",
    "gamma[^1]",
    "    indented",
    "- item",
    "  - nested",
    "1. one",
    "> quoted",
    "> [!note]- Title",
    "> - listed",
    "> > deeper",
    "[^1]: definition",
    "[^2]: orphan",
    "    continued",
    "$$",
    "$$ tex $$ {#eq:e}",
    "```rust",
    "```",
    "| h | i |",
    "|---|:-:|",
    "| c | d |",
    "+---+---+",
    "+===+===+",
    "+---+---+\n| a | b |\n+===+===+\n| c     |\n+-------+",
    ": caption {#tbl:t}",
    "![cap](p.png){#fig:f width=3cm}",
    "::: note",
    ":::",
    "---",
    "===",
    "# heading {#sec:s}",
    "<div>html",
    "</div>",
    "<!-- comment",
    "<!-- remark -->",
    "<!-- before --> some *words*",
    "- <!-- first --> in an item",
    "> <!-- quoted -->",
    "words <!-- inside --> more",
    "[r]: https://example.org",
    "*open **marks",
    "$a$ and $b",
    "a <b>open tag",
    "closed</i> and <u></u>",
    "- > [^3]: in a quote in an item",
    "> [^4]: in a quote",
    "  [^5]: in an item",
    "H~2~O and ~~struck~~",
];

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(4000))]
    /// Whatever the file, no word is lost or repeated, and the second save changes nothing.
    #[test]
    fn no_word_is_lost_from_any_file(lines in proptest::collection::vec(0..LINES.len(), 1..14)) {
        let src: String = lines.iter().map(|i| format!("{}\n", LINES[*i])).collect();
        let once = write(&read(&src));
        let words = |s: &str| {
            let mut w: Vec<String> = s
                .split(|c: char| !c.is_alphanumeric())
                // List numbers are written again from 1.
                .filter(|w| w.chars().any(char::is_alphabetic))
                .map(str::to_owned)
                .collect();
            w.sort();
            w
        };
        proptest::prop_assert_eq!(words(&src), words(&once), "from:\n{}\nto:\n{}", src, once);
        let twice = write(&read(&once));
        proptest::prop_assert_eq!(&once, &twice, "from:\n{}", src);
    }
}

/// Source an edit cut (a formula emptied, half a wiki link) in a cell or a caption.
#[test]
fn source_that_is_not_whole_is_written_the_same_at_the_next_save() {
    let raw = |text: &str, part: &str| {
        let start = text.chars().count() - part.chars().count();
        vec![Span::new(start, start + part.chars().count(), Mark::Raw)]
    };
    for (text, part) in [
        ("Rename$$", "$$"),
        ("*llet manual]]", "llet manual]]"),
        ("x[^1", "[^1"),
        ("a $\u{2028}$", "$\u{2028}$"),
        ("a $x\u{2028}y$", "$x\u{2028}y$"),
    ] {
        let kinds = [
            (format!("{text}\tb\n\t"), BlockKind::Table(Table::default())),
            (
                text.replace('\u{2028}', " "),
                BlockKind::Image {
                    url: "a.png".into(),
                    attrs: Default::default(),
                },
            ),
        ];
        for (whole, kind) in kinds {
            let block = NewBlock::new(kind, whole).spans(raw(text, part));
            let md = write_blocks(None, &[block]);
            let back = read(&md);
            assert_eq!(write(&back), md);
            let letters = |s: &str| {
                s.chars()
                    .filter(|c| c.is_alphanumeric())
                    .collect::<String>()
            };
            let shown = letters(&back.blocks()[0].text);
            assert!(shown.starts_with(&letters(text)), "{md}");
            assert!(!shown.contains("br"), "{md}");
        }
    }
}

#[test]
fn a_comment_is_part_of_the_text_wherever_it_is() {
    let one = |md: &str| {
        let doc = read(md);
        let kinds: Vec<_> = doc.blocks().iter().map(|b| b.kind.clone()).collect();
        (kinds, doc.first().text.clone())
    };
    for (md, kind, text) in [
        (
            "Un <!-- a --> deux.\n",
            BlockKind::Paragraph,
            "Un <!-- a --> deux.",
        ),
        ("<!-- a -->\n", BlockKind::Paragraph, "<!-- a -->"),
        (
            "<!-- a -->\nUn **deux**\\\ntrois.\n",
            BlockKind::Paragraph,
            "<!-- a --> Un deux\ntrois.",
        ),
        ("<!-- a -->un\n", BlockKind::Paragraph, "<!-- a -->un"),
        // What would be a list on a line of its own.
        ("<!-- a --> - un\n", BlockKind::Paragraph, "<!-- a --> - un"),
        (
            "<!-- a --> <!-- b -->\nUn.\n",
            BlockKind::Paragraph,
            "<!-- a --> <!-- b --> Un.",
        ),
        (
            "<!-- a\nb -->\nUn.\n",
            BlockKind::Paragraph,
            "<!-- a\nb --> Un.",
        ),
        ("> <!-- a -->\n> Un.\n", BlockKind::Quote, "<!-- a --> Un."),
        (
            "- <!-- a -->\n  Un.\n",
            BlockKind::ListItem {
                ordered: false,
                checked: None,
            },
            "<!-- a --> Un.",
        ),
        (
            "- [ ] <!-- a --> Un.\n",
            BlockKind::ListItem {
                ordered: false,
                checked: Some(false),
            },
            "<!-- a --> Un.",
        ),
    ] {
        assert_eq!(one(md), (vec![kind], text.to_owned()), "{md:?}");
        assert_eq!(write(&read(md)), md);
    }
    // On the same line in the file: the same text.
    assert_eq!(write(&read("<!-- a --> Un.\n")), "<!-- a -->\nUn.\n");
    // Beside another block, or with a blank line in it, it stays apart.
    for md in [
        "<!-- a -->\n\n![Vue](a.png)\n",
        "<!-- a -->\n\n- un\n",
        "<!-- a\n\nb -->\n",
        "<!-- a -->\n\n$$ x $$\n",
        "<!-- a -->\n\nUn.\n",
    ] {
        assert_eq!(write(&read(md)), md);
    }
    // Right above something that isn't the rest of its text, or left open.
    for md in [
        "<!-- a --> Un.\n===\n",
        "<!-- a --> Un.\n+---+---+\n| a | b |\n+===+===+\n| c     |\n+-------+\n",
        "- > [^3]: un\n<!-- a\n",
        "<!-- a -->\n=\n",
    ] {
        let once = write(&read(md));
        assert_eq!(write(&read(&once)), once, "{md:?}");
    }
    let picture = read("<!-- a -->\n![Vue](a.png)\n");
    assert!(matches!(picture.blocks()[1].kind, BlockKind::Image { .. }));
}
