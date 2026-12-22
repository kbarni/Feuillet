//! The system's fonts, found once per run (this reads every font file: a fraction of a second), shared by
//! the screen and the PDF export.

use std::sync::OnceLock;

use typst::text::FontFlags;
use typst_kit::fonts::FontStore;

/// Math fonts in order of preference; any other font with a MATH table comes after these.
const PREFERRED: &[&str] = &[
    "New Computer Modern Math",
    "Latin Modern Math",
    "STIX Two Math",
    "Libertinus Math",
    "TeX Gyre Pagella Math",
    "TeX Gyre Termes Math",
    "Cambria Math",
    "XITS Math",
    "Asana Math",
];

/// The system's fonts. The first call takes long; make it from a thread that may wait.
pub fn fonts() -> &'static FontStore {
    static FONTS: OnceLock<FontStore> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut store = FontStore::new();
        store.extend(typst_kit::fonts::system());
        store
    })
}

/// The families of the system that can set math, the preferred one first; empty when there is none.
pub fn math_families() -> &'static [String] {
    static FAMILIES: OnceLock<Vec<String>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        let book = fonts().book();
        let math = |i: usize| {
            book.info(i)
                .is_some_and(|i| i.flags.contains(FontFlags::MATH))
        };
        let mut found: Vec<String> = book
            .families()
            .filter_map(|(name, mut fonts)| fonts.any(math).then_some(name))
            .map(str::to_owned)
            .collect();
        found.sort_by_key(|f| {
            let rank = PREFERRED.iter().position(|p| p.eq_ignore_ascii_case(f));
            (rank.unwrap_or(PREFERRED.len()), f.clone())
        });
        found
    })
}
