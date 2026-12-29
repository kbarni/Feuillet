//! Looking for a newer version of Feuillet: when the app starts, unless the settings turn that off, and when
//! the user asks. One request to GitHub, which says nothing of the user, the documents or the version in use
//! (`PRIVACY.md`). A newer version is only shown, with a link to its page: nothing is downloaded or installed.
//!
//! Adapted from craft-libs (`crates/update`), see `ATTRIBUTION.md`.
// Copyright (c) 2026 ArtCraft Team and the craft-libs contributors (MIT)

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use egui::{Context, Ui};
use semver::Version;

use crate::app::App;
use crate::i18n::tr;
use crate::web::Web;

/// The newest published version: GitHub leaves drafts and pre-releases out of it.
const LATEST: &str = "https://api.github.com/repos/kbarni/Feuillet/releases/latest";
const RELEASES: &str = "https://github.com/kbarni/Feuillet/releases";

/// Why the newest version isn't known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckError {
    /// GitHub answers a limited number of requests an hour from one address.
    RateLimited,
    Failed(String),
}

/// Asks for GitHub's description of the newest release. Waits for the answer.
pub type Source = Arc<dyn Fn() -> Result<String, CheckError> + Send + Sync>;

/// The source that asks GitHub.
pub fn github(web: Web) -> Source {
    Arc::new(move || web.github(LATEST))
}

/// A version newer than this one.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Release {
    version: Version,
    page: String,
}

#[derive(Debug, Default)]
enum State {
    #[default]
    Idle,
    Checking(Receiver<Result<Option<Release>, CheckError>>),
    UpToDate,
    Newer(Release),
    Failed(CheckError),
}

/// The check, and what it found.
#[derive(Default)]
pub struct Updates {
    /// `None` asks nothing (tests, the sample).
    source: Option<Source>,
    state: State,
}

impl std::fmt::Debug for Updates {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Updates")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

impl Updates {
    /// Asks for the newest version in a thread, unless one is asking already.
    fn check(&mut self, ctx: &Context) {
        let Some(source) = self.source.clone() else {
            return;
        };
        if matches!(self.state, State::Checking(_)) {
            return;
        }
        let (send, receive) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let found = source().and_then(|json| newer(&json, env!("CARGO_PKG_VERSION")));
            let _ = send.send(found);
            ctx.request_repaint();
        });
        self.state = State::Checking(receive);
    }

    /// Takes the answer, if it came.
    fn poll(&mut self) {
        let State::Checking(answer) = &self.state else {
            return;
        };
        self.state = match answer.try_recv() {
            Ok(Ok(Some(release))) => State::Newer(release),
            Ok(Ok(None)) => State::UpToDate,
            Ok(Err(e)) => State::Failed(e),
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => State::Failed(CheckError::Failed(String::new())),
        };
    }

    /// A link to the newer version, when there is one.
    fn link(&self, ui: &mut Ui) {
        if let State::Newer(r) = &self.state {
            let text = format!("{} {}", tr("New version available:"), r.version);
            ui.hyperlink_to(text, &r.page).on_hover_text(&r.page);
        }
    }

    /// The button that checks, and what the check found, in the window about the program.
    pub(crate) fn show(&mut self, ui: &mut Ui) {
        if self.source.is_none() {
            return;
        }
        let checking = matches!(self.state, State::Checking(_));
        let button = egui::Button::new(tr("Check for updates"));
        if ui.add_enabled(!checking, button).clicked() {
            self.check(ui.ctx());
        }
        match &self.state {
            State::Idle => {}
            State::Checking(_) => {
                ui.label(tr("Looking for a new version…"));
            }
            State::UpToDate => {
                ui.label(tr("This is the newest version."));
            }
            State::Newer(_) => self.link(ui),
            State::Failed(CheckError::RateLimited) => {
                ui.label(tr(
                    "GitHub answers no more requests for now. Try again later.",
                ));
            }
            State::Failed(CheckError::Failed(why)) => {
                ui.label(tr("Can't look for a new version."))
                    .on_hover_text(why);
            }
        }
    }
}

impl App {
    /// Where new versions are looked for, from now on.
    pub fn set_updates(&mut self, source: Source) {
        self.updates.source = Some(source);
    }

    /// Looks for a new version as the app starts, unless the user turned that off. Without preferences, where
    /// that choice is kept, it doesn't look.
    pub fn check_updates_at_start(&mut self, ctx: &Context) {
        if self.prefs().is_some_and(|p| !p.updates_off) {
            self.updates.check(ctx);
        }
    }

    pub(crate) fn poll_updates(&mut self) {
        self.updates.poll();
    }

    /// Looks for a new version because the user asks: the window about the program says what comes of it.
    pub(crate) fn check_updates(&mut self, ctx: &Context) {
        self.about.open();
        self.updates.check(ctx);
    }

    /// A new version, in the status bar: seen, but in nobody's way.
    pub(crate) fn update_status(&self, ui: &mut Ui) {
        self.updates.link(ui);
    }
}

/// The release GitHub describes in `json`, if it is newer than `running`. The answer is not trusted: only the
/// tag is used, when it is a version, and the page's address is made here.
fn newer(json: &str, running: &str) -> Result<Option<Release>, CheckError> {
    let failed = |e: &dyn std::fmt::Display| CheckError::Failed(e.to_string());
    let answer: serde_json::Value = serde_json::from_str(json).map_err(|e| failed(&e))?;
    let tag = answer["tag_name"].as_str().unwrap_or_default();
    let version = Version::parse(tag.strip_prefix('v').unwrap_or(tag)).map_err(|e| failed(&e))?;
    let running = Version::parse(running).map_err(|e| failed(&e))?;
    Ok(version.cmp_precedence(&running).is_gt().then(|| Release {
        page: format!("{RELEASES}/tag/{}", tag.replace('+', "%2B")),
        version,
    }))
}

#[cfg(test)]
mod tests {
    use super::newer;

    #[test]
    fn only_a_later_version_is_offered_and_its_page_is_ours() {
        let found = |tag: &str| {
            let json = format!(r#"{{"tag_name":"{tag}","html_url":"https://elsewhere.example/"}}"#);
            newer(&json, "1.9.0").map(|r| r.map(|r| r.page))
        };
        for tag in ["v1.9.0", "v1.8.9", "v1.9.0-rc.1", "v1.9.0+2"] {
            assert_eq!(found(tag), Ok(None), "{tag}");
        }
        let page = found("v1.10.0").ok().flatten().unwrap_or_default();
        assert!(page.starts_with(super::RELEASES) && page.ends_with("/v1.10.0"));
        for tag in ["", "nightly", "v2.0.0/../../../other"] {
            assert!(found(tag).is_err(), "{tag}");
        }
        assert!(newer("<html>", "1.9.0").is_err());
    }
}
