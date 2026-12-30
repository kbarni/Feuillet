//! Documents made from templates, and documents kept as templates.

use std::fs;
use std::io;
use std::path::Path;

use chrono::{NaiveDate, NaiveDateTime};
use feuillet_core::props::{self, Value};
use feuillet_store::templates::{create, fill, folder, keep, templates};

type Res = Result<(), Box<dyn std::error::Error>>;

fn now() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 12, 30)
        .and_then(|d| d.and_hms_opt(9, 5, 0))
        .unwrap_or_default()
}

fn library(files: &[(&str, &str)]) -> io::Result<tempfile::TempDir> {
    let dir = tempfile::tempdir()?;
    for (name, text) in files {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap_or(dir.path()))?;
        fs::write(path, text)?;
    }
    Ok(dir)
}

#[test]
fn a_document_from_a_template_is_a_filled_copy_and_never_replaces_one() -> Res {
    let model =
        "---\ntitle: {{title}}\ndate: {{date}}\n---\n\n# {{title}}\n\n{{time}}, {{who}}, {x}\n";
    let lib = library(&[("Templates/Réunion.md", model), ("Pris.md", "à moi\n")])?;
    let root = lib.path();
    let all = templates(root);
    assert_eq!(all.len(), 1);
    let made = create(root, &all[0].path, "Bilan", now())?;
    assert_eq!(
        fs::read_to_string(&made.path)?,
        "---\ntitle: Bilan\ndate: 2026-12-30\n---\n\n# Bilan\n\n09:05, {{who}}, {x}\n"
    );
    assert_eq!(fs::read_to_string(&all[0].path)?, model);

    let taken = create(root, &all[0].path, "Pris", now());
    assert!(taken.is_err_and(|e| e.kind() == io::ErrorKind::AlreadyExists));
    assert_eq!(fs::read_to_string(root.join("Pris.md"))?, "à moi\n");
    assert!(create(root, &all[0].path, "../dehors", now()).is_err());
    Ok(())
}

#[test]
fn any_title_reads_back_as_it_was_typed() {
    let model =
        "---\ntitle: {{title}}\nalias: 'le {{title}}'\ntags:\n  - {{title}}\n---\n\n# {{title}}\n";
    for title in [
        "Été",
        "Projet #3",
        "_brouillon_",
        "l'eau",
        "{{date}}",
        "1. Vigne",
        "- a",
        "[x](y)",
    ] {
        let doc = feuillet_md::read(&fill(model, title, now()));
        assert_eq!(doc.blocks().len(), 1, "{title}");
        assert_eq!(doc.blocks()[0].text, title);
        assert!(doc.blocks()[0].spans.is_empty(), "{title}");
        let values: Vec<Value> = props::properties(doc.front_matter.as_deref())
            .into_iter()
            .map(|p| p.value)
            .collect();
        let text = |t: &str| Value::Text(t.to_owned());
        let list = Value::List(vec![title.to_owned()]);
        assert_eq!(values, [text(title), text(&format!("le {title}")), list]);
    }
}

#[test]
fn pictures_and_files_of_a_copy_are_those_of_the_original() -> Res {
    let text = "---\nbibliography: refs.bib\n---\n\n![logo](attachments/logo.png)\n\n![[sceau.png]] [plan](plan.pdf) [web](https://example.org/)\n";
    let lib = library(&[
        ("Projets/Lettre.md", text),
        ("Projets/refs.bib", ""),
        ("Projets/plan.pdf", ""),
        ("Projets/attachments/logo.png", ""),
        ("Projets/attachments/sceau.png", ""),
    ])?;
    let root = lib.path();
    let kept = keep(root, &root.join("Projets/Lettre.md"), text.to_owned())?;
    assert!(!kept.links_left);
    assert_eq!(folder(root).as_deref(), kept.path.parent());
    let copy = fs::read_to_string(&kept.path)?;
    assert!(
        copy.contains("](../Projets/attachments/logo.png)"),
        "{copy}"
    );

    assert!(
        copy.contains("![[../Projets/attachments/sceau.png]]"),
        "{copy}"
    );

    let made = create(root, &kept.path, "Nouvelle", now())?;
    let copy = fs::read_to_string(&made.path)?;
    for part in [
        "bibliography: Projets/refs.bib",
        "](Projets/attachments/logo.png)",
        "](Projets/plan.pdf)",
        "](https://example.org/)",
    ] {
        assert!(copy.contains(part), "{part} isn't in {copy}");
    }
    Ok(())
}

#[test]
fn the_folder_is_found_in_every_language_and_a_kept_template_replaces_none() -> Res {
    let lib = library(&[("modèles/Lettres/Client.md", "a\n"), ("Client.md", "b\n")])?;
    let root = lib.path();
    let labels: Vec<String> = templates(root).into_iter().map(|t| t.label).collect();
    assert_eq!(labels, ["Lettres/Client"]);
    let from = root.join("Client.md");
    let first = keep(root, &from, "b\n".to_owned())?.path;
    let second = keep(root, &from, "c\n".to_owned())?.path;
    assert_ne!(first, second);
    assert_eq!(first.parent(), Some(Path::new(&root.join("modèles"))));
    assert_eq!(fs::read_to_string(first)?, "b\n");
    Ok(())
}
