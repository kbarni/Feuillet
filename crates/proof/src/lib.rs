//! Spelling: the Hunspell dictionaries installed on the computer ([`dictionary`]), the words of a block
//! worth checking ([`words`]), and a [`Checker`] that looks them up in the background. Nothing is
//! downloaded, and nothing here writes a file: the user's own words are kept by the caller.

pub mod checker;
pub mod dictionary;
pub mod words;

pub use checker::{Checker, Mistakes, Status, Suggestions};
pub use dictionary::{
    Dictionary, Files, LoadError, find, installed, system_folders, system_language,
};
pub use words::{Word, words};
