use feuillet_proof::{Dictionary, LoadError, find, installed};

use super::{UTF8, write};

type Res = Result<(), Box<dyn std::error::Error>>;

#[test]
fn a_language_gets_the_nearest_dictionary_that_spells_the_same_way() -> Res {
    let dir = tempfile::tempdir()?;
    for name in ["fr", "fr_CA", "en_US", "pt_BR", "hu_HU", "sr", "hyph_de_DE"] {
        write(dir.path(), name, UTF8, &["mot"])?;
    }
    // A word list without its rules is no dictionary.
    std::fs::write(dir.path().join("it_IT.dic"), "1\nparola\n")?;
    let folders = [dir.path().to_path_buf()];
    let name = |tag: &str| find(&folders, tag).map(|f| f.name);
    let is = |tag: &str, want: Option<&str>| assert_eq!(name(tag).as_deref(), want, "{tag}");
    is("fr", Some("fr"));
    is("fr-CA", Some("fr_CA"));
    is("fr_BE", Some("fr"));
    is("FR-fr", Some("fr"));
    is("hu", Some("hu_HU"));
    is("en", Some("en_US"));
    // American rules would mark "colour" in a British text.
    is("en-GB", None);
    is("pt-PT", None);
    is("sr-Latn", None);
    for tag in ["de", "it", "", "zxx"] {
        is(tag, None);
    }
    Ok(())
}

#[test]
fn the_first_folder_wins_and_links_are_one_dictionary() -> Res {
    let (own, system) = (tempfile::tempdir()?, tempfile::tempdir()?);
    write(own.path(), "fr", UTF8, &["feuillet"])?;
    write(system.path(), "fr", UTF8, &["mot"])?;
    write(system.path(), "en_US", UTF8, &["word"])?;
    #[cfg(unix)]
    for ext in ["aff", "dic"] {
        let to = system.path().join(format!("en_PH.{ext}"));
        std::os::unix::fs::symlink(system.path().join(format!("en_US.{ext}")), to)?;
    }
    let folders = [own.path().to_path_buf(), system.path().to_path_buf()];
    let fr = find(&folders, "fr").ok_or("no fr")?;
    assert!(Dictionary::open(&fr)?.is_correct("feuillet"));
    assert_eq!(installed(&folders).len(), 2);
    Ok(())
}

#[test]
fn old_encodings_are_read_and_unknown_ones_refused() -> Res {
    let dir = tempfile::tempdir()?;
    let pair = |name: &str, aff: &[u8], dic: &[u8]| -> std::io::Result<()> {
        std::fs::write(dir.path().join(format!("{name}.aff")), aff)?;
        std::fs::write(dir.path().join(format!("{name}.dic")), dic)
    };
    pair("fr", b"SET ISO8859-1\n", b"1\n\xE9cole\n")?;
    // As hu_HU: UTF-8, with a Latin-1 name in a comment.
    pair("hu", b"# L\xE1szl\xF3\nSET UTF-8\n", "1\nház\n".as_bytes())?;
    pair("xx", b"SET KLINGON-1\n", b"1\nqa\n")?;
    let folders = [dir.path().to_path_buf()];
    let open = |tag: &str| Dictionary::open(&find(&folders, tag).ok_or(LoadError::TooLarge)?);
    assert!(open("fr")?.is_correct("école"));
    assert!(open("hu")?.is_correct("ház"));
    assert!(matches!(open("xx"), Err(LoadError::Encoding(_))));
    Ok(())
}

#[test]
fn elisions_compounds_and_ways_to_write_accents() -> Res {
    let dir = tempfile::tempdir()?;
    write(
        dir.path(),
        "fr",
        UTF8,
        &["école", "arbre", "maison", "Inria"],
    )?;
    let d = Dictionary::open(&find(&[dir.path().to_path_buf()], "fr").ok_or("no fr")?)?;
    for right in [
        "École",
        "e\u{301}cole",
        "l'école",
        "L’arbre",
        "l’Inria",
        "maison-école",
        "mai\u{AD}son",
    ] {
        assert!(d.is_correct(right), "{right:?}");
    }
    for wrong in ["ecole", "l’ecole", "l'maison", "maison-ecole", "inria"] {
        assert!(!d.is_correct(wrong), "{wrong:?}");
    }
    assert_eq!(d.suggest("ecole", 5), ["école"]);
    Ok(())
}
