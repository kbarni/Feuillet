//! Which addresses are accepted.

use feuillet_ai::{Address, BadAddress, Key, KeyStore, Server};

#[test]
fn addresses_that_could_hold_a_secret_are_refused() {
    for ok in [
        "https://api.example.org/v1",
        "http://localhost:11434",
        "http://127.0.0.1:8080/v1/",
        "http://[::1]:8080",
        "http://192.168.1.10:11434",
        "http://ollama.example.org/v1",
    ] {
        assert!(Address::parse(ok).is_ok(), "{ok}");
    }
    for (bad, why) in [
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

#[test]
fn the_user_is_warned_when_the_text_travels_unencrypted() -> Result<(), Box<dyn std::error::Error>>
{
    let address = |text: &str| Address::parse(text).map_err(|e| e.message());
    for (text, warned) in [
        ("http://192.168.1.10:11434", true),
        // Not this computer, whatever the names look like.
        ("http://localhost.example.org", true),
        ("http://127.0.0.1.example.org", true),
        ("http://localhost:11434", false),
        ("http://127.0.0.1:8080", false),
        ("https://192.168.1.10", false),
    ] {
        assert_eq!(address(text)?.warning().is_some(), warned, "{text}");
    }
    // A key kept for the encrypted address is not sent to the other one.
    let (https, http) = (
        address("https://example.org")?,
        address("http://example.org")?,
    );
    assert_ne!(https.origin(), http.origin());
    Ok(())
}
