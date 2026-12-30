//! Widget tests: drive the editor with the input events a window would send.

mod assistant;
mod blocks;
mod citations;
mod containers;
#[cfg(all(unix, not(target_os = "macos")))]
mod display;
mod editing;
mod files;
mod find;
mod formatting;
mod help;
mod history;
mod icon;
mod images;
mod interop;
mod links;
mod manage;
mod map;
mod math;
mod outline;
mod palette;
mod panels;
mod parts;
mod properties;
mod settings;
mod spelling;
mod tables;
mod writing;
mod zoom;

/// The height of the popup on screen.
fn popup_height(ctx: &egui::Context) -> Option<f32> {
    ctx.memory(|m| {
        let popup = m
            .areas()
            .visible_layer_ids()
            .into_iter()
            .find(|l| l.order == egui::Order::Foreground)?;
        m.area_rect(popup.id).map(|r| r.height())
    })
}
