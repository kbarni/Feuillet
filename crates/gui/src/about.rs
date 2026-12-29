//! Help: the manual, opened as a library from its copy in the data folder, and the window that says what this
//! program is.

use std::path::{Path, PathBuf};

use egui::{Align2, Context, Id, RichText, Vec2};
use feuillet_store::manual;

use crate::app::App;
use crate::i18n::tr;
use crate::update::Updates;

const PROJECT: &str = "https://github.com/kbarni/Feuillet";
const ICON: &[u8] = include_bytes!("../assets/icon-128.png");
const ICON_SIZE: f32 = 64.0;

/// The window about the program.
#[derive(Default)]
pub struct About {
    open: bool,
    /// The window was just opened: its button takes the keyboard.
    focus_pending: bool,
    icon: Option<egui::TextureHandle>,
}

impl std::fmt::Debug for About {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("About").field("open", &self.open).finish()
    }
}

impl About {
    pub fn open(&mut self) {
        self.open = true;
        self.focus_pending = true;
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    fn show(&mut self, ctx: &Context, updates: &mut Updates) {
        if self.icon.is_none()
            && let Ok(icon) = eframe::icon_data::from_png_bytes(ICON)
        {
            let size = [icon.width as usize, icon.height as usize];
            let image = egui::ColorImage::from_rgba_unmultiplied(size, &icon.rgba);
            self.icon = Some(ctx.load_texture("about", image, Default::default()));
        }
        let mut open = self.open;
        let mut done = false;
        egui::Window::new(tr("About Feuillet"))
            .id(Id::unique("feuillet-about"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                ui.set_width(320.0);
                ui.vertical_centered(|ui| {
                    ui.add_space(8.0);
                    if let Some(icon) = &self.icon {
                        ui.image((icon.id(), Vec2::splat(ICON_SIZE)));
                    }
                    ui.heading("Feuillet");
                    ui.label(format!("{} {}", tr("Version"), env!("CARGO_PKG_VERSION")));
                    ui.add_space(8.0);
                    updates.show(ui);
                    ui.add_space(8.0);
                    ui.label(tr(
                        "A word processor that keeps your documents as Markdown files.",
                    ));
                    ui.add_space(8.0);
                    let licence = tr(
                        "Free software, under the GNU General Public License, version 3 or later.",
                    );
                    ui.label(RichText::new(licence).small());
                    ui.add_space(8.0);
                    ui.hyperlink_to(tr("The project's page"), PROJECT)
                        .on_hover_text(PROJECT);
                    ui.add_space(8.0);
                    let close = ui.button(tr("Close"));
                    if std::mem::take(&mut self.focus_pending) {
                        close.request_focus();
                    }
                    done = close.clicked();
                });
            });
        self.open = open && !done;
    }
}

impl App {
    pub(crate) fn show_about(&mut self, ctx: &Context) {
        if self.about.is_open() {
            self.about.show(ctx, &mut self.updates);
            if !self.about.is_open() {
                self.view.focus();
            }
        }
    }

    /// Copies the manual to `dir` when the user asks for it.
    pub fn set_manual(&mut self, dir: PathBuf) {
        self.manual = Some(dir);
    }

    /// Whether this is in the copy of the manual, which isn't remembered as the user's own folders are.
    pub(crate) fn is_manual(&self, path: &Path) -> bool {
        self.manual.as_ref().is_some_and(|m| path.starts_with(m))
    }

    pub(crate) fn open_manual(&mut self) {
        let Some(dir) = self.manual.clone() else {
            return;
        };
        match manual::install(&dir, self.history()) {
            Ok(start) => {
                self.open_library(&dir);
                // It stays on the user's folder when the open document can't be saved.
                if self.library_root().as_ref() == Some(&dir) && self.open(&start) {
                    self.set_notice(
                        tr("This is your copy of the manual, to read and to try things in. To go back to your folder, choose it in the palette (Ctrl+P).")
                            .to_owned(),
                    );
                }
            }
            Err(e) => self.set_notice(format!("{} {e}", tr("Can't open the manual:"))),
        }
    }
}
