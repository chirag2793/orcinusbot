//! Signing in at the web app with the starting username and password, and being made to
//! choose a new one first.

use std::net::SocketAddr;
use std::sync::Arc;

use orcinus_core::Edition;
use orcinus_store::Store;
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use serde_json::{Value, json};
use zeroize::Zeroizing;

struct Server {
    base: String,
    http: reqwest::Client,
    _dir: tempfile::TempDir,
}

async fn start() -> Server {
    orcinus_agent::runtime::install_crypto_provider();
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(
        SqliteStore::open(SqliteStoreConfig {
            db_path: dir.path().join("login.db"),
            key_source: SqliteKeySource::RawKey(Zeroizing::new([0x61u8; 32])),
            audit_kek: Some([0x62u8; 32]),
            max_connections: 4,
        })
        .await
        .unwrap(),
    );
    store.migrate().await.unwrap();
    let mut keys = orcinus_agent::runtime::local_keys(Zeroizing::new([0x63u8; 32])).unwrap();
    keys.credentials_file = Some(dir.path().join("login.credentials.json"));
    let app = orcinus_agent::build_runtime_router(store, Edition::Local, keys)
        .await
        .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });
    Server {
        base: format!("http://{addr}"),
        http: reqwest::Client::new(),
        _dir: dir,
    }
}

fn cookie_of(res: &reqwest::Response) -> String {
    let set = res.headers().get("set-cookie").unwrap().to_str().unwrap();
    set.split(';').next().unwrap().to_string()
}

async fn login(s: &Server, user: &str, pass: &str) -> reqwest::Response {
    s.http
        .post(format!("{}/auth/password/login", s.base))
        .json(&json!({ "username": user, "password": pass }))
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn default_password_must_be_replaced_before_anything_else_works() {
    let s = start().await;

    let wrong = login(&s, "admin", "not-it").await;
    assert_eq!(wrong.status(), 401);

    let ok = login(&s, "admin", "admin").await;
    assert_eq!(ok.status(), 200);
    let cookie = cookie_of(&ok);
    let body: Value = ok.json().await.unwrap();
    assert_eq!(body["password_change_required"], true);
    assert_eq!(body["display_name"], "admin");
    let csrf = body["csrf_token"].as_str().unwrap().to_string();

    // The API stays shut until the password is changed.
    let blocked = s
        .http
        .get(format!("{}/v1/bots", s.base))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(blocked.status(), 403);

    let change = |new: &str| {
        s.http
            .post(format!("{}/auth/password/change", s.base))
            .header("cookie", &cookie)
            .header("x-csrf-token", &csrf)
            .json(&json!({ "current_password": "admin", "new_password": new }))
            .send()
    };
    let weak = change("short").await.unwrap();
    assert_eq!(weak.status(), 422);
    let same = change("admin").await.unwrap();
    assert_eq!(same.status(), 422);

    let done = change("a-much-longer-secret").await.unwrap();
    assert_eq!(done.status(), 200);
    let body: Value = done.json().await.unwrap();
    assert_eq!(body["password_change_required"], false);

    let open = s
        .http
        .get(format!("{}/v1/bots", s.base))
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(open.status(), 200);

    // The starting password no longer works; the new one does.
    let fresh = reqwest::Client::new();
    let old = fresh
        .post(format!("{}/auth/password/login", s.base))
        .json(&json!({ "username": "admin", "password": "admin" }))
        .send()
        .await
        .unwrap();
    assert_eq!(old.status(), 401);
    let new = fresh
        .post(format!("{}/auth/password/login", s.base))
        .json(&json!({ "username": "admin", "password": "a-much-longer-secret" }))
        .send()
        .await
        .unwrap();
    assert_eq!(new.status(), 200);
}

#[tokio::test]
async fn changing_the_password_needs_the_csrf_header() {
    let s = start().await;
    let ok = login(&s, "admin", "admin").await;
    assert_eq!(ok.status(), 200);
    let cookie = cookie_of(&ok);
    let res = s
        .http
        .post(format!("{}/auth/password/change", s.base))
        .header("cookie", &cookie)
        .json(&json!({ "current_password": "admin", "new_password": "a-much-longer-secret" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 403);
}
