//! Exporting a library's documents to Word, PDF and other formats, as the app does. Pictures on the web are
//! left out: nothing here uses the network. A file that exists is never replaced unless the user says so.

use std::cell::OnceCell;
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use feuillet_interop::{Format, Problem};
use feuillet_store::index::{Index, Reader};
use feuillet_store::{OpenFile, attachments, book, write_atomic};
use rmcp::schemars::{self, JsonSchema};
use serde::Serialize;

use crate::library::{Error, Library, Loaded};

/// The largest picture or bibliography read.
const MAX_FILE: u64 = 64 * 1024 * 1024;

/// An exported file.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Exported {
    pub path: String,
    /// What didn't come out as the document asks. The file was written all the same.
    pub problems: Vec<String>,
}

impl Library {
    /// Exports a document to a new file of the library, in the format its extension names.
    pub fn export(&self, name: &str, to: &str) -> Result<Exported, Error> {
        let format = format_of(Path::new(to))?;
        let refused = || Error::NoFolder(to.to_owned());
        let file = Path::new(to).file_name().ok_or_else(refused)?;
        let folder = Path::new(to).parent().ok_or_else(refused)?;
        let folder = self.real_folder(folder).ok_or_else(refused)?;
        if file.to_string_lossy().starts_with('.') {
            return Err(Error::Invalid(format!("\"{to}\" is a hidden file")));
        }
        let path = folder.join(file);
        let shown = self.name_of(&path);
        self.export_as(name, format, &path, shown, false)
    }

    /// Exports a document to a file anywhere, for the user's own command.
    pub fn export_to(&self, name: &str, to: &Path, overwrite: bool) -> Result<Exported, Error> {
        let shown = to.to_string_lossy().into_owned();
        self.export_as(name, format_of(to)?, to, shown, overwrite)
    }

    fn export_as(
        &self,
        name: &str,
        format: Format,
        to: &Path,
        shown: String,
        overwrite: bool,
    ) -> Result<Exported, Error> {
        let Loaded { file, doc, .. } = self.load(name)?;
        let dir = file.path().parent().unwrap_or(&self.root);
        let load = |dest: &str| self.linked_file(dir, dest);
        let names = OnceCell::new();
        // Only documents of the library, as when they are read.
        let find = |part: &str, from: &Path| {
            let index: &Index = names.get_or_init(|| Reader::new(self.root.clone()).names());
            let path = self.real_document(&index.resolve(part, Some(from))?.path)?;
            let (_, text) = OpenFile::open(&path).ok()?;
            Some((path, text))
        };
        let whole = book::assemble(&doc, file.path(), &find);
        let mut out = feuillet_interop::export(&whole.doc, format, &load)
            .map_err(|e| Error::Invalid(e.to_string()))?;
        if !whole.missing.is_empty() {
            out.problems.push(Problem::MissingParts(whole.missing));
        }
        let failed = |e: io::Error| match e.kind() {
            io::ErrorKind::AlreadyExists => {
                Error::Invalid(format!("{shown} exists already; nothing was written"))
            }
            _ => Error::Write(shown.clone(), e),
        };
        if !overwrite {
            // Takes the name, so a file made in the meantime isn't replaced either.
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(to)
                .map_err(failed)?;
        }
        if let Err(e) = write_atomic(to, &out.bytes) {
            if !overwrite && fs::metadata(to).is_ok_and(|m| m.len() == 0) {
                let _ = fs::remove_file(to);
            }
            return Err(failed(e));
        }
        Ok(Exported {
            path: shown,
            problems: out.problems.iter().map(problem_text).collect(),
        })
    }

    /// The bytes of a file of the library a document in `dir` refers to: a picture, a bibliography or a
    /// citation style. Links that lead out of the library are refused.
    fn linked_file(&self, dir: &Path, dest: &str) -> Option<Vec<u8>> {
        // `dest` has no escapes left, so a `%` in it is part of the name.
        let escaped = dest.replace('%', "%25");
        let path = attachments::locate(dir, Some(&self.root), &escaped)?;
        let real: PathBuf = path.canonicalize().ok()?;
        let meta = fs::metadata(&real).ok()?;
        if !self.is_visible(&real) || !meta.is_file() || meta.len() > MAX_FILE {
            return None;
        }
        fs::read(real).ok()
    }
}

fn format_of(path: &Path) -> Result<Format, Error> {
    path.extension()
        .and_then(|e| Format::from_extension(&e.to_string_lossy()))
        .ok_or_else(|| {
            let known = Format::ALL.map(|f| format!(".{}", f.extension()));
            Error::Invalid(format!(
                "the name of the exported file must end in one of {}",
                known.join(", ")
            ))
        })
}

fn problem_text(p: &Problem) -> String {
    match p {
        Problem::MissingImages(n) => format!(
            "{n} image(s) shown as their description: not found in the library, or on the web, which \
             feuillet-cli doesn't use"
        ),
        Problem::NoBibliography(n) => {
            format!("{n} citation(s) left as written: the document names no bibliography file")
        }
        Problem::Bibliography { file, error } => {
            format!("can't read the bibliography {file}: {error}")
        }
        Problem::UnknownStyle(name) => {
            format!("unknown citation style \"{name}\": the default (APA) is used")
        }
        Problem::MissingParts(names) => format!(
            "documents that can't be put in this one (not found in the library, or holding it), left as \
             written: {}",
            names.join(", ")
        ),
        Problem::UnknownLayout(name) => {
            format!("unknown layout \"{name}\": that of a report is used")
        }
        Problem::UnknownCitations(keys) => format!(
            "not in the bibliography, left as written: {}",
            keys.join(", ")
        ),
        Problem::Formulas(n) => {
            format!("{n} formula(s) this format can't take, left as their source")
        }
        Problem::UnknownReferences(labels) => format!(
            "references to nothing in the document, left as written: {}",
            labels.join(", ")
        ),
    }
}
