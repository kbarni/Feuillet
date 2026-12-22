//! LaTeX math for Feuillet (design §2.2, §5.6): formulas are translated by our own code to typst math
//! markup ([`translate`]), which typst lays out, on screen ([`render`]) and in the PDF export.
//!
//! Formulas are set in a math font that comes with the app, so they look the same everywhere.

pub mod complete;
mod fonts;
mod render;
mod symbols;
mod translate;

/// The character a command (without its backslash) stands for: `alpha` gives `α`.
pub fn symbol(command: &str) -> Option<char> {
    symbols::symbol(command).map(|(c, _)| c)
}

pub use fonts::{MATH_FONT, fonts};
pub use render::{Bitmap, RenderError, render};
pub use symbols::negated;
pub use translate::{ErrorKind, MathError, Translated, is_safe, literal, translate};
