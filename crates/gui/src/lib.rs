//! Feuillet's egui front end.

mod about;
pub mod app;
pub mod assistant;
pub mod backlinks;
pub mod commands;
#[cfg(all(unix, not(target_os = "macos")))]
pub mod display;
mod dragging;
pub mod editor;
pub mod files;
pub mod fonts;
mod goal;
pub mod history;
pub mod hits;
pub mod i18n;
pub mod interop;
pub mod links;
mod map;
mod mover;
pub mod outline;
pub mod palette;
pub mod panels;
mod popup;
pub mod properties;
pub mod sample;
pub mod search;
pub mod settings;
pub mod sidebar;
mod source;
pub mod spelling;
mod templates;
pub mod theme;
pub mod update;
pub mod web;
