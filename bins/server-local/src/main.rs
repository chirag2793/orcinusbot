#[cfg(all(feature = "edition-hosted", feature = "edition-local"))]
compile_error!(
    "Features `edition-hosted` and `edition-local` are mutually exclusive; enable only one."
);

use std::net::SocketAddr;
use std::path::PathBuf;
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

#[cfg(feature = "edition-local")]
async fn run() -> Result<(), Box<dyn std::error::Error>> {
    use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
    use secrecy::SecretString;

    let db_path = PathBuf::from(
        std::env::var("ORCINUS_DB_PATH").unwrap_or_else(|_| "./orcinus-local.db".to_string()),
    );
    let salt_path = db_path.with_extension("salt");
    let passphrase = std::env::var("ORCINUS_DB_PASSPHRASE")
        .ok()
        .map(SecretString::from);

    let store = Arc::new(
        SqliteStore::open(SqliteStoreConfig {
            db_path,
            key_source: SqliteKeySource::KeychainOrPassphrase {
                service: "orcinusbot".to_string(),
                account: "local-store".to_string(),
                passphrase,
                salt_path,
            },
            audit_kek: None,
            max_connections: 4,
        })
        .await?,
    );
    store.migrate().await?;
    let _ = store.local_scope().await?;

    let addr: SocketAddr = std::env::var("ORCINUS_BIND_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8081".to_string())
        .parse()?;
    let app = build_router(AppState {
        store,
        edition: Edition::Local,
    });
    tracing::info!(%addr, sandbox = orcinus_sandbox::CORE_CRATE, "server-local listening");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .json()
        .init();

    #[cfg(feature = "edition-local")]
    {
        run().await?;
    }
    #[cfg(not(feature = "edition-local"))]
    {
        let _ = (build_router, Edition::Local);
        return Err("server-local requires --features edition-local".into());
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
                    Err(StoreError::Backend("sqlite locked".into()))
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
                edition: Edition::Local,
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
}
