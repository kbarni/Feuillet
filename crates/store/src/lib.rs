//! Feuillet's files, with no UI: the library folder, crash-safe saves, the open document's link to its
//! file (to notice changes made by other programs) and its autosave ([`session`]), earlier versions of documents, the index of the
//! library's links and text, preferences, the words written today, and the user's own words for the spell checker. Nothing here writes next to the user's documents except the
//! documents themselves and their attachments (CLAUDE.md, rule 23).

pub mod attachments;
pub mod book;
pub mod daily;
pub mod file;
pub mod history;
pub mod index;
pub mod library;
pub mod manual;
pub mod moves;
pub mod prefs;
pub mod print;
pub mod relink;
pub mod save;
pub mod session;
pub mod templates;
pub mod trash;
pub mod ui_state;
pub mod words;

pub use attachments::{attach_bytes, attach_file, is_picture};
pub use daily::Daily;
pub use file::{DiskState, OpenFile, ReadError, Saved};
pub use history::{History, Version};
pub use index::{Index, Indexer};
pub use library::{Entry, free_name, is_document, is_valid_name, rename, scan, suggested_root};
pub use moves::{To, moved_path, relocate};
pub use prefs::{Prefs, Theme, Zoom};
pub use save::write_atomic;
pub use session::Session;
pub use trash::move_to_trash;
pub use ui_state::UiState;
