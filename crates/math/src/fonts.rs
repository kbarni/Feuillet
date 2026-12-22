//! The fonts formulas are set in: Libertinus Math, which comes with the app (`assets/`, SIL Open Font
//! License), and the system's fonts for the characters it lacks.

use std::sync::OnceLock;

use typst::foundations::Bytes;
use typst::text::Font;
use typst_kit::fonts::FontStore;

/// The family of the math font, for typst's `text(font: …)`.
pub const MATH_FONT: &str = "Libertinus Math";

const DATA: &[u8] = include_bytes!("../assets/LibertinusMath-Regular.otf");

fn add_own(store: &mut FontStore) {
    if let Some(font) = Font::new(Bytes::new(DATA), 0) {
        let info = font.info().clone();
        store.push((font, info));
    }
}

/// The math font alone: ready at once.
pub(crate) fn own() -> &'static FontStore {
    static FONTS: OnceLock<FontStore> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut store = FontStore::new();
        add_own(&mut store);
        store
    })
}

/// The math font and the system's fonts, found once per run. The first call reads every font file (a
/// fraction of a second): make it from a thread that may wait.
pub fn fonts() -> &'static FontStore {
    static FONTS: OnceLock<FontStore> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut store = FontStore::new();
        add_own(&mut store);
        store.extend(typst_kit::fonts::system());
        store
    })
}
