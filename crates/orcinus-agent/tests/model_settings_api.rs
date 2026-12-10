//! Choosing the model provider and key from the web app, which is how an installed copy gets one.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use orcinus_core::Edition;
use orcinus_store::Store;
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use serde_json::{Value, json};
use zeroize::Zeroizing;

struct Signed {
    base: String,
    http: reqwest::Client,
    cookie: String,
    csrf: String,
}

async fn start(dir: &Path) -> Signed {
    orcinus_agent::runtime::install_crypto_provider();
    let store = Arc::new(
        SqliteStore::open(SqliteStoreConfig {
            db_path: dir.join("m.db"),
            key_source: SqliteKeySource::RawKey(Zeroizing::new([0x71u8; 32])),
            audit_kek: Some([0x72u8; 32]),
            max_connections: 4,
        })
        .await
        .unwrap(),
    );
    store.migrate().await.unwrap();
    // The server creates the local organisation at startup.
    store.local_scope().await.unwrap();
    let mut keys = orcinus_agent::runtime::local_keys(Zeroizing::new([0x73u8; 32])).unwrap();
    keys.credentials_file = Some(dir.join("m.credentials.json"));
    keys.model_file = Some(dir.join("m.model.json"));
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
    let base = format!("http://{addr}");
    let http = reqwest::Client::new();
    // The first start asks for a new password; later starts keep the one chosen.
    let mut password = "admin";
    let mut res = http
        .post(format!("{base}/auth/password/login"))
        .json(&json!({"username": "admin", "password": password}))
        .send()
        .await
        .unwrap();
    if res.status() != 200 {
        password = "a-much-longer-secret";
        res = http
            .post(format!("{base}/auth/password/login"))
            .json(&json!({"username": "admin", "password": password}))
            .send()
            .await
            .unwrap();
    }
    assert_eq!(res.status(), 200);
    let cookie = res
        .headers()
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let mut body: Value = res.json().await.unwrap();
    let mut csrf = body["csrf_token"].as_str().unwrap().to_string();
    if body["password_change_required"] == true {
        let done = http
            .post(format!("{base}/auth/password/change"))
            .header("cookie", &cookie)
            .header("x-csrf-token", &csrf)
            .json(&json!({"current_password": "admin", "new_password": "a-much-longer-secret"}))
            .send()
            .await
            .unwrap();
        assert_eq!(done.status(), 200);
        body = done.json().await.unwrap();
        csrf = body["csrf_token"].as_str().unwrap().to_string();
    }
    Signed {
        base,
        http,
        cookie,
        csrf,
    }
}

impl Signed {
    async fn get(&self) -> Value {
        self.http
            .get(format!("{}/v1/settings/model", self.base))
            .header("cookie", &self.cookie)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap()
    }

    async fn put(&self, body: Value) -> reqwest::Response {
        self.http
            .put(format!("{}/v1/settings/model", self.base))
            .header("cookie", &self.cookie)
            .header("x-csrf-token", &self.csrf)
            .json(&body)
            .send()
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn a_key_chosen_in_the_app_is_kept_sealed_and_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let s = start(dir.path()).await;

    let before = s.get().await;
    assert_eq!(before["source"], "none");
    assert_eq!(before["has_key"], false);

    assert_eq!(
        s.put(json!({"provider": "nonsense", "api_key": "k"}))
            .await
            .status(),
        400
    );
    assert_eq!(s.put(json!({"provider": "anthropic"})).await.status(), 400);
    assert_eq!(
        s.put(json!({"provider": "openai-compat", "base_url": "ftp://x", "api_key": "k"}))
            .await
            .status(),
        400
    );

    let saved = s
        .put(json!({
            "provider": "openai-compat",
            "base_url": "http://127.0.0.1:9",
            "api_key": "sk-test-secret-1234"
        }))
        .await;
    let status = saved.status();
    assert_eq!(status, 200, "{:?}", saved.text().await);
    let body: Value = saved.json().await.unwrap();
    assert_eq!(body["settings"]["source"], "saved");
    assert_eq!(body["settings"]["key_hint"], "…1234");
    // Nothing is listening there, so the check says the provider did not accept it.
    assert_eq!(body["verified"], false);
    assert!(!body.to_string().contains("sk-test-secret"));

    let on_disk = std::fs::read_to_string(dir.path().join("m.model.json")).unwrap();
    assert!(!on_disk.contains("sk-test-secret"));

    // Changing only the address keeps the key.
    let again = s
        .put(json!({"provider": "openai-compat", "base_url": "http://127.0.0.1:10"}))
        .await;
    assert_eq!(again.status(), 200);
    let body: Value = again.json().await.unwrap();
    assert_eq!(body["settings"]["key_hint"], "…1234");

    let s2 = start(dir.path()).await;
    let after = s2.get().await;
    assert_eq!(after["source"], "saved");
    assert_eq!(after["provider"], "openai-compat");
    assert_eq!(after["key_hint"], "…1234");

    let cleared = s2
        .http
        .delete(format!("{}/v1/settings/model", s2.base))
        .header("cookie", &s2.cookie)
        .header("x-csrf-token", &s2.csrf)
        .send()
        .await
        .unwrap();
    assert_eq!(cleared.status(), 200);
    assert_eq!(s2.get().await["source"], "none");
    assert!(!dir.path().join("m.model.json").exists());
}
