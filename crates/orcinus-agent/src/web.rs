//! Browser access for the local edition: token sign-in, cookie sessions with CSRF
//! protection, and the built web app served with its content security policy.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Duration, Utc};
use orcinus_core::Edition;
use rand::RngCore;
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;
use tower_http::services::{ServeDir, ServeFile};

use crate::api::{AuthPrincipal, AuthVerifier};
use crate::credentials::{CredentialError, CredentialStore};

const COOKIE: &str = "orcinus_session";
const SESSION_HOURS: i64 = 12;

struct Session {
    token: String,
    csrf: String,
    expires: DateTime<Utc>,
    /// Signed in with the owner's name and password rather than the install token.
    via_password: bool,
}

/// Username and password sign-in: the saved credentials, and the token a session of this
/// kind uses with the API.
pub struct PasswordSignIn {
    pub store: Arc<CredentialStore>,
    pub bearer: String,
}

#[derive(Clone)]
struct WebState {
    auth: Arc<dyn AuthVerifier>,
    edition: Edition,
    sessions: Arc<Mutex<HashMap<[u8; 32], Session>>>,
    password: Option<Arc<PasswordSignIn>>,
}

fn random_hex() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

fn session_key(headers: &HeaderMap) -> Option<[u8; 32]> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    let value = raw.split(';').find_map(|part| {
        let (name, value) = part.trim().split_once('=')?;
        (name == COOKIE).then_some(value)
    })?;
    Some(Sha256::digest(value.as_bytes()).into())
}

/// What the page needs to know beyond the session itself.
struct Who {
    name: String,
    must_change_password: bool,
}

async fn who(state: &WebState, session: Option<&Session>) -> Who {
    match (&state.password, session) {
        (Some(pw), Some(s)) if s.via_password => Who {
            name: pw.store.username().await,
            must_change_password: pw.store.must_change().await,
        },
        _ => Who {
            name: "Owner".into(),
            must_change_password: false,
        },
    }
}

fn session_json(
    state: &WebState,
    found: Option<(&AuthPrincipal, &Session)>,
    who: &Who,
) -> serde_json::Value {
    json!({
        "authenticated": found.is_some(),
        "edition": state.edition,
        "subject_id": found.map(|(p, _)| p.subject_id.as_uuid()),
        "org_id": found.map(|(p, _)| p.org_id.as_uuid()),
        "display_name": found.map(|_| who.name.as_str()),
        "password_change_required": found.is_some() && who.must_change_password,
        "password_sign_in": state.password.is_some(),
        "roles": if found.is_some() { vec!["owner"] } else { vec![] },
        "device_id": found.map(|_| "local"),
        "device_bound": false,
        "csrf_token": found.map(|(_, s)| s.csrf.clone()),
        "expires_at": found.map(|(_, s)| s.expires),
    })
}

#[derive(Deserialize)]
struct LoginReq {
    token: String,
}

fn start_session_response(cookie: &str, body: serde_json::Value) -> Response {
    let set = format!(
        "{COOKIE}={cookie}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}",
        SESSION_HOURS * 3600
    );
    ([(header::SET_COOKIE, set)], Json(body)).into_response()
}

async fn login(State(state): State<WebState>, Json(req): Json<LoginReq>) -> Response {
    let Some(principal) = state.auth.verify_bearer(req.token.trim()) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let cookie = random_hex();
    let session = Session {
        token: req.token.trim().to_string(),
        csrf: random_hex(),
        expires: Utc::now() + Duration::hours(SESSION_HOURS),
        via_password: false,
    };
    let body = session_json(
        &state,
        Some((&principal, &session)),
        &who(&state, Some(&session)).await,
    );
    state
        .sessions
        .lock()
        .await
        .insert(Sha256::digest(cookie.as_bytes()).into(), session);
    start_session_response(&cookie, body)
}

fn error_body(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

#[derive(Deserialize)]
struct PasswordLoginReq {
    username: String,
    password: String,
}

/// Sign in with the owner's name and password. The default password is only accepted from the
/// computer the server runs on.
async fn password_login(State(state): State<WebState>, req: Request) -> Response {
    let Some(pw) = state.password.clone() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let from_this_computer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .is_some_and(|c| c.0.ip().is_loopback());
    let Ok(bytes) = axum::body::to_bytes(req.into_body(), 8 * 1024).await else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Ok(body) = serde_json::from_slice::<PasswordLoginReq>(&bytes) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    match pw
        .store
        .verify(&body.username, &body.password, from_this_computer)
        .await
    {
        Ok(()) => {}
        Err(CredentialError::Locked) => {
            return error_body(
                StatusCode::TOO_MANY_REQUESTS,
                "Too many attempts. Wait a minute and try again.",
            );
        }
        Err(CredentialError::DefaultFromElsewhere) => {
            return error_body(
                StatusCode::FORBIDDEN,
                "The starting password only works on the computer OrcinusBot runs on. \
                 Sign in there to choose a new one.",
            );
        }
        Err(_) => return error_body(StatusCode::UNAUTHORIZED, "Wrong username or password."),
    }
    let Some(principal) = state.auth.verify_bearer(&pw.bearer) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let cookie = random_hex();
    let session = Session {
        token: pw.bearer.clone(),
        csrf: random_hex(),
        expires: Utc::now() + Duration::hours(SESSION_HOURS),
        via_password: true,
    };
    let body = session_json(
        &state,
        Some((&principal, &session)),
        &who(&state, Some(&session)).await,
    );
    state
        .sessions
        .lock()
        .await
        .insert(Sha256::digest(cookie.as_bytes()).into(), session);
    start_session_response(&cookie, body)
}

#[derive(Deserialize)]
struct PasswordChangeReq {
    current_password: String,
    new_password: String,
    #[serde(default)]
    new_username: Option<String>,
}

/// Chooses a new password. Allowed while the default is still in place, which is when it is
/// required, and any time after.
async fn password_change(
    State(state): State<WebState>,
    headers: HeaderMap,
    Json(req): Json<PasswordChangeReq>,
) -> Response {
    let Some(pw) = state.password.clone() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(key) = session_key(&headers) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    {
        let sessions = state.sessions.lock().await;
        let allowed = sessions.get(&key).is_some_and(|s| {
            s.via_password
                && s.expires > Utc::now()
                && headers.get("x-csrf-token").and_then(|v| v.to_str().ok())
                    == Some(s.csrf.as_str())
        });
        if !allowed {
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    match pw
        .store
        .change(
            &req.current_password,
            req.new_username.as_deref(),
            &req.new_password,
        )
        .await
    {
        Ok(()) => {}
        Err(CredentialError::Weak(why)) => {
            return error_body(StatusCode::UNPROCESSABLE_ENTITY, why);
        }
        Err(CredentialError::Locked) => {
            return error_body(StatusCode::TOO_MANY_REQUESTS, "Try again in a minute.");
        }
        Err(CredentialError::Invalid | CredentialError::DefaultFromElsewhere) => {
            return error_body(
                StatusCode::BAD_REQUEST,
                "The current password is not right.",
            );
        }
        Err(CredentialError::Storage) => {
            return error_body(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Could not save the new password.",
            );
        }
    }
    // Every other browser that signed in with the old password is signed out.
    let mut sessions = state.sessions.lock().await;
    sessions.retain(|k, s| !s.via_password || *k == key);
    let found = sessions
        .get(&key)
        .and_then(|s| state.auth.verify_bearer(&s.token).map(|p| (p, s)));
    let who = who(&state, found.as_ref().map(|(_, s)| *s)).await;
    Json(session_json(
        &state,
        found.as_ref().map(|(p, s)| (p, *s)),
        &who,
    ))
    .into_response()
}

async fn current_session(State(state): State<WebState>, headers: HeaderMap) -> Response {
    let sessions = state.sessions.lock().await;
    let found = session_key(&headers)
        .and_then(|key| sessions.get(&key))
        .filter(|s| s.expires > Utc::now())
        .and_then(|s| state.auth.verify_bearer(&s.token).map(|p| (p, s)));
    let who = who(&state, found.as_ref().map(|(_, s)| *s)).await;
    Json(session_json(
        &state,
        found.as_ref().map(|(p, s)| (p, *s)),
        &who,
    ))
    .into_response()
}

async fn logout(State(state): State<WebState>, headers: HeaderMap) -> Response {
    let Some(key) = session_key(&headers) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let mut sessions = state.sessions.lock().await;
    let csrf_ok = sessions.get(&key).is_some_and(|s| {
        headers.get("x-csrf-token").and_then(|v| v.to_str().ok()) == Some(s.csrf.as_str())
    });
    if !csrf_ok {
        return StatusCode::FORBIDDEN.into_response();
    }
    sessions.remove(&key);
    let clear = format!("{COOKIE}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0");
    (
        [(header::SET_COOKIE, clear)],
        Json(json!({ "revoked": true })),
    )
        .into_response()
}

/// Turns a valid session cookie into the bearer header the API handlers already check.
/// Anything that changes state also needs the matching CSRF header.
async fn cookie_auth(State(state): State<WebState>, mut req: Request, next: Next) -> Response {
    if !req.headers().contains_key(header::AUTHORIZATION)
        && let Some(key) = session_key(req.headers())
    {
        let sessions = state.sessions.lock().await;
        if let Some(session) = sessions.get(&key).filter(|s| s.expires > Utc::now()) {
            // Until the starting password is replaced, nothing but the change itself works.
            if session.via_password
                && let Some(pw) = &state.password
                && pw.store.must_change().await
            {
                return error_body(
                    StatusCode::FORBIDDEN,
                    "Choose a new password before continuing.",
                );
            }
            let safe = matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
            let csrf = req
                .headers()
                .get("x-csrf-token")
                .and_then(|v| v.to_str().ok());
            if !safe && csrf != Some(session.csrf.as_str()) {
                return StatusCode::FORBIDDEN.into_response();
            }
            if let Ok(value) = HeaderValue::from_str(&format!("Bearer {}", session.token)) {
                req.headers_mut().insert(header::AUTHORIZATION, value);
            }
        }
    }
    next.run(req).await
}

/// A missing API route must not answer with the web app's HTML.
async fn unknown_api_is_404(req: Request, next: Next) -> Response {
    let path = req.uri().path();
    if path.starts_with("/v1/") || path.starts_with("/auth/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    next.run(req).await
}

/// The web profile and headers from `apps/web/csp.json`, so the server and tests agree.
fn security_headers() -> Vec<(HeaderName, HeaderValue)> {
    let policy: serde_json::Value =
        serde_json::from_str(include_str!("../../../apps/web/csp.json")).unwrap_or_default();
    let csp = policy["profiles"]["web"]
        .as_object()
        .map(|directives| {
            directives
                .iter()
                .map(|(name, values)| {
                    let values: Vec<&str> = values
                        .as_array()
                        .map(|v| v.iter().filter_map(|s| s.as_str()).collect())
                        .unwrap_or_default();
                    format!("{name} {}", values.join(" "))
                })
                .collect::<Vec<_>>()
                .join("; ")
        })
        .unwrap_or_else(|| "default-src 'self'".to_string());
    let mut out = Vec::new();
    if let Ok(value) = HeaderValue::from_str(&csp) {
        out.push((header::CONTENT_SECURITY_POLICY, value));
    }
    if let Some(extra) = policy["headers"].as_object() {
        for (name, value) in extra {
            if let (Ok(name), Some(Ok(value))) = (
                HeaderName::from_bytes(name.as_bytes()),
                value.as_str().map(HeaderValue::from_str),
            ) {
                out.push((name, value));
            }
        }
    }
    out
}

/// Adds sign-in to the local edition and serves the web app from `web_dir` when given.
pub fn with_web(
    api: Router,
    auth: Arc<dyn AuthVerifier>,
    edition: Edition,
    web_dir: Option<PathBuf>,
    password: Option<PasswordSignIn>,
) -> Router {
    let state = WebState {
        auth,
        edition,
        sessions: Arc::new(Mutex::new(HashMap::new())),
        password: password.map(Arc::new),
    };
    let mut app = api;
    // Hosted sign-in needs organisation SSO, which does not exist yet: bearer tokens only.
    if edition == Edition::Local {
        let session_routes = Router::new()
            .route("/auth/session", get(current_session))
            .route("/auth/local/login", post(login))
            .route("/auth/password/login", post(password_login))
            .route("/auth/password/change", post(password_change))
            .route("/auth/logout", post(logout))
            .with_state(state.clone());
        app = app
            .layer(middleware::from_fn_with_state(state, cookie_auth))
            .merge(session_routes);
    }
    if let Some(dir) = web_dir {
        let index = ServeFile::new(dir.join("index.html"));
        let files = Router::new()
            .fallback_service(ServeDir::new(dir).fallback(index))
            .layer(middleware::from_fn(unknown_api_is_404));
        app = app.fallback_service(files);
    }
    let headers = security_headers();
    app.layer(middleware::map_response(move |mut res: Response| {
        let headers = headers.clone();
        async move {
            for (name, value) in headers {
                res.headers_mut().insert(name, value);
            }
            res
        }
    }))
}
