//! Pictures pasted into a document: encoded as PNG and saved into its `attachments/` folder, then
//! referenced at the caret.

use std::path::Path;

use egui::ColorImage;

use crate::app::App;
use crate::i18n::tr;

impl App {
    /// Saves the picture the editor was handed by a paste, if any, and inserts its reference.
    pub(crate) fn take_pasted_picture(&mut self, now: f64) {
        let Some(picture) = self.view.pasted_picture.take() else {
            return;
        };
        let Some(doc) = self.document_path() else {
            self.set_notice(
                tr("This document has no file, so a picture can't be pasted into it.").to_owned(),
            );
            return;
        };
        match save(&doc, &picture) {
            Ok(path) => self.view.insert_picture(&path, now),
            Err(e) => self.set_notice(format!("{} {e}", tr("Can't save the pasted picture:"))),
        }
    }
}

/// The picture as PNG in the document's attachments; the path to write in the document.
fn save(doc: &Path, picture: &ColorImage) -> Result<String, String> {
    let png = png_of(picture).map_err(|e| e.to_string())?;
    feuillet_store::attachments::save(doc, &png, "png").map_err(|e| e.to_string())
}

/// A picture as PNG bytes (RGBA, without egui's premultiplied alpha).
pub fn png_of(picture: &ColorImage) -> Result<Vec<u8>, png::EncodingError> {
    let [w, h] = picture.resolution();
    let too_big = || png::EncodingError::LimitsExceeded;
    let w = u32::try_from(w).map_err(|_| too_big())?;
    let h = u32::try_from(h).map_err(|_| too_big())?;
    let rgba: Vec<u8> = picture
        .pixels()
        .iter()
        .flat_map(|c| c.to_srgba_unmultiplied())
        .collect();
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&rgba)?;
    writer.finish()?;
    Ok(out)
}
