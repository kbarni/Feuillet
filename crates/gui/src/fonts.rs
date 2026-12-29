//! The fonts of the window. Feuillet's own (`assets/fonts`): Inter for the interface, Source Serif 4 for the
//! page. Or, if the user prefers, the system's sans-serif for both. Code is in the system's monospace font.
//! The system's font and egui's stay as fallbacks, for the characters the others lack; when the system has no
//! italic face, italics are slanted by egui.

use std::sync::Arc;

use egui::epaint::text::VariationCoords;
use egui::{Context, FontData, FontDefinitions, FontFamily};
use fontique::{
    Attributes, Collection, CollectionOptions, FontStyle, FontWeight, FontWidth, GenericFamily,
    QueryFont, QueryStatus, SourceCache,
};

pub const REGULAR: &str = "feuillet-regular";
pub const BOLD: &str = "feuillet-bold";
pub const ITALIC: &str = "feuillet-italic";
pub const BOLD_ITALIC: &str = "feuillet-bold-italic";
pub const MONO: &str = "feuillet-mono";

/// The interface's own font, when it isn't the system's.
const INTERFACE: &str = "feuillet-interface";
/// The system's sans-serif, behind Feuillet's own fonts.
const SYSTEM: &str = "feuillet-system";

const INTER: &[u8] = include_bytes!("../assets/fonts/Inter.ttf");
const SERIF: &[u8] = include_bytes!("../assets/fonts/SourceSerif4.ttf");
const SERIF_ITALIC: &[u8] = include_bytes!("../assets/fonts/SourceSerif4-Italic.ttf");

/// Source Serif has small letters for its size: this makes the page as large as in the system's font.
const SERIF_SCALE: f32 = 1.09;
/// A little lighter than bold (700), which is heavy in titles.
const SERIF_BOLD: f32 = 680.0;

/// Which faces the page has, so text formats know whether to use them or let egui fake them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Faces {
    pub bold: bool,
    pub italic: bool,
    pub bold_italic: bool,
    /// The system's fonts, not Feuillet's own. Text laid out in the other ones is laid out again.
    pub system: bool,
}

/// Loads the fonts into egui, at startup and when the user changes them: Feuillet's own, or the system's.
pub fn install(ctx: &Context, system: bool) -> Faces {
    let mut defs = FontDefinitions::default();
    let mut fallbacks = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut collection = Collection::new(CollectionOptions {
        shared: false,
        system_fonts: true,
    });
    let mut cache = SourceCache::default();
    let mut load = |name: &str, generic, weight, style| {
        let font = find(&mut collection, &mut cache, generic, weight, style)?;
        // A face that would need slanting isn't a real italic: leave italics to egui.
        if style == FontStyle::Italic && font.synthesis.skew().is_some() {
            return None;
        }
        let mut data = FontData::from_owned(font.blob.as_ref().to_vec());
        data.index = font.index;
        data.tweak.coords = VariationCoords::new(
            font.synthesis
                .variation_settings()
                .iter()
                .map(|(tag, value)| (tag.to_be_bytes(), *value)),
        );
        defs.font_data.insert(name.to_owned(), Arc::new(data));
        Some(())
    };
    let (sans, normal, bold) = (
        GenericFamily::SansSerif,
        FontWeight::NORMAL,
        FontWeight::BOLD,
    );
    let (upright, italic) = (FontStyle::Normal, FontStyle::Italic);
    let mono = load(MONO, GenericFamily::Monospace, normal, upright).is_some();
    let has_system = load(SYSTEM, sans, normal, upright).is_some();
    let faces = if system {
        Faces {
            bold: load(BOLD, sans, bold, upright).is_some(),
            italic: load(ITALIC, sans, normal, italic).is_some(),
            bold_italic: load(BOLD_ITALIC, sans, bold, italic).is_some(),
            system,
        }
    } else {
        Faces {
            bold: true,
            italic: true,
            bold_italic: true,
            system,
        }
    };
    if !system {
        for (name, bytes, weight, scale) in [
            (INTERFACE, INTER, 400.0, 1.0),
            (REGULAR, SERIF, 400.0, SERIF_SCALE),
            (BOLD, SERIF, SERIF_BOLD, SERIF_SCALE),
            (ITALIC, SERIF_ITALIC, 400.0, SERIF_SCALE),
            (BOLD_ITALIC, SERIF_ITALIC, SERIF_BOLD, SERIF_SCALE),
        ] {
            let mut data = FontData::from_static(bytes);
            data.tweak.scale = scale;
            // The shapes made for text of this size.
            data.tweak.coords = VariationCoords::new([(*b"wght", weight), (*b"opsz", 16.0)]);
            defs.font_data.insert(name.to_owned(), Arc::new(data));
        }
    }
    if has_system {
        fallbacks.insert(0, SYSTEM.to_owned());
    }
    // Inter has signs that Source Serif lacks, such as ⇒, and perhaps the system's font too.
    if !system {
        fallbacks.insert(usize::from(has_system), INTERFACE.to_owned());
    }
    // Each family is its own face, if there is one, then the fallbacks: a name always resolves.
    for name in [INTERFACE, REGULAR, BOLD, ITALIC, BOLD_ITALIC] {
        let own = defs.font_data.contains_key(name).then(|| name.to_owned());
        let list = own
            .into_iter()
            .chain(fallbacks.iter().filter(|f| *f != name).cloned())
            .collect();
        let family = if name == INTERFACE {
            FontFamily::Proportional
        } else {
            FontFamily::Name(name.into())
        };
        defs.families.insert(family, list);
    }
    if mono && let Some(list) = defs.families.get_mut(&FontFamily::Monospace) {
        list.insert(0, MONO.to_owned());
    }
    ctx.set_fonts(defs);
    faces
}

fn find(
    collection: &mut Collection,
    cache: &mut SourceCache,
    generic: GenericFamily,
    weight: FontWeight,
    style: FontStyle,
) -> Option<QueryFont> {
    let mut query = collection.query(cache);
    query.set_families([generic]);
    query.set_attributes(Attributes::new(FontWidth::NORMAL, style, weight));
    let mut found = None;
    query.matches_with(|font| {
        found = Some(font.clone());
        QueryStatus::Stop
    });
    found
}
