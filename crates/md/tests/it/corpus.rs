use feuillet_core::{BlockKind, Mark};
use feuillet_md::{read, write};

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
    let raws = kinds.iter().filter(|k| ***k == BlockKind::Raw).count();
    assert_eq!(
        raws, 5,
        "table, code block, footnote definition, callout and fenced div stay raw"
    );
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
        .find(|b| b.text.starts_with("!["))
        .map(|b| b.spans.clone())
        .unwrap_or_default();
    assert!(
        image.iter().any(|s| s.mark == Mark::Raw),
        "the image with attributes stays raw source"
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
