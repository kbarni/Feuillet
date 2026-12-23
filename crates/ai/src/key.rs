//! The server's key: kept in the system's keyring, or given in an environment variable. It is never
//! written anywhere else, and never shown by `Debug`.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use crate::server::Address;

/// The environment variable that gives a key, instead of the keyring.
pub const VARIABLE: &str = "FEUILLET_API_KEY";

/// The name of Feuillet's entries in the keyring.
const SERVICE: &str = "Feuillet";

#[derive(Clone, PartialEq, Eq)]
pub struct Key(String);

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Key(…)")
    }
}

impl Key {
    /// `None` for blank text, or text a key can't hold (it goes in a header).
    pub fn new(text: &str) -> Option<Key> {
        let text = text.trim();
        (!text.is_empty() && text.chars().all(|c| c.is_ascii_graphic()))
            .then(|| Key(text.to_owned()))
    }

    pub fn from_environment() -> Option<Key> {
        Key::new(&std::env::var(VARIABLE).ok()?)
    }

    pub(crate) fn bearer(&self) -> String {
        format!("Bearer {}", self.0)
    }
}

/// Where keys are kept, one for each server: a key is never sent to another server than its own. Calls can
/// wait for the user to unlock the keyring, so make them on a thread of their own.
#[derive(Clone, Debug, Default)]
pub enum KeyStore {
    /// Nowhere: there are no keys and none can be kept.
    #[default]
    None,
    /// The system's keyring.
    System,
    /// In memory (tests).
    Memory(Arc<Mutex<BTreeMap<String, Key>>>),
}

impl KeyStore {
    pub fn get(&self, server: &Address) -> Result<Option<Key>, String> {
        match self {
            KeyStore::None => Ok(None),
            KeyStore::System => match entry(server)?.get_password() {
                Ok(k) => Ok(Key::new(&k)),
                Err(keyring::Error::NoEntry) => Ok(None),
                Err(e) => Err(e.to_string()),
            },
            KeyStore::Memory(m) => {
                let m = m.lock().unwrap_or_else(PoisonError::into_inner);
                Ok(m.get(&server.origin()).cloned())
            }
        }
    }

    /// Keeps the server's key; `None` deletes it.
    pub fn set(&self, server: &Address, key: Option<&Key>) -> Result<(), String> {
        match self {
            KeyStore::None => Err("no keyring".to_owned()),
            KeyStore::System => {
                let entry = entry(server)?;
                let done = match key {
                    Some(k) => entry.set_password(&k.0),
                    None => entry.delete_credential(),
                };
                match done {
                    Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                    Err(e) => Err(e.to_string()),
                }
            }
            KeyStore::Memory(m) => {
                let mut m = m.lock().unwrap_or_else(PoisonError::into_inner);
                match key {
                    Some(k) => m.insert(server.origin(), k.clone()),
                    None => m.remove(&server.origin()),
                };
                Ok(())
            }
        }
    }
}

fn entry(server: &Address) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, &server.origin()).map_err(|e| match e {
        keyring::Error::NoDefaultStore => "no keyring is running".to_owned(),
        e => e.to_string(),
    })
}
