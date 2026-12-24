//! The proportions of the document's pictures, for the frames drawn in their place. Only the size is read,
//! from the start of each file, in a thread. As on the desktop, only files in the document's folder or the
//! library are looked at; nothing is fetched from the web.

use std::collections::HashMap;
use std::fmt;
use std::io::BufReader;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::SystemTime;

use feuillet_core::inline::{Token, tokens};
use feuillet_core::{Attrs, Block, BlockKind, Document};
use feuillet_store::attachments;
use image::metadata::Orientation;
use image::{ImageDecoder as _, ImageReader};
use resvg::usvg;

/// The largest drawing (SVG) read: it has to be read whole.
const MAX_SVG: u64 = 32 * 1024 * 1024;
/// Seconds between looks at the files, to follow their changes.
const CHECK: f64 = 2.0;
/// The pixels a column of text stands for, so that small pictures look small.
const COLUMN: f32 = 8.0;
/// The smallest frame, in columns and lines.
const LEAST: (usize, usize) = (6, 3);

/// A picture's size in pixels.
type Size = (f32, f32);
/// A file and its change marker.
type File = (PathBuf, Option<SystemTime>, u64);

/// A picture as the document names it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Source {
    url: String,
    /// `![[name]]`: in the document's folder or its attachments.
    embed: bool,
}

impl Source {
    /// The last part of its path or address.
    fn file_name(&self) -> String {
        let parts = self.url.rsplit(['/', '\\']);
        let name = parts.map(str::trim).find(|n| !n.is_empty());
        let name = name.unwrap_or(&self.url).replace("%20", " ");
        // Never sent to the terminal: it would obey them.
        name.chars().filter(|c| !c.is_control()).collect()
    }
}

#[derive(Debug, Default)]
struct Entry {
    size: Option<Size>,
    file: Option<File>,
    busy: bool,
    checked: f64,
}

#[derive(Debug)]
struct Job {
    source: Source,
    /// The files it may be, the best first.
    files: Vec<PathBuf>,
    known: Option<File>,
}

struct Done {
    source: Source,
    /// The file and the size read; `None` when nothing changed.
    found: Option<(Option<File>, Option<Size>)>,
}

/// A frame, in terminal cells, its border included.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub x: usize,
    pub width: usize,
    pub height: usize,
    /// The name of its file.
    pub name: String,
}

/// See the module.
#[derive(Default)]
pub struct Pictures {
    /// The user turned the frames off.
    off: bool,
    dir: Option<PathBuf>,
    library: Option<PathBuf>,
    entries: HashMap<Source, Entry>,
    worker: Option<(Sender<Job>, Receiver<Done>)>,
    /// The lines of the window, and how many times higher than wide its cells are.
    window: (usize, f32),
    /// Counts what changes the frames.
    rev: u64,
}

impl fmt::Debug for Pictures {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pictures")
            .field("off", &self.off)
            .field("entries", &self.entries)
            .finish_non_exhaustive()
    }
}

impl Pictures {
    pub fn rev(&self) -> u64 {
        self.rev
    }

    pub fn turn_off(&mut self, off: bool) {
        if self.off != off {
            self.off = off;
            self.rev += 1;
        }
    }

    /// The window's height in lines, and how many times higher than wide a cell is.
    pub fn set_window(&mut self, lines: usize, cell: f32) {
        if self.window != (lines, cell) {
            self.window = (lines, cell);
            self.rev += 1;
        }
    }

    /// Takes in what was read, and asks for what is needed. `wake` is called from the thread when there is
    /// something new.
    pub fn update(
        &mut self,
        doc: &Document,
        dir: Option<&Path>,
        library: Option<&Path>,
        now: f64,
        wake: impl Fn() + Send + 'static,
    ) {
        if self.dir.as_deref() != dir || self.library.as_deref() != library {
            self.dir = dir.map(Path::to_path_buf);
            self.library = library.map(Path::to_path_buf);
            self.entries.clear();
            self.rev += 1;
        }
        let done: Vec<Done> = self.worker.iter().flat_map(|(_, r)| r.try_iter()).collect();
        for d in done {
            let Some(e) = self.entries.get_mut(&d.source) else {
                continue;
            };
            e.busy = false;
            if let Some((file, size)) = d.found {
                e.file = file;
                if e.size != size {
                    e.size = size;
                    self.rev += 1;
                }
            }
        }
        if self.off {
            return;
        }
        let sources: Vec<Source> = doc.blocks().iter().filter_map(source_of).collect();
        if self.worker.is_none() && !sources.is_empty() {
            self.worker = start(wake);
        }
        for source in sources {
            let due = |e: &Entry| !e.busy && now - e.checked >= CHECK;
            if !self.entries.get(&source).is_none_or(due) {
                continue;
            }
            let files = self.files(&source);
            let e = self.entries.entry(source.clone()).or_default();
            e.checked = now;
            if files.is_empty() {
                continue;
            }
            let job = Job {
                source,
                files,
                known: e.file.clone(),
            };
            e.busy = self
                .worker
                .as_ref()
                .is_some_and(|(j, _)| j.send(job).is_ok());
        }
    }

    /// The files a picture may be; none for one on the web, or outside the document's folder and the
    /// library.
    fn files(&self, source: &Source) -> Vec<PathBuf> {
        let Some(dir) = self.dir.as_deref() else {
            return Vec::new();
        };
        let library = self.library.as_deref();
        let locate = |dest: &str| attachments::locate(dir, library, dest);
        if source.embed {
            // The name is a file's as it is.
            let name = source.url.replace('%', "%25");
            let kept = format!("{}/{name}", attachments::FOLDER);
            return [name, kept].iter().filter_map(|n| locate(n)).collect();
        }
        let url = source.url.strip_prefix("file://").unwrap_or(&source.url);
        // One letter before `:` is a Windows drive.
        let scheme = url.split_once(':').is_some_and(|(s, _)| {
            s.len() > 1
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        });
        if scheme || url.starts_with("//") {
            return Vec::new();
        }
        locate(url).into_iter().collect()
    }

    /// The frame of the picture a block shows, in a text of `columns`; none when its proportions aren't
    /// known, or frames are turned off.
    pub fn frame(&self, b: &Block, columns: usize) -> Option<Frame> {
        if self.off {
            return None;
        }
        let source = source_of(b)?;
        let natural = self.entries.get(&source).and_then(|e| e.size);
        let attrs = match &b.kind {
            BlockKind::Image { attrs, .. } => attrs.clone(),
            _ => embed_attrs(b),
        };
        let (lines, cell) = self.window;
        let cell = if cell > 0.0 { cell } else { 2.0 };
        let room = columns as f32 * COLUMN;
        let (w, h) = shown_size(&attrs, natural, room)?;
        // The whole picture can be seen, with some text around it.
        let highest = (lines * 2 / 3).max(LEAST.1) as f32 * COLUMN * cell;
        let scale = (room / w).min(highest / h).min(1.0);
        let cells = |v: f32, least: usize| ((v * scale / COLUMN).round() as usize).max(least);
        let width = cells(w, LEAST.0).min(columns);
        let height = cells(h / cell, LEAST.1);
        let spare = columns - width;
        Some(Frame {
            x: match attrs.get("align") {
                Some("left") => 0,
                Some("right") => spare,
                _ => spare / 2,
            },
            width,
            height,
            name: source.file_name(),
        })
    }
}

/// The picture a block shows: an image block's, or the one embedded alone in a paragraph.
fn source_of(b: &Block) -> Option<Source> {
    if let BlockKind::Image { url, .. } = &b.kind {
        return (!url.is_empty()).then(|| Source {
            url: url.clone(),
            embed: false,
        });
    }
    embed(b).map(|(url, _)| Source { url, embed: true })
}

/// The name in `![[picture.png|300]]` and what is after the bar, when that is all of a paragraph.
fn embed(b: &Block) -> Option<(String, Option<String>)> {
    if b.kind != BlockKind::Paragraph || !b.text.starts_with("![[") {
        return None;
    }
    match tokens(b).as_slice() {
        [f] if f.start == 0 && f.end == b.char_len() => match &f.token {
            Token::Wiki(w) if w.embed && attachments::is_picture(Path::new(&w.target)) => {
                Some((w.target.clone(), w.alias.clone()))
            }
            _ => None,
        },
        _ => None,
    }
}

/// `![[plan.png|300]]`: a width in pixels.
fn embed_attrs(b: &Block) -> Attrs {
    let mut attrs = Attrs::default();
    let alias = embed(b).and_then(|(_, alias)| alias);
    if let Some(n) = alias.and_then(|a| a.split('x').next()?.parse::<u32>().ok()) {
        attrs.set("width", Some(&n.to_string()));
    }
    attrs
}

/// A picture's size as its attributes give it, else its own, in pixels; the text is `room` wide. The
/// desktop app counts in the same way.
fn shown_size(attrs: &Attrs, natural: Option<Size>, room: f32) -> Option<Size> {
    let given = |key| attrs.get(key).and_then(|v| length(v, room));
    let natural = natural.map(|(w, h)| (w.max(1.0), h.max(1.0)));
    match (given("width"), given("height"), natural) {
        (Some(w), Some(h), _) => Some((w, h)),
        (Some(w), None, Some((nw, nh))) => Some((w, w * nh / nw)),
        (None, Some(h), Some((nw, nh))) => Some((h * nw / nh, h)),
        (None, None, natural) => natural,
        _ => None,
    }
}

/// A Pandoc length in pixels (96 to the inch): `70%` of the text's width, `5cm`, `300px` or `300`.
fn length(v: &str, room: f32) -> Option<f32> {
    let split = v
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(v.len());
    let n: f32 = v[..split].parse().ok()?;
    let pixels = match &v[split..] {
        "%" => n / 100.0 * room,
        "cm" => n * 96.0 / 2.54,
        "mm" => n * 96.0 / 25.4,
        "in" => n * 96.0,
        "pt" => n * 96.0 / 72.0,
        "px" | "" => n,
        _ => return None,
    };
    (pixels.is_finite() && pixels > 0.0).then_some(pixels)
}

// ---- on the thread ----------------------------------------------------------------------------------------

fn start(wake: impl Fn() + Send + 'static) -> Option<(Sender<Job>, Receiver<Done>)> {
    let (jobs, todo) = channel::<Job>();
    let (results, done) = channel();
    std::thread::Builder::new()
        .name("pictures".to_owned())
        .spawn(move || {
            for job in todo {
                let found = look(&job);
                let new = found.is_some();
                let source = job.source;
                if results.send(Done { source, found }).is_err() {
                    return;
                }
                if new {
                    wake();
                }
            }
        })
        .ok()?;
    Some((jobs, done))
}

/// The file there is and its picture's size; `None` when it is as it was.
fn look(job: &Job) -> Option<(Option<File>, Option<Size>)> {
    let file = job.files.iter().find_map(|p| {
        let m = std::fs::metadata(p)
            .ok()
            .filter(std::fs::Metadata::is_file)?;
        Some((p.clone(), m.modified().ok(), m.len()))
    });
    if file == job.known {
        return None;
    }
    // A damaged file must not end the thread.
    let size = file.as_ref().and_then(|(path, _, len)| {
        let read = AssertUnwindSafe(|| read_size(path, *len));
        catch_unwind(read).unwrap_or(None)
    });
    Some((file, size))
}

fn read_size(path: &Path, len: u64) -> Option<Size> {
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
    {
        if len > MAX_SVG {
            return None;
        }
        let mut options = usvg::Options::default();
        // A drawing must not pull in other files of the user's.
        options.image_href_resolver.resolve_string = Box::new(|_, _| None);
        let tree = usvg::Tree::from_data(&std::fs::read(path).ok()?, &options).ok()?;
        return Some((tree.size().width(), tree.size().height()));
    }
    let reader = BufReader::new(std::fs::File::open(path).ok()?);
    let reader = ImageReader::new(reader).with_guessed_format().ok()?;
    let mut decoder = reader.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    let turned = matches!(
        decoder.orientation(),
        Ok(Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH)
    );
    let size = (w as f32, h as f32);
    Some(if turned { (size.1, size.0) } else { size })
}
