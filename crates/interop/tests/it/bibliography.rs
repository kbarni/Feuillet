//! The bibliography while writing: what citations show is what the export writes, and its files are followed.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use feuillet_interop::bibliography::{Reader, Shown};

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

const BIB: &str = "@article{smith2020, author = {Smith, Anna and Martin, Paul and Durand, Claire}, \
                   title = {Stomatal conductance}, journal = {J}, year = {2020}}\n\
                   @book{doe2019, author = {Doe, John}, title = {Vines}, publisher = {P}, year = {2019}}\n";

struct Desk {
    reader: Reader,
    file: Arc<Mutex<Option<String>>>,
    now: f64,
}

impl Desk {
    fn new(bib: &str) -> Self {
        Self {
            reader: Reader::default(),
            file: Arc::new(Mutex::new(Some(bib.to_owned()))),
            now: 0.0,
        }
    }

    /// Updates until `done`, at most a few seconds.
    fn until(&mut self, md: &str, done: impl Fn(&Reader) -> bool) -> bool {
        let doc = feuillet_md::read(md);
        for _ in 0..500 {
            let file = Arc::clone(&self.file);
            let load = move || -> feuillet_interop::bibliography::Load {
                Box::new(move |name| {
                    let text = file.lock().ok()?.clone()?;
                    (name == "refs.bib").then(|| text.into_bytes())
                })
            };
            // Later than the last look, so the files are read again.
            self.now += 10.0;
            self.reader
                .update(&doc, Some(Path::new("a.md")), self.now, load, || ());
            if done(&self.reader) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }
}

fn md(front: &str) -> String {
    format!(
        "---\nbibliography: refs.bib\n{front}---\n\nVu [@smith2020, p. 4], @doe2019, [@nobody] et @ami.\n"
    )
}

#[test]
fn citations_show_what_the_export_writes() -> Res {
    let mut d = Desk::new(BIB);
    assert!(d.until(&md(""), |r| !r.current().works().is_empty()));
    let b = d.reader.current();
    let Some(Shown::Text(text)) = b.shown("[@smith2020, p. 4]") else {
        return Err("not shown".into());
    };
    let load = |name: &str| (name == "refs.bib").then(|| BIB.as_bytes().to_vec());
    let page = feuillet_interop::export(
        &feuillet_md::read(&md("")),
        feuillet_interop::Format::Html,
        &load,
    )?;
    let page = String::from_utf8(page.bytes)?.replace("&amp;", "&");
    assert!(
        text.contains("Smith") && page.contains(text.as_str()),
        "{text}"
    );
    assert_eq!(b.shown("[@nobody]"), Some(&Shown::Unknown));
    assert_eq!(b.shown("@ami"), None, "not a citation");
    let smith = b.works().iter().find(|w| w.key == "smith2020");
    let smith = smith.ok_or("no work")?;
    assert_eq!(
        (smith.authors.as_str(), smith.year),
        ("Smith, Martin & Durand", Some(2020))
    );
    Ok(())
}

#[test]
fn styles_with_notes_or_raised_numbers_are_raised() {
    for (style, has) in [("chicago-notes", "Smith et al. 2020"), ("nature", "1")] {
        let mut d = Desk::new(BIB);
        let text = md(&format!("csl: {style}\n"));
        assert!(d.until(&text, |r| !r.current().works().is_empty()));
        let shown = d.reader.current().shown("[@smith2020, p. 4]");
        let raised = matches!(shown, Some(Shown::Raised(t)) if t.contains(has));
        assert!(raised, "{style}: {shown:?}");
    }
}

#[test]
fn a_change_of_the_file_is_followed_and_a_missing_one_marks_nothing() {
    let mut d = Desk::new(BIB);
    assert!(d.until(&md(""), |r| r.current().works().len() == 2));
    if let Ok(mut f) = d.file.lock() {
        *f = Some(format!(
            "{BIB}@misc{{nobody, author = {{Personne, A.}}, title = {{Rien}}, year = 2001}}\n"
        ));
    }
    assert!(d.until(&md(""), |r| matches!(
        r.current().shown("[@nobody]"),
        Some(Shown::Text(_))
    )));
    if let Ok(mut f) = d.file.lock() {
        *f = None;
    }
    assert!(d.until(&md(""), |r| !r.current().problems.is_empty()));
    assert_eq!(d.reader.current().shown("[@nobody]"), None);
    // Without `bibliography:` there is nothing left of it.
    assert!(d.until("Vu [@nobody].\n", |r| r.current().problems.is_empty()));
}
