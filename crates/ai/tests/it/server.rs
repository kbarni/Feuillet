//! Which addresses are accepted.

use feuillet_ai::{Address, BadAddress, Key, KeyStore, Server};

#[test]
fn only_encrypted_addresses_or_this_computer() {
    for ok in [
        "https://api.example.org/v1",
        "http://localhost:11434",
        "http://127.0.0.1:8080/v1/",
        "http://[::1]:8080",
    ] {
        assert!(Address::parse(ok).is_ok(), "{ok}");
    }
    for (bad, why) in [
        ("http://api.example.org/v1", BadAddress::NotEncrypted),
        ("http://192.168.1.10:11434", BadAddress::NotEncrypted),
        ("http://localhost.example.org", BadAddress::NotEncrypted),
        ("http://127.0.0.1.example.org", BadAddress::NotEncrypted),
        ("https://me:secret@api.example.org", BadAddress::Credentials),
        ("https://api.example.org/v1?key=secret", BadAddress::Query),
        ("ftp://localhost", BadAddress::Unreadable),
        ("localhost:11434", BadAddress::Unreadable),
        ("", BadAddress::Unreadable),
    ] {
        assert_eq!(Address::parse(bad), Err(why), "{bad}");
    }
    assert!(
        Server::new("https://api.example.org", " ").is_none(),
        "no model"
    );
}

#[test]
fn a_key_belongs_to_one_server_and_is_never_shown() -> Result<(), String> {
    let address = |a| Address::parse(a).map_err(|e| format!("{e:?}"));
    let store = KeyStore::Memory(Default::default());
    let key = Key::new(" sk-secret \n").ok_or("a key")?;
    assert!(!format!("{key:?} {store:?}").contains("secret"));
    store.set(&address("https://api.example.org/v1")?, Some(&key))?;
    assert_eq!(
        store.get(&address("https://api.example.org/other")?)?,
        Some(key)
    );
    for other in ["https://example.org", "https://api.example.org:8443"] {
        assert_eq!(store.get(&address(other)?)?, None, "{other}");
    }
    assert!(Key::new("two\nlines").is_none());
    Ok(())
}
