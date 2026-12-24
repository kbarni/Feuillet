//! Feuillet in the terminal: the same documents, library, commands and rules as the desktop app, drawn
//! with ratatui. `main.rs` owns the terminal; everything here works on key presses and a buffer of cells,
//! so tests need no terminal.

pub mod app;
mod assistant;
mod clipboard;
mod complete;
mod draw;
mod field;
mod files;
mod find;
pub mod keys;
mod layout;
mod links;
mod lists;
mod page;
mod panel;
mod pictures;
mod source;
mod spelling;
mod theme;

pub use clipboard::Clipboard;
pub use page::Page;
pub use spelling::Places;
