//! OAuth 2.1 PKCE (`S256`), constant-time `state` verification, and exact redirect URI checks (`R2` / `FR-003`).

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, Utc};
use oauth2::{CsrfToken, PkceCodeChallenge as OAuth2PkceChallenge};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use url::Url;
use zeroize::Zeroizing;

use crate::error::McpError;

/// PKCE (`S256`) code verifier and challenge pair.
///
/// The verifier is held in [`Zeroizing`] memory and redacted in [`fmt::Debug`].
#[derive(Clone)]
pub struct PkceChallenge {
    verifier: Zeroizing<String>,
    pub challenge: String,
    pub method: &'static str,
}

impl fmt::Debug for PkceChallenge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PkceChallenge")
            .field("verifier", &"[REDACTED]")
            .field("challenge", &self.challenge)
            .field("method", &self.method)
            .finish()
    }
}

impl PkceChallenge {
    /// Generates a cryptographically random PKCE verifier and its `S256` challenge.
    #[must_use]
    pub fn generate_s256() -> Self {
        let (challenge, verifier) = OAuth2PkceChallenge::new_random_sha256();
        let verifier_z = Zeroizing::new(verifier.into_secret());
        Self {
            verifier: verifier_z,
            challenge: challenge.as_str().to_string(),
            method: "S256",
        }
    }

    /// Exposes the PKCE verifier strictly for the token exchange request body.
    #[must_use]
    pub fn verifier(&self) -> &str {
        &self.verifier
    }

    /// Computes the RFC 7636 `S256` code challenge (`BASE64URL_NO_PAD(SHA256(verifier))`).
    #[must_use]
    pub fn compute_s256_challenge(verifier: &str) -> String {
        let digest = Sha256::digest(verifier.as_bytes());
        URL_SAFE_NO_PAD.encode(digest)
    }
}

/// Pending OAuth 2.1 authorization request state held server-side across the redirect roundtrip.
#[derive(Clone)]
pub struct OAuthPendingAuth {
    state: Zeroizing<String>,
    pub pkce: PkceChallenge,
    pub redirect_uri: String,
    pub scopes: Vec<String>,
    pub created_at: DateTime<Utc>,
}

impl fmt::Debug for OAuthPendingAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OAuthPendingAuth")
            .field("state", &"[REDACTED]")
            .field("pkce", &self.pkce)
            .field("redirect_uri", &self.redirect_uri)
            .field("scopes", &self.scopes)
            .field("created_at", &self.created_at)
            .finish()
    }
}

impl OAuthPendingAuth {
    /// Creates a fresh pending OAuth state with random CSPRNG `state` and PKCE `S256`.
    pub fn new(
        redirect_uri: impl Into<String>,
        scopes: Vec<String>,
        now: DateTime<Utc>,
    ) -> Result<Self, McpError> {
        let redirect_uri = redirect_uri.into();
        validate_redirect_uri(&redirect_uri)?;
        let csrf = CsrfToken::new_random();
        Ok(Self {
            state: Zeroizing::new(csrf.into_secret()),
            pkce: PkceChallenge::generate_s256(),
            redirect_uri,
            scopes,
            created_at: now,
        })
    }

    /// Returns the CSRF `state` token to attach to the authorization URL.
    #[must_use]
    pub fn state(&self) -> &str {
        &self.state
    }
}

/// OAuth 2.1 authorization callback parameters received from the redirect endpoint.
#[derive(Clone)]
pub struct OAuthCallback {
    pub code: Zeroizing<String>,
    pub state: String,
    pub redirect_uri: String,
}

impl fmt::Debug for OAuthCallback {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OAuthCallback")
            .field("code", &"[REDACTED]")
            .field("state", &"[REDACTED]")
            .field("redirect_uri", &self.redirect_uri)
            .finish()
    }
}

/// Validates a redirect URI (valid `https` or loopback `http`, no fragment).
pub fn validate_redirect_uri(raw: &str) -> Result<Url, McpError> {
    let parsed = Url::parse(raw)
        .map_err(|_| McpError::OAuth("invalid redirect_uri".into()))?;
    if parsed.fragment().is_some() {
        return Err(McpError::OAuth(
            "redirect_uri must not contain a URI fragment".into(),
        ));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| McpError::OAuth("redirect_uri missing host".into()))?;
    let is_loopback = matches!(host, "localhost" | "127.0.0.1" | "[::1]" | "::1");
    if parsed.scheme() != "https" && !(parsed.scheme() == "http" && is_loopback) {
        return Err(McpError::OAuth(
            "redirect_uri must use https (or http only for loopback)".into(),
        ));
    }
    Ok(parsed)
}

/// Builds an OAuth 2.1 authorization URL with `PKCE S256` and CSPRNG `state`.
pub fn build_authorization_url(
    authorization_url: &str,
    client_id: &str,
    redirect_uri: &str,
    scopes: &[String],
    now: DateTime<Utc>,
) -> Result<(Url, OAuthPendingAuth), McpError> {
    if client_id.trim().is_empty() {
        return Err(McpError::OAuth("client_id must be non-empty".into()));
    }
    let mut auth_url = Url::parse(authorization_url)
        .map_err(|_| McpError::OAuth("invalid authorization_url".into()))?;
    let pending = OAuthPendingAuth::new(redirect_uri, scopes.to_vec(), now)?;

    {
        let mut qp = auth_url.query_pairs_mut();
        qp.append_pair("response_type", "code");
        qp.append_pair("client_id", client_id);
        qp.append_pair("redirect_uri", &pending.redirect_uri);
        if !scopes.is_empty() {
            qp.append_pair("scope", &scopes.join(" "));
        }
        qp.append_pair("state", pending.state());
        qp.append_pair("code_challenge", &pending.pkce.challenge);
        qp.append_pair("code_challenge_method", pending.pkce.method);
    }

    Ok((auth_url, pending))
}

/// Verifies OAuth callback parameters:
/// - constant-time `state` equality using [`subtle::ConstantTimeEq`]
/// - exact `redirect_uri` equality (prevents redirect hijack / open redirect)
/// - non-empty authorization code.
pub fn verify_oauth_callback(
    pending: &OAuthPendingAuth,
    callback: &OAuthCallback,
) -> Result<(), McpError> {
    if !bool::from(pending.state.as_bytes().ct_eq(callback.state.as_bytes())) {
        return Err(McpError::OAuthStateMismatch);
    }
    if pending.redirect_uri != callback.redirect_uri {
        return Err(McpError::OAuthRedirectMismatch);
    }
    if callback.code.trim().is_empty() {
        return Err(McpError::OAuth("empty authorization code".into()));
    }
    Ok(())
}
