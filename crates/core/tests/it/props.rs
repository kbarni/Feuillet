//! Properties: what is set reads back the same, and nothing else in the front matter changes.

use feuillet_core::props::{self, Value};
use proptest::prelude::*;

const FM: &str = "---\n# garder ce commentaire\ntitle: Essai\nauthor:\n  name: X\ntags: [a, b]\nlist:\n- un\n- deux\n\n---\n\n";

fn text() -> impl Strategy<Value = String> {
    "[a-zé :#,'\"\\[\\]{}\\\\&*!|>@-]{0,12}"
}

fn value() -> impl Strategy<Value = Value> {
    prop_oneof![
        text().prop_map(Value::Text),
        proptest::collection::vec(text(), 0..4).prop_map(Value::List),
    ]
}

/// What reading back may differ in: surrounding spaces of text are not kept.
fn normal(v: &Value) -> Value {
    match v {
        Value::Text(t) => Value::Text(t.trim().to_owned()),
        Value::List(items) => Value::List(items.iter().map(|i| i.trim().to_owned()).collect()),
        Value::Complex => Value::Complex,
    }
}

proptest! {
    #[test]
    fn a_set_value_reads_back_and_the_rest_is_kept(
        key in prop_oneof![Just("title"), Just("tags"), Just("list"), Just("new key"), Just("date")],
        v in value(),
    ) {
        let before = props::properties(Some(FM));
        let out = props::set(Some(FM), key, &normal(&v)).map_err(|e| TestCaseError::fail(e.to_string()))?;
        let out = out.ok_or_else(|| TestCaseError::fail("front matter removed"))?;
        let after = props::properties(Some(&out));
        let got = after.iter().find(|p| p.key == key).map(|p| p.value.clone());
        prop_assert_eq!(got, Some(normal(&v)));
        let others = |ps: &[props::Property]| ps.iter().filter(|p| p.key != key).cloned().collect::<Vec<_>>();
        prop_assert_eq!(others(&after), others(&before));
        prop_assert!(out.contains("# garder ce commentaire\n"));
        prop_assert!(out.contains("author:\n  name: X\n"));
        // Removing a property that was new gives the original back.
        if before.iter().all(|p| p.key != key) {
            let back = props::remove(Some(&out), key).map_err(|e| TestCaseError::fail(e.to_string()))?;
            prop_assert_eq!(back.as_deref(), Some(FM));
        }
    }
}

#[test]
fn properties_without_front_matter_create_it_and_the_last_removal_drops_it()
-> Result<(), props::PropError> {
    let fm = props::set(None, "title", &Value::Text("Essai".into()))?;
    assert_eq!(fm.as_deref(), Some("---\ntitle: Essai\n---\n\n"));
    assert_eq!(props::remove(fm.as_deref(), "title")?, None);
    assert_eq!(
        props::set(None, "a:b", &Value::Text(String::new())),
        Err(props::PropError::BadKey)
    );
    assert_eq!(
        props::with_body(fm.as_deref(), "a: 1\n---\nb: 2"),
        Err(props::PropError::Delimiter)
    );
    Ok(())
}
