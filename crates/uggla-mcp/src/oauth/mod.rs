//! OAuth 2.1 + PKCE, RFC 9728 discovery, CIMD, BYO OAuth config, Vault token storage,
//! and refresh -> `NeedsReauth` transition (`R2` / `FR-003` / `FR-012`).

pub mod cimd;
pub mod discovery;
pub mod pkce;

use std::fmt;

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use uggla_core::{ActorId, SubjectId};
use uggla_store::{ConnectorInstallRecord, ConnectorInstallState, NewAudit, OrgScope, audit};
use uggla_vault::{DekScope, SecretBytes, VaultService};
use uuid::Uuid;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::egress::ConnectorEgressGuard;
use crate::error::McpError;

pub use cimd::ClientIdMetadataDocument;
pub use discovery::{
    AuthorizationServerMetadata, ProtectedResourceMetadata, discover_authorization_server,
    discover_protected_resource,
};
pub use pkce::{
    OAuthCallback, OAuthPendingAuth, PkceChallenge, build_authorization_url, validate_redirect_uri,
    verify_oauth_callback,
};

#[derive(Serialize)]
struct OAuthAuditPayload<'a> {
    action: &'a str,
    install_id: Uuid,
    connector_id: &'a str,
    secret_id: Option<Uuid>,
}

/// Bring-your-own OAuth app configuration for self-hosted/local edition (`US5` / `FR-012`).
///
/// Client secrets are referenced strictly by `VaultService` UUID (`client_secret_id`)
/// and NEVER held as plaintext in database tables or configs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ByoOAuthConfig {
    pub client_id: String,
    pub client_secret_id: Option<Uuid>,
    pub redirect_uri: String,
}

/// OAuth access + refresh token bundle stored exclusively inside [`VaultService`].
///
/// Memory is zeroized on drop and [`fmt::Debug`] redacts all token fields.
#[derive(Clone, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct OAuthTokenBundle {
    pub access_token: String,
    pub refresh_token: Option<String>,
    #[zeroize(skip)]
    pub expires_at: Option<DateTime<Utc>>,
    pub scope: Vec<String>,
    /// The OAuth app the tokens were issued to, kept so they can be refreshed later without
    /// asking the person again. Absent for tokens pasted in by hand.
    #[serde(default)]
    #[zeroize(skip)]
    pub app: Option<OAuthAppRef>,
}

/// The OAuth app behind a token bundle. The client secret stays in the vault, by id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthAppRef {
    pub client_id: String,
    pub client_secret_id: Option<Uuid>,
    /// Whether the tokens belong to the whole organisation rather than one person.
    pub org_wide: bool,
}

impl OAuthTokenBundle {
    /// Whether the access token has expired, or will within `margin`. Tokens with no expiry
    /// never need refreshing.
    #[must_use]
    pub fn expires_within(&self, now: DateTime<Utc>, margin: Duration) -> bool {
        self.expires_at.is_some_and(|at| at <= now + margin)
    }
}

impl fmt::Debug for OAuthTokenBundle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OAuthTokenBundle")
            .field("access_token", &"[REDACTED]")
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "[REDACTED]"),
            )
            .field("expires_at", &self.expires_at)
            .field("scope", &self.scope)
            .finish()
    }
}

#[derive(Deserialize, Zeroize, ZeroizeOnDrop)]
struct RawTokenEndpointResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<i64>,
    #[serde(default)]
    scope: Option<String>,
}

/// Seals `bundle` into `uggla-vault` (never plaintext in DB), binds `token_secret_id`
/// onto `connector_installs`, transitions state to `Connected`, and logs a zero-PII audit event.
#[allow(clippy::too_many_arguments)]
pub async fn store_oauth_tokens(
    vault: &VaultService,
    scope: &dyn OrgScope,
    install_id: Uuid,
    connector_id: &str,
    origin_pattern: &str,
    bundle: &OAuthTokenBundle,
    key_scope: DekScope,
    actor: SubjectId,
    now: DateTime<Utc>,
) -> Result<Uuid, McpError> {
    let serialized = Zeroizing::new(
        serde_json::to_vec(bundle)
            .map_err(|e| McpError::OAuth(format!("serialize token bundle failed: {e}")))?,
    );
    let secret = SecretBytes::from_zeroizing(serialized);
    let handle = format!("connector:{connector_id}:{install_id}:{}", Uuid::new_v4());
    let meta = vault
        .put_secret(
            scope,
            &handle,
            "oauth_token_bundle",
            &secret,
            origin_pattern,
            key_scope,
            actor,
            now,
        )
        .await?;

    let updated = scope
        .connector_installs()
        .update_install_state(install_id, ConnectorInstallState::Connected, Some(meta.id))
        .await?;
    if !updated {
        return Err(McpError::InstallNotActive(format!(
            "connector install {install_id} not found"
        )));
    }

    let norm_now = audit::normalize_timestamp(now);
    let hmac = audit::scoped_payload_hmac(
        scope.audit(),
        &OAuthAuditPayload {
            action: "connector.oauth.connect",
            install_id,
            connector_id,
            secret_id: Some(meta.id),
        },
    )
    .await?;
    scope
        .audit()
        .append(NewAudit {
            id: None,
            actor_uuid: ActorId::from_uuid(actor.as_uuid()),
            action_class: "connector.oauth.connect".into(),
            payload_hmac: hmac,
            created_at: Some(norm_now),
        })
        .await?;

    Ok(meta.id)
}

/// Opens the sealed [`OAuthTokenBundle`] for `install` from `uggla-vault`.
pub async fn load_oauth_tokens(
    vault: &VaultService,
    scope: &dyn OrgScope,
    install: &ConnectorInstallRecord,
    actor: SubjectId,
    now: DateTime<Utc>,
) -> Result<OAuthTokenBundle, McpError> {
    let secret_id = install.token_secret_id.ok_or_else(|| {
        McpError::NeedsReauth("connector has no stored vault token_secret_id".into())
    })?;
    let (_meta, bytes) = vault
        .open_secret_by_id(scope, secret_id, actor, now)
        .await?;
    let bundle: OAuthTokenBundle = serde_json::from_slice(bytes.expose_bytes())
        .map_err(|e| McpError::OAuth(format!("corrupt token bundle in vault: {e}")))?;
    Ok(bundle)
}

/// Verifies the OAuth callback (`state`, `redirect_uri`), exchanges the authorization code +
/// PKCE verifier at `token_url` (guarded by `egress`), and returns the [`OAuthTokenBundle`].
#[allow(clippy::too_many_arguments)]
pub async fn exchange_authorization_code(
    vault: &VaultService,
    scope: &dyn OrgScope,
    client: &reqwest::Client,
    egress: &ConnectorEgressGuard,
    token_url: &str,
    client_id: &str,
    client_secret_id: Option<Uuid>,
    pending: &OAuthPendingAuth,
    callback: &OAuthCallback,
    actor: SubjectId,
    now: DateTime<Utc>,
) -> Result<OAuthTokenBundle, McpError> {
    verify_oauth_callback(pending, callback)?;
    let (validated_url, _) = egress.validate_url(token_url).await?;

    let mut client_secret_opt: Option<Zeroizing<String>> = None;
    if let Some(sec_id) = client_secret_id {
        let (_meta, sec_bytes) = vault.open_secret_by_id(scope, sec_id, actor, now).await?;
        let s = sec_bytes.expose_utf8()?.to_string();
        client_secret_opt = Some(Zeroizing::new(s));
    }

    // Built in its own scope: the serializer is not `Send` and must not live across an await.
    let body = {
        let mut form_ser = url::form_urlencoded::Serializer::new(String::new());
        form_ser
            .append_pair("grant_type", "authorization_code")
            .append_pair("code", callback.code.as_str())
            .append_pair("redirect_uri", pending.redirect_uri.as_str())
            .append_pair("client_id", client_id)
            .append_pair("code_verifier", pending.pkce.verifier());
        if let Some(ref sec) = client_secret_opt {
            form_ser.append_pair("client_secret", sec.as_str());
        }
        Zeroizing::new(form_ser.finish())
    };

    let resp = client
        .post(validated_url)
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(body.to_string())
        .send()
        .await
        .map_err(|_| McpError::OAuth("token endpoint request failed".into()))?;

    if !resp.status().is_success() {
        return Err(McpError::OAuth(format!(
            "token endpoint rejected authorization code with HTTP {}",
            resp.status()
        )));
    }

    let raw: RawTokenEndpointResponse = resp
        .json()
        .await
        .map_err(|_| McpError::OAuth("invalid token endpoint json response".into()))?;

    Ok(parse_token_response(&raw, &pending.scopes, now))
}

/// Refreshes an OAuth token once against `token_url`.
///
/// Never retries in a loop: if the upstream refresh fails or returns an error status,
/// transitions `connector_installs.state` to [`ConnectorInstallState::NeedsReauth`],
/// records a zero-PII audit event, and returns [`McpError::NeedsReauth`].
#[allow(clippy::too_many_arguments)]
pub async fn refresh_oauth_token(
    vault: &VaultService,
    scope: &dyn OrgScope,
    client: &reqwest::Client,
    egress: &ConnectorEgressGuard,
    install: &ConnectorInstallRecord,
    connector_id: &str,
    origin_pattern: &str,
    token_url: &str,
    client_id: &str,
    client_secret_id: Option<Uuid>,
    key_scope: DekScope,
    actor: SubjectId,
    now: DateTime<Utc>,
) -> Result<OAuthTokenBundle, McpError> {
    let existing = match load_oauth_tokens(vault, scope, install, actor, now).await {
        Ok(b) => b,
        Err(err) => {
            mark_needs_reauth(scope, install.id, connector_id, actor, now).await?;
            return Err(err);
        }
    };

    let Some(ref refresh_tok) = existing.refresh_token else {
        mark_needs_reauth(scope, install.id, connector_id, actor, now).await?;
        return Err(McpError::NeedsReauth(
            "no refresh token available; re-authentication required".into(),
        ));
    };

    let (validated_url, _) = egress.validate_url(token_url).await?;

    let mut client_secret_opt: Option<Zeroizing<String>> = None;
    if let Some(sec_id) = client_secret_id {
        let (_meta, sec_bytes) = vault.open_secret_by_id(scope, sec_id, actor, now).await?;
        client_secret_opt = Some(Zeroizing::new(sec_bytes.expose_utf8()?.to_string()));
    }

    // Built in its own scope: the serializer is not `Send` and must not live across an await.
    let body = {
        let mut form_ser = url::form_urlencoded::Serializer::new(String::new());
        form_ser
            .append_pair("grant_type", "refresh_token")
            .append_pair("refresh_token", refresh_tok.as_str())
            .append_pair("client_id", client_id);
        if let Some(ref sec) = client_secret_opt {
            form_ser.append_pair("client_secret", sec.as_str());
        }
        Zeroizing::new(form_ser.finish())
    };

    let resp = match client
        .post(validated_url)
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(body.to_string())
        .send()
        .await
    {
        Ok(r) => r,
        Err(_) => {
            mark_needs_reauth(scope, install.id, connector_id, actor, now).await?;
            return Err(McpError::NeedsReauth(
                "upstream token refresh transport failure".into(),
            ));
        }
    };

    if !resp.status().is_success() {
        let status = resp.status();
        mark_needs_reauth(scope, install.id, connector_id, actor, now).await?;
        return Err(McpError::NeedsReauth(format!(
            "upstream token refresh failed with HTTP {status}"
        )));
    }

    let raw: RawTokenEndpointResponse = match resp.json().await {
        Ok(parsed) => parsed,
        Err(_) => {
            mark_needs_reauth(scope, install.id, connector_id, actor, now).await?;
            return Err(McpError::NeedsReauth(
                "upstream token refresh returned invalid payload".into(),
            ));
        }
    };

    let mut updated = parse_token_response(&raw, &existing.scope, now);
    if updated.refresh_token.is_none() {
        updated.refresh_token = existing.refresh_token.clone();
    }
    updated.app = existing.app.clone();

    store_oauth_tokens(
        vault,
        scope,
        install.id,
        connector_id,
        origin_pattern,
        &updated,
        key_scope,
        actor,
        now,
    )
    .await?;

    Ok(updated)
}

async fn mark_needs_reauth(
    scope: &dyn OrgScope,
    install_id: Uuid,
    connector_id: &str,
    actor: SubjectId,
    now: DateTime<Utc>,
) -> Result<(), McpError> {
    scope
        .connector_installs()
        .update_install_state(install_id, ConnectorInstallState::NeedsReauth, None)
        .await?;
    let norm_now = audit::normalize_timestamp(now);
    let hmac = audit::scoped_payload_hmac(
        scope.audit(),
        &OAuthAuditPayload {
            action: "connector.oauth.needs_reauth",
            install_id,
            connector_id,
            secret_id: None,
        },
    )
    .await?;
    scope
        .audit()
        .append(NewAudit {
            id: None,
            actor_uuid: ActorId::from_uuid(actor.as_uuid()),
            action_class: "connector.oauth.needs_reauth".into(),
            payload_hmac: hmac,
            created_at: Some(norm_now),
        })
        .await?;
    Ok(())
}

fn parse_token_response(
    raw: &RawTokenEndpointResponse,
    fallback_scopes: &[String],
    now: DateTime<Utc>,
) -> OAuthTokenBundle {
    let scopes = match &raw.scope {
        Some(s) if !s.trim().is_empty() => s.split_whitespace().map(ToString::to_string).collect(),
        _ => fallback_scopes.to_vec(),
    };
    let expires_at = raw
        .expires_in
        .map(|secs| now + Duration::seconds(secs.max(0)));
    OAuthTokenBundle {
        access_token: raw.access_token.clone(),
        refresh_token: raw.refresh_token.clone(),
        expires_at,
        scope: scopes,
        app: None,
    }
}
