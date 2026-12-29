//! Fetching the pictures a document shows from the web, and asking GitHub for the newest version
//! (`update.rs`): with the writing assistant (`feuillet-ai`), the app's only network code. `PRIVACY.md` says what
//! a request reveals. Nothing is kept on disk, no cookie is stored, and no request says which document it
//! is for.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use ureq::tls::{RootCerts, TlsConfig};

use crate::update::CheckError;

/// What a request says it comes from.
const AGENT: &str = "Feuillet";
const TIMEOUT: Duration = Duration::from_secs(20);
/// The largest file fetched.
const MAX_FILE: u64 = 64 * 1024 * 1024;
/// The largest answer read from GitHub.
const MAX_ANSWER: u64 = 1024 * 1024;
/// What the files kept in memory may take together.
const MAX_KEPT: usize = 128 * 1024 * 1024;

/// Fetches files and keeps them in memory while the app runs. Clones share what they keep.
#[derive(Clone)]
pub struct Web {
    agent: ureq::Agent,
    kept: Arc<Mutex<HashMap<String, Arc<Vec<u8>>>>>,
}

impl std::fmt::Debug for Web {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Web")
    }
}

impl Default for Web {
    fn default() -> Self {
        // The system's own certificates decide which servers are trusted.
        let tls = TlsConfig::builder()
            .root_certs(RootCerts::PlatformVerifier)
            .unversioned_rustls_crypto_provider(Arc::new(
                rustls::crypto::aws_lc_rs::default_provider(),
            ))
            .build();
        let agent = ureq::Agent::config_builder()
            .user_agent(AGENT)
            .timeout_global(Some(TIMEOUT))
            .max_redirects(5)
            .tls_config(tls)
            .build()
            .new_agent();
        Self {
            agent,
            kept: Arc::default(),
        }
    }
}

impl Web {
    /// The file at `url` if it was fetched before; asks for nothing.
    pub fn kept(&self, url: &str) -> Option<Arc<Vec<u8>>> {
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.get(&address(url)?).cloned()
    }

    /// The file at `url`, fetched unless it is kept. Waits for the server.
    pub fn get(&self, url: &str) -> Option<Arc<Vec<u8>>> {
        if let Some(bytes) = self.kept(url) {
            return Some(bytes);
        }
        let url = address(url)?;
        let mut answer = self.agent.get(&url).call().ok()?;
        let bytes = answer
            .body_mut()
            .with_config()
            .limit(MAX_FILE)
            .read_to_vec()
            .ok()?;
        let bytes = Arc::new(bytes);
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let size: usize = kept.values().map(|b| b.len()).sum();
        if size + bytes.len() > MAX_KEPT {
            kept.clear();
        }
        kept.insert(url, Arc::clone(&bytes));
        Some(bytes)
    }

    /// GitHub's answer at `url`, an address of its API; HTTPS only, and nothing is kept. Waits for the server.
    pub(crate) fn github(&self, url: &str) -> Result<String, CheckError> {
        let failed = |e: ureq::Error| match e {
            ureq::Error::StatusCode(403 | 429) => CheckError::RateLimited,
            e => CheckError::Failed(e.to_string()),
        };
        let request = self
            .agent
            .get(url)
            .header("Accept", "application/vnd.github+json");
        let mut answer = request
            .config()
            .https_only(true)
            .build()
            .call()
            .map_err(failed)?;
        let body = answer.body_mut().with_config().limit(MAX_ANSWER);
        body.read_to_string().map_err(failed)
    }

    /// Fetches several files at once, before they are needed together. Waits for all of them.
    pub fn get_all(&self, urls: &[String]) {
        for some in urls.chunks(8) {
            std::thread::scope(|s| {
                for url in some {
                    s.spawn(|| self.get(url));
                }
            });
        }
    }
}

/// The address to ask for, when `url` is one on the web (`//host/…` is taken as HTTPS).
pub fn address(url: &str) -> Option<String> {
    if url.starts_with("//") {
        return Some(format!("https:{url}"));
    }
    let (scheme, rest) = url.split_once(':')?;
    let web = scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http");
    (web && rest.starts_with("//")).then(|| url.to_owned())
}
