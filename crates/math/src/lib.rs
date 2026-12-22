//! LaTeX math for Feuillet (design §2.2, §5.6): formulas are translated by our own code to typst math
//! markup ([`translate`]), which typst lays out, on screen ([`render`]) and in the PDF export.
//!
//! No font is bundled: formulas use an OpenType math font of the system. Without one, [`render`] says so
//! ([`RenderError::NoMathFont`]) rather than drawing something wrong.

pub mod complete;
mod fonts;
mod render;
mod symbols;
mod translate;

pub use fonts::{fonts, math_families};
pub use render::{Bitmap, RenderError, render};
pub use translate::{ErrorKind, MathError, Translated, is_safe, literal, translate};
