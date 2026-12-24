//! The window that asks where to move a document or a folder: the library's folders, and one to make when no
//! folder has the name typed. Arrows move, Enter chooses, Escape closes.

use std::path::{Path, PathBuf};

use egui::{Align2, Area, EventFilter, Frame, Key, Order, RichText, Ui, vec2};
use feuillet_store::library::{Destination, destinations, folders};

use crate::app::App;
use crate::i18n::tr;
use crate::palette::folder_name;

#[derive(Debug)]
pub(crate) struct Mover {
    moving: PathBuf,
    root: PathBuf,
    folders: Vec<PathBuf>,
    typed: String,
    selected: usize,
    error: Option<String>,
    focus: bool,
}

enum Choice {
    Close,
    Folder(PathBuf),
}

impl App {
    /// Asks for the folder to move a document or a folder to.
    pub(crate) fn ask_place(&mut self, path: &Path) {
        let root = self.library_root().filter(|r| path.starts_with(r));
        let Some(root) = root else {
            let why = tr("Only what is in the library folder can be moved.");
            self.set_notice(why.to_owned());
            return;
        };
        self.mover = Some(Mover {
            moving: path.to_path_buf(),
            folders: folders(&root),
            root,
            typed: String::new(),
            selected: 0,
            error: None,
            focus: true,
        });
    }

    pub(crate) fn show_mover(&mut self, ui: &Ui) {
        let Some(mut mover) = self.mover.take() else {
            return;
        };
        match mover.show(ui) {
            None => self.mover = Some(mover),
            Some(Choice::Close) => self.view.focus(),
            Some(Choice::Folder(dir)) => match self.move_to(&mover.moving, &dir) {
                // A question or a message takes the focus.
                Ok(_) if self.relink.is_none() && !self.has_notice() => self.view.focus(),
                Ok(_) => {}
                Err(e) => {
                    mover.error = Some(e);
                    mover.focus = true;
                    self.mover = Some(mover);
                }
            },
        }
    }
}

impl Mover {
    fn show(&mut self, ui: &Ui) -> Option<Choice> {
        let found = destinations(&self.root, &self.folders, &self.moving, &self.typed);
        self.selected = self.selected.min(found.len().saturating_sub(1));
        // The key or the click that opened the window is not for it.
        let fresh = std::mem::take(&mut self.focus);
        let pressed = |key| !fresh && ui.input(|i| i.key_pressed(key));
        let (down, up) = (pressed(Key::ArrowDown), pressed(Key::ArrowUp));
        let n = found.len();
        if n > 0 && down != up {
            self.selected = (self.selected + if down { 1 } else { n - 1 }) % n;
        }
        let mut choice = None;
        let name = |d: &Destination| {
            if d.new {
                format!("{} “{}”", tr("New folder"), d.label)
            } else {
                d.label.clone()
            }
        };
        let area = Area::new(egui::Id::unique("feuillet-mover"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_TOP, vec2(0.0, 60.0))
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(420.0);
                    let title = format!("{} “{}” {}", tr("Move"), shown(&self.moving), tr("to"));
                    let label = ui.label(RichText::new(title).strong());
                    let field = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.typed)
                                .hint_text(tr("Type a folder's name, or a new one"))
                                .desired_width(f32::INFINITY)
                                .return_key(None)
                                .event_filter(EventFilter {
                                    tab: false,
                                    horizontal_arrows: true,
                                    vertical_arrows: true,
                                    escape: true,
                                }),
                        )
                        .labelled_by(label.id);
                    if fresh {
                        field.request_focus();
                    }
                    if field.changed() {
                        self.selected = 0;
                        self.error = None;
                    }
                    if let Some(e) = &self.error {
                        ui.colored_label(ui.visuals().error_fg_color, e);
                    }
                    ui.separator();
                    if found.is_empty() {
                        let none = if self.typed.trim().is_empty() {
                            tr("There is no other folder yet: type a name to make one.")
                        } else {
                            tr("No folder can have this name.")
                        };
                        ui.label(RichText::new(none).weak());
                    }
                    egui::ScrollArea::vertical()
                        .max_height(360.0)
                        .show(ui, |ui| {
                            for (i, d) in found.iter().enumerate() {
                                let r = ui.selectable_label(i == self.selected, name(d));
                                if i == self.selected && (down || up) {
                                    r.scroll_to_me(None);
                                }
                                if r.clicked() {
                                    choice = Some(Choice::Folder(d.path.clone()));
                                }
                            }
                        });
                });
            });
        if choice.is_some() {
            return choice;
        }
        if pressed(Key::Enter) {
            let d = found.get(self.selected);
            return d.map(|d| Choice::Folder(d.path.clone()));
        }
        let left = !fresh && area.response.clicked_elsewhere();
        (pressed(Key::Escape) || left).then_some(Choice::Close)
    }
}

fn shown(path: &Path) -> String {
    if path.is_dir() {
        return folder_name(path);
    }
    let name = path.file_stem().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}
