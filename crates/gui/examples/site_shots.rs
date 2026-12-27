//! The pictures and films of the website: the real app, driven by the keyboard, headless.
//! `cargo run --release -p feuillet-gui --example site_shots -- website/assets/shots/en [NAME...]`
//!
//! Films (`write`, `map`, `wiki`, `science`) come out as MP4, with their last frame as a still and the keys pressed
//! as a WebVTT track; stills as WebP; `card-…` are close-ups. Each is made in the light and in the dark theme, `themes` in all six.
//! NAME can also be one theme's (`write-dark`), to make several at the same time.
//! `FEUILLET_SHOT_LANGUAGE=fr` chooses the interface's language. Needs a GPU adapter, `ffmpeg` and `cwebp`.

use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime};

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use feuillet_core::{Pos, Selection};
use feuillet_gui::app::App;
use feuillet_store::Theme;

type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;

const FPS: usize = 30;
const CTRL: Modifiers = Modifiers::COMMAND;
const SCALE: f32 = 2.0;
/// The empty edge the harness leaves around the app, in points.
const EDGE: f32 = 8.0;

const NOTES: &str = "Field notes.md";
const FIELD_NOTES: &str = "---\nlang: en-GB\n---\n\n# Field notes\n\nSix weeks on the two plots, written up in [[Growth model]].\n\n- The southern plot gets the sun two hours longer.\n- Water both plots on the same day.\n- Measure in the morning, before the leaves droop.\n\n> [!tip] Next visit\n> Bring the long ruler, and count the leaves twice.\n";
const GROWTH: &str = "---\ntitle: Growth model\ntags: [leaves, model]\nlang: en-GB\nbibliography: references.bib\n---\n\n# Growth model\n\nThe heights come from the [[Field notes]]. With so few plants, the usual tables of errors don't apply.\n";
const READING: &str = "---\nlang: en-GB\n---\n\n# Reading list\n\n- [x] Student, on small samples, for the [[Field notes]]\n- [ ] A handbook of leaf shapes\n";
const BIB: &str = "@article{student1908,\n  author = {Student},\n  title = {The probable error of a mean},\n  journal = {Biometrika},\n  volume = {6},\n  number = {1},\n  pages = {1--25},\n  year = {1908}\n}\n";
const EARLIER: &str = "---\nlang: en-GB\n---\n\n# Field notes\n\nFour weeks on the two plots.\n\n- The southern plot gets more sun.\n- Water both plots on the same day.\n";

/// The app on a library of its own, and the film being made of it.
struct Stage {
    h: Harness<'static, App>,
    root: PathBuf,
    film: Option<Film>,
    /// The part of the window a still keeps, in points: left, top, width, height.
    crop: Option<[f32; 4]>,
}

struct Film {
    encoder: Child,
    frames: usize,
    keys: Vec<(usize, String)>,
    out: PathBuf,
    /// What the last frame drew, and its picture: most frames are the same as the one before.
    last: (Vec<egui::epaint::ClippedShape>, Vec<u8>),
}

impl Stage {
    fn new(dir: &Path, theme: Theme, size: [f32; 2], open: Option<&str>) -> Result<Self> {
        let root = dir.join("Leaves");
        fs::create_dir_all(root.join("attachments"))?;
        for (name, text) in [
            ("Field notes.md", FIELD_NOTES),
            ("Growth model.md", GROWTH),
            ("Reading list.md", READING),
            ("references.bib", BIB),
        ] {
            fs::write(root.join(name), text)?;
        }
        let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/sample");
        fs::copy(
            sample.join("A tour of Feuillet.md"),
            root.join("A tour of Feuillet.md"),
        )?;
        fs::copy(
            sample.join("attachments/growth.png"),
            root.join("attachments/growth.png"),
        )?;
        let file = open.map(|n| root.join(n));
        let mut h = Harness::builder()
            .with_size(egui::Vec2::from(size) + egui::Vec2::splat(2.0 * EDGE))
            .with_pixels_per_point(SCALE)
            .with_step_dt(1.0 / FPS as f32)
            .with_theme(egui::Theme::Light)
            .wgpu()
            .build_ui_state(
                |ui, app: &mut App| app.ui(ui),
                App::with_library(Some(root.clone()), file, None),
            );
        let ctx = h.ctx.clone();
        h.state_mut().apply_fonts(&ctx);
        h.state_mut().set_theme(theme);
        h.state().apply_theme(&ctx);
        h.state_mut().view.focus();
        let mut stage = Self {
            h,
            root,
            film: None,
            crop: None,
        };
        stage.settle();
        Ok(stage)
    }

    /// Lets the threads (pictures, bibliography, index) finish, without filming.
    fn settle(&mut self) {
        for _ in 0..15 {
            self.h.step();
            std::thread::sleep(Duration::from_millis(40));
        }
    }

    /// The window as it is now, without the harness's edge.
    fn picture(&mut self) -> Result<image::RgbaImage> {
        let img = self.h.render()?;
        let edge = (EDGE * SCALE) as u32;
        let (w, h) = (img.width() - 2 * edge, img.height() - 2 * edge);
        Ok(image::imageops::crop_imm(&img, edge, edge, w, h).to_image())
    }

    fn start(&mut self, out: PathBuf) -> Result {
        let img = self.picture()?;
        let encoder = Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "rawvideo"])
            .args(["-pix_fmt", "rgba", "-r", &FPS.to_string()])
            .args(["-s", &format!("{}x{}", img.width(), img.height())])
            .args(["-i", "-", "-c:v", "libx264", "-preset", "medium"])
            .args(["-crf", "24", "-tune", "animation"])
            .args(["-vf", "scale=out_color_matrix=bt709:out_range=tv"])
            .args(["-pix_fmt", "yuv420p", "-colorspace", "bt709"])
            .args(["-color_primaries", "bt709", "-color_trc", "bt709"])
            .args(["-movflags", "+faststart"])
            .arg(out.with_extension("mp4"))
            .stdin(Stdio::piped())
            .spawn()?;
        self.film = Some(Film {
            encoder,
            frames: 0,
            keys: Vec::new(),
            out,
            last: (self.h.output().shapes.clone(), img.into_raw()),
        });
        Ok(())
    }

    fn frame(&mut self) -> Result {
        self.h.step();
        let shown = self.film.as_ref().map(|f| &f.last.0);
        if shown.is_some_and(|s| *s != self.h.output().shapes) {
            let img = self.picture()?;
            let Some(film) = &mut self.film else {
                return Ok(());
            };
            film.last = (self.h.output().shapes.clone(), img.into_raw());
        }
        if let Some(film) = &mut self.film {
            if let Some(pipe) = &mut film.encoder.stdin {
                pipe.write_all(&film.last.1)?;
            }
            film.frames += 1;
        }
        Ok(())
    }

    fn wait(&mut self, seconds: f32) -> Result {
        for _ in 0..(seconds * FPS as f32) as usize {
            self.frame()?;
        }
        Ok(())
    }

    /// Types as a person does: a little unevenly, slower after a word.
    fn write(&mut self, text: &str) -> Result {
        for (i, c) in text.chars().enumerate() {
            self.h.event(Event::Text(c.to_string()));
            let frames = match c {
                '.' | ',' | ':' => 5,
                ' ' => 2,
                _ => 1 + (i * 7 % 5) / 3,
            };
            for _ in 0..frames {
                self.frame()?;
            }
        }
        Ok(())
    }

    fn press(&mut self, modifiers: Modifiers, key: Key, shown: &str) -> Result {
        if let Some(film) = &mut self.film {
            film.keys.push((film.frames, shown.to_owned()));
        }
        self.h.key_press_modifiers(modifiers, key);
        self.wait(0.25)
    }

    fn enter(&mut self) -> Result {
        self.h.key_press(Key::Enter);
        self.wait(0.3)
    }

    fn select(&mut self, block: usize, from: usize, to: usize) {
        let blocks = self.h.state().view.editor.doc().blocks();
        let Some(id) = blocks.get(block).map(|b| b.id) else {
            return;
        };
        self.h.state_mut().view.editor.set_selection(Selection {
            anchor: Pos::new(id, from),
            head: Pos::new(id, to),
        });
        self.h.step();
    }

    /// Opens the version history of the field notes, at the version of the day before.
    fn earlier(&mut self) -> Result {
        let doc = self.root.join(NOTES);
        let dir = self.root.with_extension("versions");
        let kept = feuillet_store::History::new(dir.clone());
        let earlier = SystemTime::now() - Duration::from_secs(26 * 3600);
        kept.take(&doc, EARLIER, earlier)?;
        self.h.state_mut().set_history(dir);
        self.settle();
        self.press(CTRL | Modifiers::SHIFT, Key::Y, "")?;
        self.settle();
        self.press(Modifiers::NONE, Key::ArrowDown, "")?;
        self.settle();
        Ok(())
    }

    /// Clicks the button or the field with this label.
    fn click(&mut self, label: &'static str) {
        self.h.get_by_label(feuillet_core::i18n::tr(label)).click();
        self.settle();
    }

    /// The caret at the end of the document.
    fn end(&mut self) {
        self.h.key_press_modifiers(CTRL, Key::End);
        self.settle();
    }

    fn still(&mut self, out: &Path) -> Result {
        let mut img = self.picture()?;
        if let Some(part) = self.crop {
            let [x, y, w, h] = part.map(|v| (v * SCALE) as u32);
            img = image::imageops::crop_imm(&img, x, y, w, h).to_image();
        }
        let png = self.root.with_extension("png");
        img.save(&png)?;
        let webp = out.with_extension("webp");
        let done = Command::new("cwebp")
            .args(["-quiet", "-preset", "text", "-q", "88", "-m", "6"])
            .arg(&png)
            .arg("-o")
            .arg(&webp)
            .status()?;
        if !done.success() {
            return Err("cwebp failed".into());
        }
        println!("{}", webp.display());
        Ok(())
    }

    /// Ends the film: its last frame as a still, and its keys.
    fn cut(&mut self) -> Result {
        let Some(mut film) = self.film.take() else {
            return Ok(());
        };
        drop(film.encoder.stdin.take());
        if !film.encoder.wait()?.success() {
            return Err("ffmpeg failed".into());
        }
        let time = |frame: usize| {
            let ms = frame * 1000 / FPS;
            format!(
                "00:{:02}:{:02}.{:03}",
                ms / 60000,
                ms / 1000 % 60,
                ms % 1000
            )
        };
        let mut vtt = String::from("WEBVTT\n");
        for (i, (at, keys)) in film.keys.iter().enumerate() {
            let next = film.keys.get(i + 1).map_or(film.frames, |k| k.0);
            let end = (at + FPS * 8 / 5).min(next);
            write!(vtt, "\n{} --> {}\n{keys}\n", time(*at), time(end))?;
        }
        // The keys are the same in both themes: one file.
        let name = film.out.to_string_lossy();
        let name = name.trim_end_matches("-light").trim_end_matches("-dark");
        fs::write(format!("{name}.vtt"), vtt)?;
        println!("{}: {} s", film.out.display(), film.frames / FPS);
        self.still(&film.out)
    }
}

/// A page from nothing: Markdown shortcuts, the `/` menu, a checklist, a formula, focus mode.
fn write(s: &mut Stage, out: PathBuf) -> Result {
    s.press(CTRL, Key::N, "Ctrl N")?;
    s.press(Modifiers::NONE, Key::F9, "F9")?;
    s.settle();
    s.start(out)?;
    s.wait(0.6)?;
    s.write("# A morning in the vineyard")?;
    s.enter()?;
    s.write("The rows near the river ripen **first**. The leaves there are ==two weeks ahead==, and already turning.")?;
    s.wait(0.4)?;
    s.enter()?;
    s.press(Modifiers::NONE, Key::Slash, "/")?;
    s.write("/")?;
    s.wait(1.1)?;
    s.write("call")?;
    s.wait(0.7)?;
    s.enter()?;
    s.write("Ask the grower when the lower rows were pruned.")?;
    s.enter()?;
    s.enter()?;
    s.write("[] Measure twenty leaves")?;
    s.enter()?;
    s.write("Photograph the south side")?;
    s.press(CTRL, Key::Enter, "Ctrl Enter")?;
    s.wait(0.5)?;
    s.enter()?;
    s.enter()?;
    s.write("If growth stays steady, $h(t) = h_0 e^{kt}$ gives the height at harvest.")?;
    s.wait(1.0)?;
    s.press(Modifiers::NONE, Key::F8, "F8")?;
    s.wait(1.8)?;
    s.press(Modifiers::NONE, Key::F8, "F8")?;
    s.wait(2.5)?;
    s.cut()
}

/// Ideas put down as a map, moved, then seen as the page they are.
fn map(s: &mut Stage, out: PathBuf) -> Result {
    s.press(CTRL, Key::N, "Ctrl N")?;
    s.press(Modifiers::NONE, Key::F9, "F9")?;
    s.settle();
    s.start(out)?;
    s.wait(0.6)?;
    s.press(CTRL, Key::M, "Ctrl M")?;
    s.wait(0.5)?;
    s.write("Two plots, one summer")?;
    s.press(Modifiers::NONE, Key::Tab, "Tab")?;
    s.write("Why the south grows faster")?;
    s.press(Modifiers::NONE, Key::Enter, "Enter")?;
    s.write("What we measured")?;
    s.press(Modifiers::NONE, Key::Tab, "Tab")?;
    s.write("Height, every week")?;
    s.press(Modifiers::NONE, Key::Enter, "Enter")?;
    s.write("Light under the leaves")?;
    s.press(Modifiers::NONE, Key::Enter, "Enter")?;
    s.press(Modifiers::NONE, Key::Enter, "Enter")?;
    s.write("The question")?;
    s.wait(0.7)?;
    s.press(Modifiers::ALT, Key::ArrowUp, "Alt ↑")?;
    s.wait(0.5)?;
    s.press(Modifiers::ALT, Key::ArrowUp, "Alt ↑")?;
    s.wait(1.4)?;
    s.press(CTRL, Key::M, "Ctrl M")?;
    s.wait(2.2)?;
    s.press(CTRL, Key::M, "Ctrl M")?;
    s.wait(3.0)?;
    s.cut()
}

/// A link typed, followed, and seen from the other side.
fn wiki(s: &mut Stage, out: PathBuf) -> Result {
    s.end();
    s.start(out)?;
    s.wait(0.5)?;
    s.enter()?;
    s.write("See also [[")?;
    s.wait(1.0)?;
    s.write("fie")?;
    s.wait(0.7)?;
    s.enter()?;
    s.wait(0.6)?;
    s.press(Modifiers::NONE, Key::ArrowLeft, "←")?;
    s.press(Modifiers::ALT, Key::Enter, "Alt Enter")?;
    s.wait(1.4)?;
    s.press(CTRL | Modifiers::SHIFT, Key::L, "Ctrl Shift L")?;
    s.wait(2.2)?;
    s.press(Modifiers::ALT, Key::ArrowLeft, "Alt ←")?;
    s.wait(1.2)?;
    s.press(CTRL, Key::P, "Ctrl P")?;
    s.wait(0.5)?;
    s.write("tour")?;
    s.wait(0.8)?;
    s.enter()?;
    s.wait(2.5)?;
    s.cut()
}

/// An equation with its number, a reference to it, and a citation.
fn science(s: &mut Stage, out: PathBuf) -> Result {
    s.press(Modifiers::NONE, Key::F9, "F9")?;
    s.end();
    s.start(out)?;
    s.wait(0.5)?;
    s.enter()?;
    s.write("$$")?;
    s.enter()?;
    s.write("t = \\frac{\\bar{x} - \\mu}{s / \\sqrt{n}}")?;
    s.wait(1.2)?;
    s.press(CTRL, Key::Enter, "Ctrl Enter")?;
    s.wait(0.6)?;
    s.write("This is the test of @stu")?;
    s.wait(1.0)?;
    s.enter()?;
    s.write(", made for samples as small as ours.")?;
    s.wait(3.0)?;
    s.cut()
}

fn main() -> Result {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().ok_or("site_shots OUT [NAME...]")?);
    fs::create_dir_all(&out)?;
    let wanted: Vec<String> = args.collect();
    let language = std::env::var("FEUILLET_SHOT_LANGUAGE").unwrap_or_else(|_| "en".to_owned());
    feuillet_gui::i18n::use_language(None, Some(&language));

    const TOUR: &str = "A tour of Feuillet.md";
    let wide = [960.0, 600.0];
    type Scene = (
        &'static str,
        [f32; 2],
        &'static str,
        fn(&mut Stage, PathBuf) -> Result,
    );
    let scenes: [Scene; 22] = [
        ("write", [860.0, 600.0], NOTES, write),
        ("map", [860.0, 480.0], NOTES, map),
        ("wiki", [860.0, 540.0], "Growth model.md", wiki),
        ("science", [720.0, 440.0], "Growth model.md", science),
        ("card-page", [560.0, 640.0], NOTES, |s, out| {
            s.press(CTRL, Key::N, "")?;
            s.press(Modifiers::NONE, Key::F9, "")?;
            s.write("# Vineyard visit")?;
            s.enter()?;
            s.write("The river rows ripen first.")?;
            s.enter()?;
            s.write("/")?;
            s.settle();
            s.crop = Some([44.0, 28.0, 368.0, 230.0]);
            s.still(&out)
        }),
        ("card-file", [440.0, 480.0], NOTES, |s, out| {
            s.press(Modifiers::NONE, Key::F9, "")?;
            s.press(CTRL, Key::Slash, "")?;
            s.settle();
            s.crop = Some([46.0, 150.0, 368.0, 230.0]);
            s.still(&out)
        }),
        ("card-map", [660.0, 420.0], NOTES, |s, out| {
            s.press(CTRL, Key::N, "")?;
            s.press(Modifiers::NONE, Key::F9, "")?;
            s.press(CTRL, Key::M, "")?;
            s.write("Leaves")?;
            s.press(Modifiers::NONE, Key::Tab, "")?;
            s.write("What we saw")?;
            s.press(Modifiers::NONE, Key::Enter, "")?;
            s.write("Why it matters")?;
            s.press(Modifiers::NONE, Key::Enter, "")?;
            s.write("What is next")?;
            s.settle();
            s.crop = Some([256.0, 153.0, 368.0, 230.0]);
            s.still(&out)
        }),
        (
            "card-science",
            [440.0, 480.0],
            "Growth model.md",
            |s, out| {
                s.press(Modifiers::NONE, Key::F9, "")?;
                s.end();
                s.enter()?;
                s.write("$$")?;
                s.enter()?;
                s.write("t = \\frac{\\bar{x} - \\mu}{s / \\sqrt{n}}")?;
                s.press(CTRL, Key::Enter, "")?;
                s.write("The test of @stu")?;
                s.settle();
                s.enter()?;
                s.write(".")?;
                s.settle();
                s.crop = Some([46.0, 121.0, 368.0, 230.0]);
                s.still(&out)
            },
        ),
        ("card-export", [660.0, 420.0], NOTES, |s, out| {
            s.press(CTRL, Key::P, "")?;
            s.write("export")?;
            s.settle();
            s.crop = Some([78.0, 46.0, 368.0, 230.0]);
            s.still(&out)
        }),
        ("card-history", wide, NOTES, |s, out| {
            s.earlier()?;
            s.crop = Some([322.0, 255.0, 368.0, 230.0]);
            s.still(&out)
        }),
        ("card-assistant", wide, NOTES, |s, out| {
            s.press(CTRL, Key::Comma, "")?;
            s.settle();
            s.click("Writing assistant");
            s.crop = Some([372.0, 122.0, 368.0, 230.0]);
            s.still(&out)
        }),
        ("card-languages", [760.0, 760.0], NOTES, |s, out| {
            s.press(CTRL, Key::Comma, "")?;
            s.settle();
            s.click("Language of the interface");
            s.crop = Some([114.0, 362.0, 368.0, 230.0]);
            s.still(&out)
        }),
        ("palette", [760.0, 420.0], NOTES, |s, out| {
            s.press(CTRL, Key::P, "")?;
            s.write("export")?;
            s.settle();
            s.still(&out)
        }),
        ("slash", [640.0, 600.0], NOTES, |s, out| {
            s.press(CTRL, Key::N, "")?;
            s.press(Modifiers::NONE, Key::F9, "")?;
            s.write("# Vineyard visit")?;
            s.enter()?;
            s.write("The rows near the river ripen first.")?;
            s.enter()?;
            s.write("/")?;
            s.settle();
            s.still(&out)
        }),
        ("toolbar", [760.0, 260.0], NOTES, |s, out| {
            s.press(Modifiers::NONE, Key::F9, "")?;
            s.select(2, 4, 17);
            s.settle();
            s.still(&out)
        }),
        ("focus", wide, TOUR, |s, out| {
            s.press(Modifiers::NONE, Key::F9, "")?;
            s.select(1, 20, 20);
            s.press(Modifiers::NONE, Key::F8, "")?;
            s.settle();
            s.still(&out)
        }),
        ("search", wide, NOTES, |s, out| {
            s.press(CTRL | Modifiers::SHIFT, Key::F, "")?;
            s.write("leaves")?;
            s.settle();
            s.still(&out)
        }),
        ("properties", wide, "Growth model.md", |s, out| {
            s.press(CTRL | Modifiers::SHIFT, Key::I, "")?;
            s.settle();
            s.still(&out)
        }),
        ("backlinks", wide, NOTES, |s, out| {
            s.press(CTRL | Modifiers::SHIFT, Key::L, "")?;
            s.settle();
            s.still(&out)
        }),
        ("history", wide, NOTES, |s, out| {
            s.earlier()?;
            s.still(&out)
        }),
        ("settings", wide, TOUR, |s, out| {
            s.press(CTRL, Key::Comma, "")?;
            s.settle();
            s.still(&out)
        }),
        ("source", [960.0, 640.0], TOUR, |s, out| {
            s.press(CTRL, Key::Slash, "")?;
            s.settle();
            s.still(&out)
        }),
    ];
    let make = |name: &str| wanted.is_empty() || wanted.iter().any(|w| w == name);
    for (name, size, open, act) in scenes {
        for theme in [Theme::Light, Theme::Dark] {
            if make(name) || make(&format!("{name}-{}", theme.key())) {
                let dir = tempfile::tempdir()?;
                let mut stage = Stage::new(dir.path(), theme, size, Some(open))?;
                act(&mut stage, out.join(format!("{name}-{}", theme.key())))?;
            }
        }
    }
    if make("themes") {
        for theme in Theme::ALL.into_iter().filter(|t| *t != Theme::System) {
            let dir = tempfile::tempdir()?;
            let mut stage = Stage::new(dir.path(), theme, [960.0, 640.0], Some(TOUR))?;
            stage.still(&out.join(format!("theme-{}", theme.key())))?;
        }
    }
    Ok(())
}
