#[cfg(all(feature = "edition-hosted", feature = "edition-local"))]
compile_error!(
    "Features `edition-hosted` and `edition-local` are mutually exclusive; enable only one."
);

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use orcinus_core::Edition;
use orcinus_store::Store;
use serde_json::json;
use tower_http::trace::TraceLayer;

#[derive(Clone)]
struct AppState {
    store: Arc<dyn Store>,
    edition: Edition,
}

fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn healthz(State(state): State<AppState>) -> (StatusCode, Json<serde_json::Value>) {
    match state.store.health().await {
        Ok(()) => (
            StatusCode::OK,
            Json(json!({ "status": "ok", "edition": state.edition })),
        ),
        Err(err) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "status": "unhealthy", "error": err.to_string() })),
        ),
    }
}

#[cfg(feature = "edition-hosted")]
async fn run() -> Result<(), Box<dyn std::error::Error>> {
    use orcinus_store_pg::{PgStore, PgStoreConfig};

    let app_url = std::env::var("ORCINUS_PG_URL")
        .map_err(|_| "ORCINUS_PG_URL must be set for server-hosted")?;
    let provisioning_url = std::env::var("ORCINUS_PG_PROVISIONING_URL").ok();
    let ca_pem = match std::env::var("ORCINUS_PG_CA_FILE") {
        Ok(path) => Some(std::fs::read(path)?),
        Err(_) => None,
    };
    let kek = parse_kek_env("ORCINUS_AUDIT_KEK_HEX")?;

    let store = Arc::new(
        PgStore::connect(PgStoreConfig {
            app_url,
            provisioning_url,
            ca_pem,
            audit_kek: kek,
            max_connections: 16,
        })
        .await?,
    );
    store.migrate().await?;

    let addr: SocketAddr = std::env::var("ORCINUS_BIND_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8080".to_string())
        .parse()?;
    let app = build_router(AppState {
        store,
        edition: Edition::Hosted,
    });
    tracing::info!(%addr, sandbox = orcinus_sandbox::CORE_CRATE, "server-hosted listening");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(feature = "edition-hosted")]
fn parse_kek_env(var: &str) -> Result<[u8; 32], Box<dyn std::error::Error>> {
    let raw = std::env::var(var)?;
    let bytes = raw.as_bytes();
    if bytes.len() != 64 {
        return Err(format!("{var} must be 64 hex chars").into());
    }
    let mut out = [0u8; 32];
    let (chunks, _) = bytes.as_chunks::<2>();
    for (i, chunk) in chunks.iter().enumerate() {
        let s = std::str::from_utf8(chunk)?;
        out[i] = u8::from_str_radix(s, 16)?;
    }
    Ok(out)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .json()
        .init();

    #[cfg(feature = "edition-hosted")]
    {
        run().await?;
    }
    #[cfg(not(feature = "edition-hosted"))]
    {
        let _ = (build_router, Edition::Hosted);
        return Err("server-hosted requires --features edition-hosted".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::future::Future;
    use core::pin::Pin;
    use orcinus_core::{OrgId, OrgResidency};
    use orcinus_store::{OrgScope, OrganizationRecord, StoreError};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    struct MockStore {
        healthy: bool,
    }

    impl Store for MockStore {
        fn scope<'life0, 'async_trait>(
            &'life0 self,
            _org: OrgId,
        ) -> Pin<
            Box<dyn Future<Output = Result<Box<dyn OrgScope>, StoreError>> + Send + 'async_trait>,
        >
        where
            'life0: 'async_trait,
            Self: 'async_trait,
        {
            Box::pin(async { Err(StoreError::Backend("mock".into())) })
        }

        fn migrate<'life0, 'async_trait>(
            &'life0 self,
        ) -> Pin<Box<dyn Future<Output = Result<(), StoreError>> + Send + 'async_trait>>
        where
            'life0: 'async_trait,
            Self: 'async_trait,
        {
            Box::pin(async { Ok(()) })
        }

        fn health<'life0, 'async_trait>(
            &'life0 self,
        ) -> Pin<Box<dyn Future<Output = Result<(), StoreError>> + Send + 'async_trait>>
        where
            'life0: 'async_trait,
            Self: 'async_trait,
        {
            let healthy = self.healthy;
            Box::pin(async move {
                if healthy {
                    Ok(())
                } else {
                    Err(StoreError::Backend("db down".into()))
                }
            })
        }

        fn ensure_org<'life0, 'async_trait>(
            &'life0 self,
            _org: OrgId,
            _residency: OrgResidency,
        ) -> Pin<
            Box<dyn Future<Output = Result<OrganizationRecord, StoreError>> + Send + 'async_trait>,
        >
        where
            'life0: 'async_trait,
            Self: 'async_trait,
        {
            Box::pin(async { Err(StoreError::Backend("mock".into())) })
        }

        fn list_org_ids<'life0, 'async_trait>(
            &'life0 self,
        ) -> Pin<Box<dyn Future<Output = Result<Vec<OrgId>, StoreError>> + Send + 'async_trait>>
        where
            'life0: 'async_trait,
            Self: 'async_trait,
        {
            Box::pin(async { Ok(Vec::new()) })
        }
    }

    #[tokio::test]
    async fn healthz_router_reports_200_and_503() {
        for (healthy, expected_status, expected_word) in [
            (true, "200 OK", "\"ok\""),
            (false, "503 Service Unavailable", "\"unhealthy\""),
        ] {
            let app = build_router(AppState {
                store: Arc::new(MockStore { healthy }),
                edition: Edition::Hosted,
            });
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let srv = tokio::spawn(async move {
                let _ = axum::serve(listener, app).await;
            });
            let mut client = tokio::net::TcpStream::connect(addr).await.unwrap();
            client
                .write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
                .await
                .unwrap();
            let mut resp = String::new();
            client.read_to_string(&mut resp).await.unwrap();
            assert!(resp.contains(expected_status), "got {resp}");
            assert!(resp.contains(expected_word), "got {resp}");
            srv.abort();
        }
    }

    #[cfg(feature = "edition-hosted")]
    #[test]
    fn parse_kek_env_validates_hex_length() {
        assert!(parse_kek_env("ORCINUS_NONEXISTENT_KEK_VAR").is_err());
    }
}
