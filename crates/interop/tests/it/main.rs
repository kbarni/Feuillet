//! Import and export tests (one binary per crate).

mod bibliography;
mod book;
mod cite;
mod docx;
mod epub;
mod formats;
mod html;
mod images;
mod imports;
mod latex;
mod layouts;
mod math;
mod notes;
mod props;
mod refs;

/// An image loader for documents without images: every image is missing.
pub fn no_images(_: &str) -> Option<Vec<u8>> {
    None
}
