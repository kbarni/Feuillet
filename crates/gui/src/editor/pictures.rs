//! The document's pictures: found, decoded in a background thread, and kept as textures within a memory
//! limit. Nothing here draws.
//!
//! What is read (PRIVACY.md): files in the document's folder or the library. A picture elsewhere on the
//! disk is not even looked for until the user asks to see it, so a document received from someone else
//! can't probe the disk. One on the web is fetched (`crate::web`), like a browser does.

use std::collections::{HashMap, HashSet};
use std::io::{BufReader, Cursor};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::SystemTime;

use egui::{ColorImage, Context, TextureHandle, TextureOptions, Vec2, vec2};
use feuillet_core::inline::{Token, tokens};
use feuillet_core::{Block, BlockId, BlockKind};
use feuillet_store::attachments;
use image::{DynamicImage, ImageDecoder, ImageReader};
use resvg::{tiny_skia, usvg};

use super::cell_image;
use crate::web::{self, Web};

/// The longest side of a texture, in pixels: enough for the text column on a dense screen.
const MAX_SIDE: u32 = 2048;
/// What the textures of pictures off the screen may take, in bytes.
const BUDGET: usize = 192 * 1024 * 1024;
/// The largest file read.
const MAX_FILE: u64 = 256 * 1024 * 1024;
/// Seconds between looks at the files of pictures on the screen, to show their changes.
const CHECK: f64 = 2.0;
/// Pictures fetched from the web at the same time: a slow server doesn't hold up the others.
const FETCHERS: usize = 4;

/// A picture as the document names it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Source {
    pub url: String,
    /// `![[name]]`: found by its name in the document's folder or its attachments.
    pub embed: bool,
}

impl Source {
    /// The picture a block shows: an image block's, or the one embedded alone in a paragraph.
    pub fn of(b: &Block) -> Option<Source> {
        if let BlockKind::Image { url, .. } = &b.kind {
            return Some(Source {
                url: url.clone(),
                embed: false,
            });
        }
        let name = embed(b)?.target;
        Some(Source {
            url: name,
            embed: true,
        })
    }
}

/// `![[picture.png]]` when it is all of a paragraph.
pub fn embed(b: &Block) -> Option<feuillet_core::inline::Wiki> {
    if b.kind != BlockKind::Paragraph || !b.text.starts_with("![[") {
        return None;
    }
    match tokens(b).as_slice() {
        [f] if f.start == 0 && f.end == b.char_len() => match &f.token {
            Token::Wiki(w) if w.embed && attachments::is_picture(Path::new(&w.target)) => {
                Some(w.clone())
            }
            _ => None,
        },
        _ => None,
    }
}

/// A picture's pixels, on the graphics card.
#[derive(Clone)]
pub struct Texture(pub TextureHandle);

impl std::fmt::Debug for Texture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Texture({:?})", self.0.id())
    }
}

/// What can be shown of a picture.
#[derive(Clone, Debug)]
pub enum Status {
    Loading,
    /// Its size in points, as large as it is; the texture comes once it is on the screen.
    Ready(Vec2, Option<Texture>),
    Missing,
    /// The file is there, but isn't a picture that can be shown.
    Unreadable,
    /// Somewhere that isn't loaded from (not a web address, or no network code): the server's name.
    Remote(String),
    /// On the web, but the server didn't give it.
    Unreachable,
    /// Outside the document's folder and the library.
    Outside,
    /// The document has no file yet, so no folder to look in.
    NoFolder,
}

/// Where a picture is.
#[derive(Clone, Debug)]
enum Place {
    /// The files it may be, the best first.
    Files(Vec<PathBuf>),
    Web(Web),
}

/// A file's change marker.
type Stamp = (Option<SystemTime>, u64);

#[derive(Debug)]
struct Job {
    source: Source,
    place: Place,
    known: Option<(PathBuf, Stamp)>,
    decode: bool,
    ctx: Context,
}

#[derive(Debug)]
enum Found {
    Missing,
    /// As it was when last read.
    Same,
    Size(Vec2),
    Pixels(ColorImage),
    Unreadable,
}

#[derive(Debug)]
struct Done {
    source: Source,
    file: Option<(PathBuf, Stamp)>,
    found: Found,
    /// Nothing more comes for this job.
    last: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Loading,
    Ready(Vec2),
    Missing,
    Unreadable,
}

#[derive(Debug)]
struct Entry {
    state: State,
    file: Option<(PathBuf, Stamp)>,
    texture: Option<Texture>,
    busy: bool,
    checked: f64,
    seen: f64,
}

/// See the module.
#[derive(Debug, Default)]
pub struct Pictures {
    dir: Option<PathBuf>,
    library: Option<PathBuf>,
    entries: HashMap<Source, Entry>,
    /// Pictures outside the folders the user asked to see, while the document is open.
    allowed: HashSet<Source>,
    /// The threads that read: the first for files, the others for the web.
    workers: Vec<Option<(Sender<Job>, Receiver<Done>)>>,
    /// Which of them fetches next.
    turn: usize,
    /// Fetches pictures on the web; without it they are only named.
    pub web: Option<Web>,
    /// Counts what changes the layout: a size known, a picture gone.
    rev: u64,
    /// The pictures of the document, as of a revision.
    sources: Vec<Source>,
    sources_rev: Option<u64>,
    /// A picture being resized: its width in percent of the text's.
    resizing: Option<(BlockId, f32)>,
}

impl Pictures {
    /// Where the document is, and its library.
    pub fn set_place(&mut self, dir: Option<&Path>, library: Option<&Path>) {
        if self.dir.as_deref() != dir || self.library.as_deref() != library {
            self.dir = dir.map(Path::to_path_buf);
            self.library = library.map(Path::to_path_buf);
            self.entries.clear();
            self.allowed.clear();
            self.rev += 1;
        }
    }

    /// The document's folder, when it has a file.
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    pub fn rev(&self) -> u64 {
        self.rev
    }

    pub fn resizing(&self, block: BlockId) -> Option<f32> {
        self.resizing.filter(|(b, _)| *b == block).map(|(_, w)| w)
    }

    /// Returns whether it changed anything.
    pub fn resize(&mut self, to: Option<(BlockId, f32)>) -> bool {
        let changed = self.resizing != to;
        if changed {
            self.resizing = to;
            self.rev += 1;
        }
        changed
    }

    /// Shows a picture outside the folders, until the document is closed.
    pub fn allow(&mut self, source: &Source) {
        self.allowed.insert(source.clone());
        self.rev += 1;
    }

    /// The file of a picture that is shown.
    pub fn file(&self, source: &Source) -> Option<&Path> {
        let e = self.entries.get(source)?;
        match e.state {
            State::Ready(_) => e.file.as_ref().map(|(p, _)| p.as_path()),
            _ => None,
        }
    }

    pub fn status(&self, source: &Source) -> Status {
        let on_web = match self.place(source) {
            Err(s) => return s,
            Ok(p) => matches!(p, Place::Web(_)),
        };
        match self.entries.get(source) {
            None => Status::Loading,
            Some(e) => match e.state {
                State::Loading => Status::Loading,
                State::Ready(size) => Status::Ready(size, e.texture.clone()),
                State::Missing if on_web => Status::Unreachable,
                State::Missing => Status::Missing,
                State::Unreadable => Status::Unreadable,
            },
        }
    }

    /// Forgets that a picture couldn't be read, to try again.
    pub fn retry(&mut self, source: &Source) {
        self.entries.remove(source);
        self.rev += 1;
    }

    /// What an export needs to find the pictures, away from the screen.
    pub fn for_export(&self) -> Pictures {
        Pictures {
            dir: self.dir.clone(),
            library: self.library.clone(),
            allowed: self.allowed.clone(),
            web: self.web.clone(),
            ..Pictures::default()
        }
    }

    /// Fetches the pictures of `doc` that are on the web and not loaded yet, for an export. Waits.
    pub fn fetch_all(&self, doc: &feuillet_core::Document) {
        let Some(web) = &self.web else { return };
        let urls: Vec<String> = doc
            .blocks()
            .iter()
            .flat_map(|b| {
                let inline = tokens(b).into_iter().filter_map(|f| match f.token {
                    Token::Image { url, .. } => Some(url),
                    _ => None,
                });
                Source::of(b).map(|s| s.url).into_iter().chain(inline)
            })
            .filter(|url| web::address(url).is_some() && web.kept(url).is_none())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        web.get_all(&urls);
    }

    /// A picture's bytes for an export, by the path or address written in the document (without its
    /// escapes, for a path): from the library, the web when it was fetched, or anywhere when the user
    /// asked to see it.
    pub fn load(&self, dest: &str) -> Option<Vec<u8>> {
        if let Some(web) = self.web.as_ref().filter(|_| web::address(dest).is_some()) {
            return web.kept(dest).map(|b| b.to_vec());
        }
        let dir = self.dir.as_deref()?;
        if remote(dest).is_some() || !attachments::is_picture(Path::new(dest)) {
            return None;
        }
        let escaped = dest.replace('%', "%25");
        let escaped = escaped.strip_prefix("file://").unwrap_or(&escaped);
        let path = attachments::locate(dir, self.library.as_deref(), escaped).or_else(|| {
            let path = attachments::outside(dir, escaped)?;
            let shown = |s: &Source| {
                let url = s.url.strip_prefix("file://").unwrap_or(&s.url);
                attachments::outside(dir, url).as_ref() == Some(&path)
            };
            self.allowed.iter().any(shown).then_some(path)
        })?;
        if std::fs::metadata(&path).ok()?.len() > MAX_FILE {
            return None;
        }
        std::fs::read(path).ok()
    }

    /// Where to read a picture, or why it isn't looked for.
    fn place(&self, source: &Source) -> Result<Place, Status> {
        if let Some(host) = remote(&source.url) {
            return match &self.web {
                Some(w) if web::address(&source.url).is_some() => Ok(Place::Web(w.clone())),
                _ => Err(Status::Remote(host)),
            };
        }
        let dir = self.dir.as_deref().ok_or(Status::NoFolder)?;
        let library = self.library.as_deref();
        if source.embed {
            // The name is a file's as it is; only the document's own folders are searched.
            let name = source.url.replace('%', "%25");
            let found: Vec<PathBuf> = [name.clone(), format!("{}/{name}", attachments::FOLDER)]
                .iter()
                .filter_map(|p| attachments::locate(dir, library, p))
                .collect();
            return if found.is_empty() {
                Err(Status::Outside)
            } else {
                Ok(Place::Files(found))
            };
        }
        let url = source.url.strip_prefix("file://").unwrap_or(&source.url);
        if url.is_empty() {
            return Err(Status::Missing);
        }
        match attachments::locate(dir, library, url) {
            Some(p) => Ok(Place::Files(vec![p])),
            None if self.allowed.contains(source) => attachments::outside(dir, url)
                .map(|p| Place::Files(vec![p]))
                .ok_or(Status::Missing),
            None => Err(Status::Outside),
        }
    }

    /// Takes in what the background thread has read and asks for what is needed: the size of every
    /// picture once, the pixels of those on the screen (`visible`), and their files' changes.
    pub fn update(
        &mut self,
        ctx: &Context,
        doc: &feuillet_core::Document,
        visible: &HashSet<Source>,
        now: f64,
    ) {
        self.receive(ctx);
        if self.sources_rev != Some(doc.revision()) {
            self.sources_rev = Some(doc.revision());
            let mut seen = HashSet::new();
            self.sources = doc
                .blocks()
                .iter()
                .flat_map(|b| Source::of(b).into_iter().chain(cell_image::sources(b)))
                .filter(|s| seen.insert(s.clone()))
                .collect();
        }
        if self.sources.is_empty() {
            return;
        }
        let mut shown = false;
        for source in std::mem::take(&mut self.sources) {
            let on_screen = visible.contains(&source);
            if let Ok(place) = self.place(&source) {
                shown |= on_screen && matches!(place, Place::Files(_));
                self.request(ctx, &source, place, on_screen, now);
            }
            self.sources.push(source);
        }
        self.free_memory(now);
        if shown {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(CHECK));
        }
    }

    fn request(&mut self, ctx: &Context, source: &Source, place: Place, on_screen: bool, now: f64) {
        let known = self.entries.contains_key(source);
        let e = self.entries.entry(source.clone()).or_insert(Entry {
            state: State::Loading,
            file: None,
            texture: None,
            busy: false,
            checked: now,
            seen: now,
        });
        if on_screen {
            e.seen = now;
        }
        let pixels = on_screen && e.texture.is_none() && matches!(e.state, State::Ready(_));
        // A picture from the web is fetched once.
        let web = matches!(place, Place::Web(_));
        let due = on_screen && !web && now - e.checked >= CHECK;
        if e.busy || (known && !pixels && !due) {
            return;
        }
        let job = Job {
            source: source.clone(),
            place,
            // Without its pixels, the file is read again even if it is the same.
            known: e.file.clone().filter(|_| !pixels),
            decode: on_screen,
            ctx: ctx.clone(),
        };
        let n = if web {
            self.turn = (self.turn + 1) % FETCHERS;
            1 + self.turn
        } else {
            0
        };
        self.workers.resize_with(1 + FETCHERS, || None);
        let worker = &mut self.workers[n];
        if worker.is_none() {
            *worker = start();
        }
        let sent = worker
            .as_ref()
            .is_some_and(|(jobs, _)| jobs.send(job).is_ok());
        e.busy = sent;
        e.checked = now;
        if !sent {
            e.state = State::Unreadable;
        }
    }

    fn receive(&mut self, ctx: &Context) {
        let results = self.workers.iter().flatten();
        let done: Vec<Done> = results.flat_map(|(_, r)| r.try_iter()).collect();
        for done in done {
            let Some(e) = self.entries.get_mut(&done.source) else {
                continue;
            };
            let before = e.state;
            if done.last {
                e.busy = false;
            }
            if done.file.is_some() {
                e.file = done.file;
            }
            match done.found {
                Found::Same => {}
                Found::Size(size) => e.state = State::Ready(size),
                Found::Pixels(image) => {
                    let texture = ctx.load_texture("picture", image, TextureOptions::LINEAR);
                    e.texture = Some(Texture(texture));
                }
                gone @ (Found::Missing | Found::Unreadable) => {
                    e.texture = None;
                    e.state = if matches!(gone, Found::Missing) {
                        e.file = None;
                        State::Missing
                    } else {
                        State::Unreadable
                    };
                }
            }
            if e.state != before {
                self.rev += 1;
            }
        }
    }

    /// Drops the textures of the pictures seen longest ago, past the budget.
    fn free_memory(&mut self, now: f64) {
        let bytes = |e: &Entry| e.texture.as_ref().map_or(0, |t| t.0.byte_size());
        let mut total: usize = self.entries.values().map(bytes).sum();
        while total > BUDGET {
            let oldest = self
                .entries
                .values_mut()
                .filter(|e| e.texture.is_some() && e.seen < now)
                .min_by(|a, b| a.seen.total_cmp(&b.seen));
            let Some(e) = oldest else { return };
            total -= bytes(e);
            e.texture = None;
        }
    }
}

/// The server of a picture on the web; other addresses that aren't files give their scheme.
fn remote(url: &str) -> Option<String> {
    let rest = if let Some(r) = url.strip_prefix("//") {
        r
    } else {
        let (scheme, rest) = url.split_once(':')?;
        // One letter is a Windows drive.
        let is_scheme = scheme.len() > 1
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
        if !is_scheme || scheme.eq_ignore_ascii_case("file") {
            return None;
        }
        match rest.strip_prefix("//") {
            Some(r) => r,
            None => return Some(format!("{scheme}:")),
        }
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    // `user@host`: only what comes after the `@` is the server.
    Some(host.rsplit('@').next().unwrap_or(host).to_owned())
}

// ---- the background thread ---------------------------------------------------------------------------

fn start() -> Option<(Sender<Job>, Receiver<Done>)> {
    let (jobs, todo) = channel::<Job>();
    let (results, done) = channel();
    std::thread::Builder::new()
        .name("pictures".to_owned())
        .spawn(move || {
            // Ends when the editor (the other end) is gone.
            for job in todo {
                let ctx = job.ctx.clone();
                let source = job.source.clone();
                let send = |file, found, last| {
                    let source = source.clone();
                    let sent = results.send(Done {
                        source,
                        file,
                        found,
                        last,
                    });
                    ctx.request_repaint();
                    sent.is_ok()
                };
                // A decoder that panics on a damaged file must not take the other pictures with it.
                let run = std::panic::AssertUnwindSafe(|| read(&job, &send));
                let (file, found) =
                    std::panic::catch_unwind(run).unwrap_or((None, Found::Unreadable));
                if !send(file, found, true) {
                    return;
                }
            }
        })
        .ok()?;
    Some((jobs, done))
}

type File = Option<(PathBuf, Stamp)>;

fn read(job: &Job, send: &dyn Fn(File, Found, bool) -> bool) -> (File, Found) {
    let stamp = |p: &PathBuf| {
        let m = std::fs::metadata(p)
            .ok()
            .filter(std::fs::Metadata::is_file)?;
        Some((p.clone(), (m.modified().ok(), m.len())))
    };
    let files = match &job.place {
        Place::Files(files) => files,
        Place::Web(web) => {
            let Some(bytes) = web.get(&job.source.url) else {
                return (None, Found::Missing);
            };
            let start = &bytes[..bytes.len().min(1024)];
            let vector = start.windows(4).any(|w| w == b"<svg");
            return (None, decode(&bytes, vector, None, job.decode, send));
        }
    };
    let Some(file) = files.iter().find_map(stamp) else {
        return (None, Found::Missing);
    };
    if job.known.as_ref() == Some(&file) {
        return (None, Found::Same);
    }
    let path = file.0.clone();
    if file.1.1 > MAX_FILE {
        return (Some(file), Found::Unreadable);
    }
    let Ok(bytes) = std::fs::read(&path) else {
        return (Some(file), Found::Unreadable);
    };
    let vector = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
    let found = decode(&bytes, vector, Some(&file), job.decode, send);
    (Some(file), found)
}

/// Decodes a picture read from `file` or the web, and sends its size as soon as it is known.
fn decode(
    bytes: &[u8],
    vector: bool,
    file: Option<&(PathBuf, Stamp)>,
    pixels: bool,
    send: &dyn Fn(File, Found, bool) -> bool,
) -> Found {
    let mut on_size = |size: Vec2| {
        send(file.cloned(), Found::Size(size), false);
    };
    let found = if vector {
        read_svg(bytes, pixels, &mut on_size)
    } else {
        read_bitmap(bytes, pixels, &mut on_size)
    };
    found.unwrap_or(Found::Unreadable)
}

/// The size first (from the header, at once), then the pixels.
fn read_bitmap(bytes: &[u8], decode: bool, on_size: &mut dyn FnMut(Vec2)) -> Option<Found> {
    let mut reader = ImageReader::new(BufReader::new(Cursor::new(bytes)))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(40_000);
    limits.max_image_height = Some(40_000);
    limits.max_alloc = Some(1024 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder.orientation().ok()?;
    let (w, h) = decoder.dimensions();
    use image::metadata::Orientation as O;
    let turned = matches!(
        orientation,
        O::Rotate90 | O::Rotate270 | O::Rotate90FlipH | O::Rotate270FlipH
    );
    let (w, h) = if turned { (h, w) } else { (w, h) };
    let size = vec2(w as f32, h as f32);
    if !decode {
        return Some(Found::Size(size));
    }
    on_size(size);
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    if w.max(h) > MAX_SIDE {
        image = image.thumbnail(MAX_SIDE, MAX_SIDE);
    }
    image.apply_orientation(orientation);
    let rgba = image.into_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(Found::Pixels(ColorImage::from_rgba_unmultiplied(
        size, &rgba,
    )))
}

fn read_svg(bytes: &[u8], decode: bool, on_size: &mut dyn FnMut(Vec2)) -> Option<Found> {
    let mut options = usvg::Options::default();
    // A drawing must not pull in other files of the user's (an SVG can name any path).
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    if bytes.windows(5).any(|w| w == b"<text") {
        options.fontdb_mut().load_system_fonts();
    }
    let tree = usvg::Tree::from_data(&super::svg::readable(bytes), &options).ok()?;
    let (w, h) = (tree.size().width(), tree.size().height());
    let size = vec2(w, h);
    if !decode {
        return Some(Found::Size(size));
    }
    on_size(size);
    // Sharp at the width of the text, whatever size the drawing says it has.
    let scale = (MAX_SIDE as f32 * 0.75 / w.max(h)).min(16.0);
    let side = |v: f32| ((v * scale).ceil() as u32).clamp(1, MAX_SIDE);
    let mut map = tiny_skia::Pixmap::new(side(w), side(h))?;
    let scale = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, scale, &mut map.as_mut());
    let size = [map.width() as usize, map.height() as usize];
    Some(Found::Pixels(ColorImage::from_rgba_premultiplied(
        size,
        map.data(),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As draw.io writes them: colours for light and dark pages, and a notice for readers without HTML.
    #[test]
    fn a_drawing_from_drawio_has_its_lines_and_colours() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40">
            <path d="M 0 10 L 40 10" stroke="#ff0000" stroke-width="8"
                style="stroke: light-dark(rgb(255, 0, 0), rgb(0, 0, 255));"/>
            <rect y="20" width="40" height="8" fill="#00ff00" style="fill: var(--ge-fg, #00ff00);"/>
            <switch><g requiredFeatures="http://www.w3.org/TR/SVG11/feature#Extensibility"/>
                <rect y="32" width="40" height="8"/></switch></svg>"##;
        let image = match read_svg(svg.as_bytes(), true, &mut |_| {}) {
            Some(Found::Pixels(image)) => image,
            _ => ColorImage::default(),
        };
        assert!(image.width() > 0, "read");
        let at = |y: usize| image[(image.width() / 2, image.height() * y / 40)];
        assert_eq!(at(10), egui::Color32::RED, "the line");
        assert_eq!(at(24), egui::Color32::GREEN, "the shape");
        assert_eq!(at(36), egui::Color32::TRANSPARENT, "no notice");
    }

    #[test]
    fn only_web_addresses_are_remote_and_name_their_server() {
        for (url, host) in [
            ("https://example.org/a.png", Some("example.org")),
            ("//cdn.example.org/a.png", Some("cdn.example.org")),
            (
                "https://example.org@evil.example/a.png",
                Some("evil.example"),
            ),
            ("data:image/png;base64,AAAA", Some("data:")),
            ("attachments/a.png", None),
            ("C:\\a.png", None),
            ("file:///home/a.png", None),
        ] {
            assert_eq!(remote(url).as_deref(), host, "{url}");
        }
    }

    #[test]
    fn a_picture_outside_the_folders_is_not_looked_for_until_asked() {
        let mut p = Pictures::default();
        let source = |url: &str| Source {
            url: url.to_owned(),
            embed: false,
        };
        assert!(matches!(p.status(&source("a.png")), Status::NoFolder));
        p.set_place(Some(Path::new("/lib/doc")), Some(Path::new("/lib")));
        assert!(matches!(p.status(&source("../a.png")), Status::Loading));
        for url in ["../../a.png", "/etc/a.png", "file:///etc/a.png"] {
            let s = source(url);
            assert!(matches!(p.status(&s), Status::Outside), "{url}");
            assert!(p.place(&s).is_err());
            p.allow(&s);
            assert!(p.place(&s).is_ok(), "{url}");
        }
        let web = source("https://example.org/a.png");
        p.allow(&web);
        assert!(
            matches!(p.status(&web), Status::Remote(_)),
            "no network code"
        );
    }
}
