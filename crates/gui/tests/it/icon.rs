//! The icon built into the binary is a valid, square PNG (a broken file would leave the window without one).

#[test]
fn the_embedded_icon_decodes_to_a_square_image() -> Result<(), Box<dyn std::error::Error>> {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/icon-256.png"))?;
    assert_eq!((icon.width, icon.height), (256, 256));
    assert_eq!(icon.rgba.len(), 256 * 256 * 4);
    Ok(())
}
