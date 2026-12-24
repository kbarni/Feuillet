//! Spelling: the Hunspell dictionaries installed on the computer ([`dictionary`]), the words of a block
//! worth checking ([`words`]), and a [`Checker`] that looks them up in the background. Grammar, in English
//! only, is [`Grammar`], with Harper's rules. [`Proof`] puts the two together for the front ends. Nothing is
//! downloaded, and nothing here writes a file: the user's own words are kept by the caller.

pub mod checker;
pub mod dictionary;
pub mod grammar;
mod proof;
pub mod words;

pub use checker::{Checker, Mistakes, Status, Suggestions};
pub use dictionary::{
    Dictionary, Files, LoadError, find, installed, system_folders, system_language,
};
pub use grammar::{Grammar, Remark, Remarks};
pub use proof::{Found, Proof};
pub use words::{Word, words};
