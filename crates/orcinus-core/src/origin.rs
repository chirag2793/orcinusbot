use serde::{Deserialize, Serialize};
use thiserror::Error;
use url::{Host, Url};

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum OriginError {
    #[error("invalid origin URL: {0}")]
    InvalidUrl(String),
    #[error("unsupported or insecure scheme `{0}`")]
    UnsupportedScheme(String),
    #[error("userinfo not permitted in origin")]
    UserinfoForbidden,
    #[error("invalid or non-canonical host: {0}")]
    InvalidHost(String),
}

/// Canonical `(scheme, punycode_host, port)` origin (`R5` / `SC-005`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NormalizedOrigin {
    scheme: String,
    host: String,
    port: u16,
    canonical: String,
}

impl NormalizedOrigin {
    #[must_use]
    pub fn scheme(&self) -> &str {
        &self.scheme
    }

    #[must_use]
    pub fn host(&self) -> &str {
        &self.host
    }

    #[must_use]
    pub const fn port(&self) -> u16 {
        self.port
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.canonical
    }
}

/// Normalizes an origin or page URL to canonical `(scheme, punycode_host, effective_port)`.
///
/// Rejects control characters, whitespace, backslashes in authority, userinfo (`@`),
/// non-`http`/`https` schemes, invalid DNS/punycode labels, and trailing-dot FQDNs.
pub fn normalize_origin(raw: &str) -> Result<NormalizedOrigin, OriginError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
        || trimmed.len() > 2048
    {
        return Err(OriginError::InvalidUrl(
            "empty, oversized, or control chars".into(),
        ));
    }
    // Reject backslash authority confusion (`https://allowed.com\@evil.com`) and
    // Unicode compatibility confusable folds (e.g. fullwidth `ｌ` -> `l`) that bypass punycode.
    if let Some((_, after_scheme)) = trimmed.split_once("://") {
        let authority = after_scheme
            .split(&['/', '?', '#'][..])
            .next()
            .unwrap_or(after_scheme);
        if authority.contains('\\') || authority.contains('@') {
            return Err(OriginError::UserinfoForbidden);
        }
        let raw_host = if authority.starts_with('[') {
            authority
        } else {
            authority.split(':').next().unwrap_or(authority)
        };
        for label in raw_host.split('.') {
            if !label.is_ascii() {
                let ascii = idna::domain_to_ascii_strict(label)
                    .map_err(|e| OriginError::InvalidHost(format!("{label}: {e:?}")))?;
                if !ascii.to_ascii_lowercase().starts_with("xn--") {
                    return Err(OriginError::InvalidHost(format!(
                        "unicode compatibility homograph label rejected: {label}"
                    )));
                }
            }
        }
    }

    let url = Url::parse(trimmed).map_err(|e| OriginError::InvalidUrl(e.to_string()))?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(OriginError::UserinfoForbidden);
    }

    let scheme = url.scheme().to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return Err(OriginError::UnsupportedScheme(scheme));
    }

    let port = url
        .port_or_known_default()
        .ok_or_else(|| OriginError::UnsupportedScheme(scheme.clone()))?;

    let host_str = match url.host() {
        Some(Host::Domain(dom)) => {
            if dom.is_empty() || dom.ends_with('.') {
                return Err(OriginError::InvalidHost(dom.to_string()));
            }
            let ascii = idna::domain_to_ascii_strict(dom)
                .map_err(|e| OriginError::InvalidHost(format!("{dom}: {e:?}")))?;
            if ascii.is_empty() || ascii.ends_with('.') {
                return Err(OriginError::InvalidHost(ascii));
            }
            ascii.to_ascii_lowercase()
        }
        Some(Host::Ipv4(ip)) => ip.to_string(),
        Some(Host::Ipv6(ip)) => format!("[{ip}]"),
        None => return Err(OriginError::InvalidHost("missing host".into())),
    };

    let canonical = format!("{scheme}://{host_str}:{port}");
    Ok(NormalizedOrigin {
        scheme,
        host: host_str,
        port,
        canonical,
    })
}

/// Strictly compares a bound grant origin against an observed candidate origin/URL (`R5` / `SC-005`).
#[must_use]
pub fn origin_matches(bound_origin: &str, candidate_origin: &str) -> bool {
    let Ok(bound) = normalize_origin(bound_origin) else {
        return false;
    };
    let Ok(candidate) = normalize_origin(candidate_origin) else {
        return false;
    };
    bound == candidate
}
