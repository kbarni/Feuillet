use feuillet_core::BlockKind;
use feuillet_proof::words;

/// The words checked in a Markdown text.
fn checked(md: &str) -> Vec<String> {
    let doc = feuillet_md::read(md);
    let mut out = Vec::new();
    for b in doc.blocks() {
        let chars: Vec<char> = b.text.chars().collect();
        for w in words(b) {
            let at: String = chars[w.start..w.end].iter().collect();
            assert_eq!(at, w.text, "the range is the word's");
            out.push(w.text);
        }
    }
    out
}

#[test]
fn words_keep_their_apostrophes_and_hyphens_but_not_quotes_around() {
    assert_eq!(
        checked("« L’été, aujourd'hui », dit-il : 'peut-être' -- *très* bien."),
        [
            "L’été",
            "aujourd'hui",
            "dit-il",
            "peut-être",
            "très",
            "bien"
        ]
    );
    // A dead key that gives a combining accent.
    assert_eq!(checked("un e\u{301}te\u{301}"), ["un", "e\u{301}te\u{301}"]);
}

#[test]
fn a_word_cut_by_formatting_is_one_word() {
    assert_eq!(checked("un **mo**t"), ["un", "mot"]);
}

#[test]
fn what_is_not_prose_is_not_checked() {
    let md = "\
# Titre {#sec:ancre}

Voir `kode`, $\\alfa + betta$, @fig:grafe, [@smyth2020, p. 3], [[Autre notte]], ici[^nott] et \
https://exemple.org/pagge, a.b@exemple.org, www.exemple.org, fichier.txtt, ma_variabel, #etiquete, \
l'INRAE, B2B, 12e, x.

[^nott]: Le détail.

```rust
fn mainn() {}
```

$$ xx = yy $$

<div>brutt</div>
";
    let got = checked(md);
    assert_eq!(
        got,
        ["Titre", "Voir", "ici", "et", "l'INRAE", "Le", "détail"]
    );
}

#[test]
fn cells_of_a_table_are_separate() {
    let md = "| un | deux |\n|---|---|\n| trois | quatre |\n";
    let doc = feuillet_md::read(md);
    assert!(matches!(doc.first().kind, BlockKind::Table(_)));
    assert_eq!(checked(md), ["un", "deux", "trois", "quatre"]);
}
