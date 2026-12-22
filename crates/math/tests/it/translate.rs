use feuillet_math::{ErrorKind, is_safe, translate};
use proptest::prelude::*;

/// The error for a formula and the source it points at.
fn fault(tex: &str) -> Option<(ErrorKind, String)> {
    let e = translate(tex).err()?;
    let at = tex
        .chars()
        .skip(e.range.start)
        .take(e.range.len())
        .collect();
    Some((e.kind, at))
}

#[test]
fn errors_name_the_problem_and_point_at_it() {
    let cases = [
        (
            "é + \\foo x",
            ErrorKind::UnknownCommand("\\foo".into()),
            "\\foo",
        ),
        (
            "\\frac{a}",
            ErrorKind::MissingArgument("\\frac".into()),
            "\\frac",
        ),
        ("x^", ErrorKind::MissingArgument("^".into()), "^"),
        ("a + {b", ErrorKind::UnclosedGroup, "{"),
        ("a } b", ErrorKind::UnexpectedClose, "}"),
        ("\\left( x", ErrorKind::UnmatchedLeft, "\\left"),
        ("x \\right)", ErrorKind::UnmatchedRight, "\\right"),
        ("x^a^b", ErrorKind::DoubleSuperscript, "^"),
        (
            "\\begin{cases} a",
            ErrorKind::UnclosedEnvironment("cases".into()),
            "\\begin{cases}",
        ),
        (
            "\\begin{foo} a \\end{foo}",
            ErrorKind::UnknownEnvironment("foo".into()),
            "\\begin{foo}",
        ),
        ("\\newcommand{\\a}{b}", ErrorKind::Macro, "\\newcommand"),
    ];
    for (tex, kind, at) in cases {
        assert_eq!(fault(tex), Some((kind, at.to_owned())), "{tex}");
    }
}

#[test]
fn text_from_the_document_never_becomes_code() {
    for tex in [
        "#read(\"/etc/passwd\")",
        "\\text{\"#read(\\\"x\\\")}",
        "\\operatorname{\"); #import \"x}",
        "\\text{a\\\\\"b}",
        "$ #panic() $",
        "\\begin{array}{l|#c} a \\end{array}",
        "\\hspace{1em); #read(\"x\"}",
        "read(x) import eval",
        "// comment /* */ @ref <label>",
    ] {
        if let Ok(t) = translate(tex) {
            assert!(is_safe(&t.markup), "{tex} gave {}", t.markup);
        }
    }
    for bad in [
        "#read(\"x\")",
        "eval(\"1\")",
        "$",
        "x",
        "\"a",
        "\\n",
        "#{1}",
        "[a]",
    ] {
        assert!(!is_safe(bad), "{bad}");
    }
}

#[test]
fn labels_and_tags_are_taken_out_of_the_formula() -> Result<(), feuillet_math::MathError> {
    let plain = translate("E = mc^2")?;
    let t = translate("E = mc^2 \\label{eq:e} \\tag{A} % une note")?;
    assert_eq!(t.markup, plain.markup);
    assert_eq!(
        (t.label.as_deref(), t.tag.as_deref()),
        (Some("eq:e"), Some("(A)"))
    );
    Ok(())
}

/// LaTeX-like input: real commands, broken ones and stray characters in any order.
fn soup() -> impl Strategy<Value = String> {
    let piece = prop_oneof![
        prop::sample::select(vec![
            "\\frac",
            "\\sqrt",
            "[",
            "]",
            "{",
            "}",
            "{",
            "}",
            "^",
            "_",
            "&",
            "\\\\",
            "'",
            "\\left",
            "\\right",
            "(",
            ")",
            ".",
            "|",
            "\\begin{cases}",
            "\\end{cases}",
            "\\begin{pmatrix}",
            "\\end{pmatrix}",
            "\\begin{array}{l|r}",
            "\\end{array}",
            "\\text{",
            "\\text{a $x$ b}",
            "\\alpha",
            "\\sum",
            "\\limits",
            "\\underbrace",
            "\\substack{",
            "\\displaystyle",
            "\\bf",
            "\\not",
            "\\big",
            "\\middle",
            "\\operatorname",
            "\\operatorname*{a b}",
            "\\hspace{1em}",
            "\\tag{1}",
            "\\label{x}",
            "%",
            "\n",
            "$",
            "#",
            "\"",
            "\\",
            "\\\"",
            "\\hat",
            "\\xrightarrow",
            "\\pmod",
            "~",
            ";",
            ",",
            ":",
            "é",
            "x",
            "1",
        ])
        .prop_map(str::to_owned),
        any::<char>().prop_map(String::from),
    ];
    prop::collection::vec(piece, 0..24).prop_map(|v| v.concat())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4000))]

    #[test]
    fn any_input_gives_safe_markup_or_an_error_inside_it(tex in prop_oneof![soup(), any::<String>()]) {
        match translate(&tex) {
            Ok(t) => prop_assert!(is_safe(&t.markup), "{}", t.markup),
            Err(e) => {
                let len = tex.chars().count();
                prop_assert!(e.range.start <= e.range.end && e.range.end <= len, "{e:?} in {len} chars");
            }
        }
    }
}

#[test]
fn deep_nesting_and_huge_formulas_are_refused_quickly() {
    let deep = [
        "{".repeat(5000),
        "\\frac{".repeat(1000),
        "\\left(".repeat(1000),
        "\\hat".repeat(1500),
        "\\sqrt[".repeat(1000),
        "\\bf ".repeat(1500),
        "\\begin{matrix}".repeat(500),
        "x^{".repeat(2000),
        "&".repeat(7000),
        "x".repeat(100_000),
    ];
    for tex in deep {
        let kind = translate(&tex).err().map(|e| e.kind);
        assert_eq!(kind, Some(ErrorKind::TooComplex), "{}…", &tex[..8]);
    }
}
