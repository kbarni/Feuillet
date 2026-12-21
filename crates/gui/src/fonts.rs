//! Fonts for the editor, from the system: the default sans-serif in regular, bold, italic and bold
//! italic, and the default monospace. No font files are bundled. egui's built-in fonts stay as fallbacks,
//! and when the system has no italic face, italics are slanted by egui.

use std::sync::Arc;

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

/// Which faces were found, so text formats know whether to use them or let egui fake them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Faces {
    pub bold: bool,
    pub italic: bool,
    pub bold_italic: bool,
}

/// Loads the system fonts into egui. Call once, at startup.
pub fn install(ctx: &Context) -> Faces {
    let mut defs = FontDefinitions::default();
    let fallbacks = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut collection = Collection::new(CollectionOptions {
        shared: false,
        system_fonts: true,
    });
    let mut cache = SourceCache::default();
    let mut faces = Faces::default();
    let wanted = [
        (
            REGULAR,
            GenericFamily::SansSerif,
            FontWeight::NORMAL,
            FontStyle::Normal,
        ),
        (
            BOLD,
            GenericFamily::SansSerif,
            FontWeight::BOLD,
            FontStyle::Normal,
        ),
        (
            ITALIC,
            GenericFamily::SansSerif,
            FontWeight::NORMAL,
            FontStyle::Italic,
        ),
        (
            BOLD_ITALIC,
            GenericFamily::SansSerif,
            FontWeight::BOLD,
            FontStyle::Italic,
        ),
        (
            MONO,
            GenericFamily::Monospace,
            FontWeight::NORMAL,
            FontStyle::Normal,
        ),
    ];
    for (name, generic, weight, style) in wanted {
        let Some(font) = find(&mut collection, &mut cache, generic, weight, style) else {
            continue;
        };
        // A face that would need slanting isn't a real italic: leave italics to egui.
        if style == FontStyle::Italic && font.synthesis.skew().is_some() {
            continue;
        }
        match name {
            BOLD => faces.bold = true,
            ITALIC => faces.italic = true,
            BOLD_ITALIC => faces.bold_italic = true,
            _ => {}
        }
        let mut data = FontData::from_owned(font.blob.as_ref().to_vec());
        data.index = font.index;
        data.tweak.coords = egui::epaint::text::VariationCoords::new(
            font.synthesis
                .variation_settings()
                .iter()
                .map(|(tag, value)| (tag.to_be_bytes(), *value)),
        );
        defs.font_data.insert(name.to_owned(), Arc::new(data));
        let mut family = vec![name.to_owned()];
        family.extend(fallbacks.iter().cloned());
        defs.families.insert(FontFamily::Name(name.into()), family);
    }
    // The editor's body text and the monospace family use the system faces first.
    for (family, name) in [
        (FontFamily::Proportional, REGULAR),
        (FontFamily::Monospace, MONO),
    ] {
        if defs.font_data.contains_key(name)
            && let Some(list) = defs.families.get_mut(&family)
        {
            list.insert(0, name.to_owned());
        }
    }
    // Families for faces that weren't found fall back to the regular text, so a name always resolves.
    for name in [BOLD, ITALIC, BOLD_ITALIC] {
        defs.families
            .entry(FontFamily::Name(name.into()))
            .or_insert_with(|| fallbacks.clone());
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
