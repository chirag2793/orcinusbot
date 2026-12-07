//! Mock OAuth 2.1 + PKCE Identity Provider (`axum`) implementing:
//! - RFC 9728 `/.well-known/oauth-protected-resource`
//! - RFC 8414 `/.well-known/oauth-authorization-server`
//! - Client ID Metadata Document (CIMD) fetch
//! - `/authorize` + `/token` with PKCE `S256` verification, `state` & exact `redirect_uri` validation
//! - Token refresh & simulated upstream token revocation (`NeedsReauth`).

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header::LOCATION};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Form, Json, Router};
use orcinus_mcp::oauth::PkceChallenge;
use orcinus_mcp::{ClientIdMetadataDocument, ConnectorEgressGuard};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use url::Url;
use zeroize::Zeroizing;

#[derive(Clone)]
struct PendingAuthCode {
    client_id: String,
    redirect_uri: String,
    code_challenge: String,
    scope: String,
}

/// Configuration for [`MockOAuthIdp`].
#[derive(Clone)]
pub struct MockOAuthIdpConfig {
    pub allowed_redirect_uris: Vec<String>,
    pub expected_client_secret: Option<Zeroizing<String>>,
    pub scopes: Vec<String>,
    pub access_canary: Zeroizing<String>,
    pub refresh_canary: Zeroizing<String>,
    pub cimd_client_id: String,
    pub cimd_client_name: String,
}

impl fmt::Debug for MockOAuthIdpConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MockOAuthIdpConfig")
            .field("allowed_redirect_uris", &self.allowed_redirect_uris)
            .field(
                "expected_client_secret",
                &self.expected_client_secret.as_ref().map(|_| "[REDACTED]"),
            )
            .field("scopes", &self.scopes)
            .field("access_canary", &"[REDACTED]")
            .field("refresh_canary", &"[REDACTED]")
            .field("cimd_client_id", &self.cimd_client_id)
            .finish()
    }
}

impl Default for MockOAuthIdpConfig {
    fn default() -> Self {
        Self {
            allowed_redirect_uris: vec!["https://app.orcinusbot.example/oauth/callback".into()],
            expected_client_secret: None,
            scopes: vec!["read".into(), "write".into()],
            access_canary: Zeroizing::new("CANARY_IDP_ACCESS_TOKEN_9911".into()),
            refresh_canary: Zeroizing::new("CANARY_IDP_REFRESH_TOKEN_8822".into()),
            cimd_client_id: "https://app.orcinusbot.example/oauth/client.json".into(),
            cimd_client_name: "OrcinusBot".into(),
        }
    }
}

#[derive(Clone)]
struct IdpState {
    issuer: String,
    config: MockOAuthIdpConfig,
    codes: Arc<Mutex<HashMap<String, PendingAuthCode>>>,
    revoked: Arc<AtomicBool>,
    authorize_calls: Arc<AtomicUsize>,
    token_calls: Arc<AtomicUsize>,
    refresh_calls: Arc<AtomicUsize>,
    cimd_calls: Arc<AtomicUsize>,
}

/// Running local `axum` OAuth 2.1 + PKCE test Identity Provider.
pub struct MockOAuthIdp {
    state: IdpState,
    server_task: JoinHandle<()>,
}

impl fmt::Debug for MockOAuthIdp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MockOAuthIdp")
            .field("issuer", &self.state.issuer)
            .field("revoked", &self.state.revoked.load(Ordering::SeqCst))
            .finish()
    }
}

impl MockOAuthIdp {
    /// Binds to `127.0.0.1:0` and spawns the mock OAuth IdP server.
    pub async fn start(config: MockOAuthIdpConfig) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock oauth idp");
        let addr = listener.local_addr().expect("mock oauth idp local addr");
        let issuer = format!("http://127.0.0.1:{}", addr.port());

        let state = IdpState {
            issuer,
            config,
            codes: Arc::new(Mutex::new(HashMap::new())),
            revoked: Arc::new(AtomicBool::new(false)),
            authorize_calls: Arc::new(AtomicUsize::new(0)),
            token_calls: Arc::new(AtomicUsize::new(0)),
            refresh_calls: Arc::new(AtomicUsize::new(0)),
            cimd_calls: Arc::new(AtomicUsize::new(0)),
        };

        let app = Router::new()
            .route(
                "/.well-known/oauth-protected-resource",
                get(handle_protected_resource),
            )
            .route(
                "/.well-known/oauth-authorization-server",
                get(handle_as_metadata),
            )
            .route("/oauth/client.json", get(handle_cimd))
            .route("/authorize", get(handle_authorize))
            .route("/token", post(handle_token))
            .with_state(state.clone());

        let server_task = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        Self { state, server_task }
    }

    /// Returns the HTTP issuer URL (`http://127.0.0.1:<port>`).
    #[must_use]
    pub fn issuer(&self) -> &str {
        &self.state.issuer
    }

    /// Returns the RFC 9728 protected-resource metadata URL.
    #[must_use]
    pub fn resource_metadata_url(&self) -> String {
        format!("{}/.well-known/oauth-protected-resource", self.state.issuer)
    }

    /// Returns the CIMD document fetch URL.
    #[must_use]
    pub fn cimd_fetch_url(&self) -> String {
        format!("{}/oauth/client.json", self.state.issuer)
    }

    /// Returns a [`ConnectorEgressGuard`] configured strictly for this loopback test IdP.
    #[must_use]
    pub fn egress_guard(&self) -> ConnectorEgressGuard {
        ConnectorEgressGuard::new(vec!["127.0.0.1".into()]).with_allow_loopback_for_test(true)
    }

    /// Simulates upstream token revocation (`refresh_token` returns `invalid_grant`).
    pub fn revoke_upstream_tokens(&self) {
        self.state.revoked.store(true, Ordering::SeqCst);
    }

    /// Restores valid refresh behavior after simulated revocation.
    pub fn restore_upstream_tokens(&self) {
        self.state.revoked.store(false, Ordering::SeqCst);
    }

    /// Returns total `/authorize` requests handled.
    #[must_use]
    pub fn authorize_call_count(&self) -> usize {
        self.state.authorize_calls.load(Ordering::SeqCst)
    }

    /// Returns total `/token` (`authorization_code`) requests handled.
    #[must_use]
    pub fn token_call_count(&self) -> usize {
        self.state.token_calls.load(Ordering::SeqCst)
    }

    /// Returns total `/token` (`refresh_token`) requests handled.
    #[must_use]
    pub fn refresh_call_count(&self) -> usize {
        self.state.refresh_calls.load(Ordering::SeqCst)
    }

    /// Returns total `/oauth/client.json` CIMD requests handled.
    #[must_use]
    pub fn cimd_call_count(&self) -> usize {
        self.state.cimd_calls.load(Ordering::SeqCst)
    }

    /// Aborts the background `axum` server task.
    pub fn abort(&self) {
        self.server_task.abort();
    }
}

impl Drop for MockOAuthIdp {
    fn drop(&mut self) {
        self.server_task.abort();
    }
}

async fn handle_protected_resource(State(st): State<IdpState>) -> Json<Value> {
    Json(json!({
        "resource": format!("{}/mcp", st.issuer),
        "authorization_servers": [st.issuer],
        "scopes_supported": st.config.scopes,
        "bearer_methods_supported": ["header"]
    }))
}

async fn handle_as_metadata(State(st): State<IdpState>) -> Json<Value> {
    Json(json!({
        "issuer": st.issuer,
        "authorization_endpoint": format!("{}/authorize", st.issuer),
        "token_endpoint": format!("{}/token", st.issuer),
        "code_challenge_methods_supported": ["S256"],
        "client_id_metadata_document_supported": true
    }))
}

async fn handle_cimd(State(st): State<IdpState>) -> (StatusCode, Json<Value>) {
    st.cimd_calls.fetch_add(1, Ordering::SeqCst);
    match ClientIdMetadataDocument::new_public_pkce(
        st.config.cimd_client_id.clone(),
        st.config.cimd_client_name.clone(),
        st.config.allowed_redirect_uris.clone(),
    ) {
        Ok(doc) => (
            StatusCode::OK,
            Json(serde_json::to_value(doc).unwrap_or(Value::Null)),
        ),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{err}") })),
        ),
    }
}

async fn handle_authorize(
    State(st): State<IdpState>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    st.authorize_calls.fetch_add(1, Ordering::SeqCst);

    let response_type = params
        .get("response_type")
        .map(String::as_str)
        .unwrap_or("");
    let client_id = params.get("client_id").cloned().unwrap_or_default();
    let redirect_uri = params.get("redirect_uri").cloned().unwrap_or_default();
    let state_param = params.get("state").cloned().unwrap_or_default();
    let code_challenge = params.get("code_challenge").cloned().unwrap_or_default();
    let method = params
        .get("code_challenge_method")
        .map(String::as_str)
        .unwrap_or("");
    let scope = params
        .get("scope")
        .cloned()
        .unwrap_or_else(|| st.config.scopes.join(" "));

    if response_type != "code"
        || client_id.trim().is_empty()
        || state_param.trim().is_empty()
        || code_challenge.trim().is_empty()
        || method != "S256"
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid_request" })),
        )
            .into_response();
    }

    if !st.config.allowed_redirect_uris.is_empty()
        && !st
            .config
            .allowed_redirect_uris
            .iter()
            .any(|u| u == &redirect_uri)
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid_redirect_uri" })),
        )
            .into_response();
    }

    let code = format!("auth-code-{}", uuid::Uuid::new_v4());
    st.codes.lock().unwrap().insert(
        code.clone(),
        PendingAuthCode {
            client_id,
            redirect_uri: redirect_uri.clone(),
            code_challenge,
            scope,
        },
    );

    let Ok(mut location) = Url::parse(&redirect_uri) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "malformed_redirect_uri" })),
        )
            .into_response();
    };
    location
        .query_pairs_mut()
        .append_pair("code", &code)
        .append_pair("state", &state_param);

    let mut headers = HeaderMap::new();
    if let Ok(val) = HeaderValue::from_str(location.as_str()) {
        headers.insert(LOCATION, val);
    }
    (
        StatusCode::FOUND,
        headers,
        Json(json!({ "code": code, "state": state_param, "redirect_uri": redirect_uri })),
    )
        .into_response()
}

async fn handle_token(
    State(st): State<IdpState>,
    Form(params): Form<HashMap<String, String>>,
) -> (StatusCode, Json<Value>) {
    let grant_type = params.get("grant_type").map(String::as_str).unwrap_or("");
    match grant_type {
        "authorization_code" => {
            st.token_calls.fetch_add(1, Ordering::SeqCst);
            let code = params.get("code").cloned().unwrap_or_default();
            let redirect_uri = params.get("redirect_uri").cloned().unwrap_or_default();
            let client_id = params.get("client_id").cloned().unwrap_or_default();
            let verifier = params.get("code_verifier").cloned().unwrap_or_default();
            let client_secret = params.get("client_secret").cloned();

            if let Some(ref expected_secret) = st.config.expected_client_secret
                && client_secret.as_deref() != Some(expected_secret.as_str())
            {
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({ "error": "invalid_client" })),
                );
            }

            let pending = st.codes.lock().unwrap().remove(&code);
            let Some(pending) = pending else {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": "invalid_grant" })),
                );
            };

            if pending.client_id != client_id || pending.redirect_uri != redirect_uri {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": "invalid_grant" })),
                );
            }

            let computed = PkceChallenge::compute_s256_challenge(&verifier);
            if computed != pending.code_challenge {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": "invalid_grant" })),
                );
            }

            (
                StatusCode::OK,
                Json(json!({
                    "access_token": st.config.access_canary.as_str(),
                    "refresh_token": st.config.refresh_canary.as_str(),
                    "expires_in": 3600,
                    "scope": pending.scope,
                })),
            )
        }
        "refresh_token" => {
            st.refresh_calls.fetch_add(1, Ordering::SeqCst);
            if st.revoked.load(Ordering::SeqCst) {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": "invalid_grant" })),
                );
            }
            let provided_refresh = params
                .get("refresh_token")
                .map(String::as_str)
                .unwrap_or("");
            if provided_refresh != st.config.refresh_canary.as_str() {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": "invalid_grant" })),
                );
            }
            if let Some(ref expected_secret) = st.config.expected_client_secret
                && params.get("client_secret").map(String::as_str) != Some(expected_secret.as_str())
            {
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({ "error": "invalid_client" })),
                );
            }
            (
                StatusCode::OK,
                Json(json!({
                    "access_token": "refreshed_access_token_value",
                    "refresh_token": st.config.refresh_canary.as_str(),
                    "expires_in": 3600,
                })),
            )
        }
        _ => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "unsupported_grant_type" })),
        ),
    }
}
