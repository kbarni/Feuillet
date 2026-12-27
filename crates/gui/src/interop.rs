//! Export and import ("Export as Word document", "Import a document…"): the file dialogs, and the work behind them,
//! which tests call directly. Export writes only the file the user chose; import writes the new Markdown
//! document in the library (or next to the open document) under a name that isn't taken, then opens it.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

pub(crate) use feuillet_interop::losses_text;
use feuillet_interop::{Format, Pictures, Problem, problem_text};

use crate::app::App;
use crate::i18n::tr;

/// An export a thread is making.
#[derive(Debug)]
pub(crate) struct Export {
    path: PathBuf,
    result: Receiver<Result<Vec<Problem>, String>>,
}

impl App {
    /// Asks where to export the document, then writes it there.
    pub(crate) fn export_dialog(&mut self, format: Format) {
        if !self.has_doc() {
            return;
        }
        self.flush(0.0);
        let (title, kind) = match format {
            Format::Docx => (tr("Export as Word document"), tr("Word document")),
            Format::Pdf => (tr("Export as PDF"), tr("PDF document")),
            Format::Odt => (tr("Export as OpenDocument text"), tr("OpenDocument text")),
            Format::Html => (tr("Export as web page"), tr("Web page")),
            Format::Latex => (tr("Export as LaTeX"), tr("LaTeX document")),
            Format::Epub => (tr("Export as e-book"), tr("EPUB e-book")),
        };
        let current = self.document_path();
        let stem = current.as_deref().and_then(Path::file_stem).map_or_else(
            || tr("Document").to_owned(),
            |s| s.to_string_lossy().into_owned(),
        );
        let mut dialog = rfd::FileDialog::new()
            .set_title(title)
            .add_filter(kind, &[format.extension()])
            .set_file_name(format!("{stem}.{}", format.extension()));
        if let Some(dir) = current.as_deref().and_then(Path::parent) {
            dialog = dialog.set_directory(dir);
        }
        let Some(mut path) = dialog.save_file() else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension(format.extension());
        }
        self.export_to(&path, format);
    }

    /// Writes the document as it is now to `path` in `format`, with the pictures it shows (from its folder,
    /// the library, the web, and those the user asked to see). A thread does it, as servers may be slow and a
    /// PDF long to lay out; [`App::check_exports`] says how it went.
    pub fn export_to(&mut self, path: &Path, format: Format) {
        let dir = self
            .document_path()
            .and_then(|p| p.parent().map(Path::to_path_buf));
        let library = self.library_root();
        let pictures = &mut self.view.pictures;
        pictures.set_place(dir.as_deref(), library.as_deref());
        pictures.web.clone_from(&self.web);
        let pictures = pictures.for_export();
        let doc = self.view.editor.doc().clone();
        let to = path.to_path_buf();
        let (send, result) = channel();
        let started = std::thread::Builder::new()
            .name("export".to_owned())
            .spawn(move || {
                pictures.fetch_all(&doc);
                let load = |dest: &str| {
                    dir.as_deref()
                        .and_then(|d| feuillet_interop::load_from(d)(dest))
                        .or_else(|| pictures.load(dest))
                        // A bibliography or a citation style elsewhere in the library.
                        .or_else(|| {
                            let dest = dest.replace('%', "%25");
                            let library = library.as_deref();
                            let dir = dir.as_deref()?;
                            let file = feuillet_store::attachments::locate(dir, library, &dest)?;
                            std::fs::read(file).ok()
                        })
                };
                let result = feuillet_interop::export(&doc, format, &load)
                    .map_err(|e| e.to_string())
                    .and_then(|out| {
                        feuillet_store::write_atomic(&to, &out.bytes)
                            .map(|()| out.problems)
                            .map_err(|e| e.to_string())
                    });
                // Nobody waits for it once the app is closed.
                let _ = send.send(result);
            });
        match started {
            Ok(_) => self.exports.push(Export {
                path: path.to_path_buf(),
                result,
            }),
            Err(e) => self.exported(path, Err(e.to_string())),
        }
    }

    pub fn is_exporting(&self) -> bool {
        !self.exports.is_empty()
    }

    /// Says how the exports that have ended went. Returns whether one failed.
    pub(crate) fn check_exports(&mut self) -> bool {
        let mut failed = false;
        for e in std::mem::take(&mut self.exports) {
            match e.result.try_recv() {
                Ok(result) => {
                    failed |= result.is_err();
                    self.exported(&e.path, result);
                }
                Err(TryRecvError::Empty) => self.exports.push(e),
                Err(TryRecvError::Disconnected) => {
                    failed = true;
                    self.exported(&e.path, Err(tr("the export stopped").to_owned()));
                }
            }
        }
        failed
    }

    /// Waits for the exports to end (tests).
    pub fn finish_exports(&mut self) {
        while self.is_exporting() {
            self.check_exports();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn exported(&mut self, path: &Path, result: Result<Vec<Problem>, String>) {
        self.set_notice(match result {
            Ok(problems) => {
                let mut msg = format!("{} {}.", tr("Exported to"), path.display());
                for p in &problems {
                    msg.push(' ');
                    msg.push_str(&problem_text(p));
                }
                msg
            }
            Err(e) => format!("{} {}: {e}", tr("Can't export to"), path.display()),
        });
    }

    /// Asks for a file to import, then imports it.
    pub(crate) fn import_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title(tr("Import a document"))
            .add_filter(
                tr("Word, OpenDocument or web page"),
                &["docx", "odt", "html", "htm"],
            )
            .pick_file()
        else {
            return;
        };
        self.import_from(&path);
    }

    /// Imports `path` as a new Markdown document and opens it. Returns the new document's path.
    pub fn import_from(&mut self, path: &Path) -> Option<PathBuf> {
        let fail = |e: String| format!("{} {}: {e}", tr("Can't import"), path.display());
        let format = path
            .extension()
            .and_then(|e| Format::from_extension(&e.to_string_lossy()));
        let Some(format) = format.filter(|f| f.imports()) else {
            self.set_notice(fail(tr("this kind of file can't be imported").to_owned()));
            return None;
        };
        let dir = self
            .library_root()
            .or_else(|| {
                self.document_path()
                    .and_then(|p| p.parent().map(Path::to_path_buf))
            })
            .or_else(|| path.parent().map(Path::to_path_buf))?;
        let stem = path.file_stem().map_or_else(
            || tr("Imported").to_owned(),
            |s| s.to_string_lossy().into_owned(),
        );
        let mut pictures = Attached {
            dir: &dir,
            name: &stem,
            from: path.parent(),
        };
        let imported = std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| {
                feuillet_interop::import(&bytes, format, &mut pictures).map_err(|e| e.to_string())
            });
        let imported = match imported {
            Ok(i) => i,
            Err(e) => {
                self.set_notice(fail(e));
                return None;
            }
        };
        let dest = feuillet_store::free_name(&dir, &stem);
        let text = feuillet_md::write(&imported.doc);
        if let Err(e) = feuillet_store::write_atomic(&dest, text.as_bytes()) {
            self.set_notice(format!("{} {}: {e}", tr("Can't create"), dest.display()));
            return None;
        }
        self.refresh_library();
        self.open(&dest);
        let name = dest
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut msg = format!("{} {name}.", tr("Imported as"));
        if let Some(lost) = losses_text(tr("Not imported:"), &imported.losses) {
            msg.push(' ');
            msg.push_str(&lost);
        }
        self.set_notice(msg);
        Some(dest)
    }
}

/// Keeps the pictures of an imported or pasted document in the attachments of the document in `dir`.
pub(crate) struct Attached<'a> {
    pub dir: &'a Path,
    /// What the files are named after.
    pub name: &'a str,
    /// The folder of the page being imported, whose pictures are files next to it; `None` reads none.
    pub from: Option<&'a Path>,
}

impl Pictures for Attached<'_> {
    fn load(&self, path: &str) -> Option<Vec<u8>> {
        feuillet_interop::load_from(self.from?)(path)
    }

    fn save(&mut self, extension: &str, bytes: &[u8]) -> Option<String> {
        let name = format!("{}.{extension}", self.name);
        // A kind the editor can't show (a Windows drawing) counts as lost.
        feuillet_store::is_picture(Path::new(&name))
            .then(|| feuillet_store::attach_bytes(self.dir, &name, bytes).ok())?
    }
}
