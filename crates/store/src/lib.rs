//! Feuillet's files, with no UI: the library folder, crash-safe saves, the open document's link to its
//! file (to notice changes made by other programs), the index of the library's links and text, and
//! preferences. Nothing here writes next to the
//! user's documents except the documents themselves (CLAUDE.md, rule 23).

pub mod file;
pub mod index;
pub mod library;
pub mod prefs;
pub mod save;

pub use file::{DiskState, OpenFile, ReadError, Saved};
pub use index::{Index, Indexer};
pub use library::{Entry, free_name, is_document, scan, suggested_root};
pub use prefs::Prefs;
pub use save::write_atomic;
