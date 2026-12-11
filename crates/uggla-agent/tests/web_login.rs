//! A fresh install of the real server: no default account, and creating one needs the install
//! token (or the setup token printed at start), which a visitor does not have.

use std::net::SocketAddr;
use std::sync::Arc;

use serde_json::{Value, json};
use uggla_core::Edition;
use uggla_store::Store;
use uggla_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use zeroize::Zeroizing;

struct Server {
    base: String,
    http: reqwest::Client,
    _dir: tempfile::TempDir,
}

async fn start() -> Server {
    uggla_agent::runtime::install_crypto_provider();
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
    let mut keys = uggla_agent::runtime::local_keys(Zeroizing::new([0x63u8; 32])).unwrap();
    keys.credentials_file = Some(dir.path().join("login.credentials.json"));
    let app = uggla_agent::build_runtime_router(store, Edition::Local, keys)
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

async fn post(s: &Server, path: &str, body: Value) -> reqwest::Response {
    s.http
        .post(format!("{}{path}", s.base))
        .json(&body)
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn a_fresh_server_has_no_default_account_and_setup_needs_the_token() {
    let s = start().await;
    let session: Value = s
        .http
        .get(format!("{}/auth/session", s.base))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(session["authenticated"], false);
    assert_eq!(session["password_sign_in"], true);
    assert_eq!(session["account_exists"], false);
    assert!(session.get("password_change_required").is_none());

    let default = post(
        &s,
        "/auth/password/login",
        json!({ "username": "admin", "password": "admin" }),
    )
    .await;
    assert_eq!(default.status(), 401);

    let claimed = post(
        &s,
        "/auth/setup",
        json!({ "token": "guess", "username": "intruder", "password": "a-much-longer-secret" }),
    )
    .await;
    assert_eq!(claimed.status(), 401);

    // The API stays shut without a session.
    let api = s
        .http
        .get(format!("{}/v1/bots", s.base))
        .send()
        .await
        .unwrap();
    assert_eq!(api.status(), 401);
}
