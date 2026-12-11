//! Tells the person when a newer release exists. It only informs: the server never downloads or
//! installs anything itself. Off unless `UGGLA_UPDATE_CHECK=on`, because it makes a request to
//! the release site and a self-hosted server should not do that without being told to.
//!
//! The release site publishes a small JSON manifest, `{"version", "url", "notes"}`.
//! `UGGLA_UPDATE_URL` overrides where it is read from.

use std::cmp::Ordering;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

const DEFAULT_URL: &str =
    "https://github.com/chirag2793/uggla/releases/latest/download/latest.json";
/// How long an answer is reused, so a page load never costs a request.
const FRESH_FOR: Duration = Duration::from_secs(6 * 60 * 60);
/// After a failed check, how long to wait before trying again.
const RETRY_AFTER: Duration = Duration::from_secs(15 * 60);
const FETCH_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_MANIFEST_BYTES: usize = 64 * 1024;
const MAX_NOTES_CHARS: usize = 4_000;

#[derive(Debug, Deserialize)]
struct Manifest {
    version: String,
    url: String,
    #[serde(default)]
    notes: String,
}

/// A parsed `MAJOR.MINOR.PATCH[-pre.release]` version.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Version {
    core: [u64; 3],
    pre: Vec<String>,
}

impl Version {
    fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim().trim_start_matches('v');
        let raw = raw.split('+').next().unwrap_or(raw);
        let (core, pre) = match raw.split_once('-') {
            Some((core, pre)) => (core, pre.split('.').map(str::to_string).collect()),
            None => (raw, Vec::new()),
        };
        let mut parts = core.split('.');
        let mut next = || parts.next()?.parse::<u64>().ok();
        let version = Self {
            core: [next()?, next()?, next()?],
            pre,
        };
        parts.next().is_none().then_some(version)
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.core.cmp(&other.core).then_with(|| {
            // A release is newer than any of its pre-releases.
            match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => compare_pre(&self.pre, &other.pre),
            }
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_pre(a: &[String], b: &[String]) -> Ordering {
    for (x, y) in a.iter().zip(b) {
        let order = match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(x), Ok(y)) => x.cmp(&y),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            (Err(_), Err(_)) => x.cmp(y),
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    a.len().cmp(&b.len())
}

/// Whether `candidate` is a newer version than `current`. A version that cannot be read is
/// never reported as newer.
#[must_use]
pub fn is_newer(current: &str, candidate: &str) -> bool {
    match (Version::parse(current), Version::parse(candidate)) {
        (Some(current), Some(candidate)) => candidate > current,
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdateStatus {
    /// Whether the check is turned on at all.
    pub enabled: bool,
    pub current: String,
    pub available: bool,
    pub latest: Option<String>,
    /// Release notes, plain text.
    pub notes: Option<String>,
    /// Where to read about the release and get it.
    pub url: Option<String>,
    /// Set when the last check could not reach the release site.
    pub check_failed: bool,
}

pub struct UpdateChecker {
    url: Option<String>,
    current: String,
    /// TLS 1.3 like every other outbound call. `None` if it could not be built.
    client: Option<reqwest::Client>,
    cache: Mutex<Option<(Instant, UpdateStatus)>>,
}

impl UpdateChecker {
    #[must_use]
    pub fn disabled() -> Self {
        Self::build(None, env!("CARGO_PKG_VERSION"))
    }

    /// Checks `url` for releases newer than `current`.
    #[must_use]
    pub fn new(url: impl Into<String>, current: &str) -> Self {
        Self::build(Some(url.into()), current)
    }

    /// Reads `UGGLA_UPDATE_CHECK` (`on` to enable) and `UGGLA_UPDATE_URL`.
    #[must_use]
    pub fn from_env() -> Self {
        let on = std::env::var("UGGLA_UPDATE_CHECK")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "on" | "1" | "true"));
        if !on {
            return Self::disabled();
        }
        let url = std::env::var("UGGLA_UPDATE_URL")
            .ok()
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty())
            .unwrap_or_else(|| DEFAULT_URL.to_string());
        Self::new(url, env!("CARGO_PKG_VERSION"))
    }

    fn build(url: Option<String>, current: &str) -> Self {
        Self {
            url,
            current: current.to_string(),
            client: uggla_llm::adapters::tls13_http_client().ok(),
            cache: Mutex::new(None),
        }
    }

    fn base_status(&self, enabled: bool) -> UpdateStatus {
        UpdateStatus {
            enabled,
            current: self.current.clone(),
            available: false,
            latest: None,
            notes: None,
            url: None,
            check_failed: false,
        }
    }

    /// The current answer: from the cache while fresh, else from the release site.
    pub async fn status(&self) -> UpdateStatus {
        let Some(url) = &self.url else {
            return self.base_status(false);
        };
        let mut cache = self.cache.lock().await;
        if let Some((at, status)) = cache.as_ref() {
            let ttl = if status.check_failed {
                RETRY_AFTER
            } else {
                FRESH_FOR
            };
            if at.elapsed() < ttl {
                return status.clone();
            }
        }
        let status = match self.fetch(url).await {
            Some(manifest) => self.status_from(&manifest),
            None => {
                // Keep showing the last good answer while the site is unreachable.
                let mut status = cache
                    .as_ref()
                    .map_or_else(|| self.base_status(true), |(_, s)| s.clone());
                status.check_failed = true;
                status
            }
        };
        *cache = Some((Instant::now(), status.clone()));
        status
    }

    async fn fetch(&self, url: &str) -> Option<Manifest> {
        let response = self
            .client
            .as_ref()?
            .get(url)
            .timeout(FETCH_TIMEOUT)
            .header(
                reqwest::header::USER_AGENT,
                concat!("uggla-server/", env!("CARGO_PKG_VERSION")),
            )
            .send()
            .await
            .ok()?;
        if !response.status().is_success() {
            return None;
        }
        let bytes = response.bytes().await.ok()?;
        if bytes.len() > MAX_MANIFEST_BYTES {
            return None;
        }
        serde_json::from_slice(&bytes).ok()
    }

    fn status_from(&self, manifest: &Manifest) -> UpdateStatus {
        let mut status = self.base_status(true);
        // The link is shown to the person, so only a web address is accepted.
        let safe_url = manifest.url.starts_with("https://");
        if is_newer(&self.current, &manifest.version) && safe_url {
            status.available = true;
            status.latest = Some(manifest.version.trim().trim_start_matches('v').to_string());
            status.url = Some(manifest.url.clone());
            status.notes = Some(manifest.notes.chars().take(MAX_NOTES_CHARS).collect());
        }
        status
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_order_like_semver() {
        assert!(is_newer("0.1.0-beta.1", "0.1.0-beta.2"));
        assert!(is_newer("0.1.0-beta.2", "0.1.0-beta.10"));
        assert!(is_newer("0.1.0-beta.9", "0.1.0"));
        assert!(is_newer("0.1.0", "v0.1.1"));
        assert!(is_newer("0.9.0", "0.10.0"));
        assert!(is_newer("0.1.0-alpha", "0.1.0-beta"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.1.0-rc.1"));
        assert!(!is_newer("0.2.0", "0.1.9"));
    }

    #[test]
    fn unreadable_versions_are_never_newer() {
        for bad in ["", "latest", "1.2", "1.2.3.4", "a.b.c"] {
            assert!(!is_newer("0.1.0", bad), "{bad}");
            assert!(!is_newer(bad, "9.9.9"), "{bad}");
        }
    }

    #[tokio::test]
    async fn a_disabled_checker_makes_no_request_and_says_so() {
        let status = UpdateChecker::disabled().status().await;
        assert!(!status.enabled && !status.available);
    }

    #[test]
    fn only_a_web_link_and_a_newer_version_are_offered() {
        let checker = UpdateChecker::new("http://unused", "0.1.0-beta.1");
        let offer = |version: &str, url: &str| {
            checker.status_from(&Manifest {
                version: version.into(),
                url: url.into(),
                notes: "x".repeat(10_000),
            })
        };
        let ok = offer("0.1.0-beta.2", "https://example.com/r");
        assert!(ok.available && ok.latest.as_deref() == Some("0.1.0-beta.2"));
        assert_eq!(ok.notes.unwrap().chars().count(), MAX_NOTES_CHARS);
        assert!(!offer("0.1.0-beta.2", "javascript:alert(1)").available);
        assert!(!offer("0.1.0-beta.2", "http://example.com").available);
        assert!(!offer("0.1.0-beta.1", "https://example.com").available);
    }
}
