#[cfg(all(feature = "edition-hosted", feature = "edition-local"))]
compile_error!(
    "Features `edition-hosted` and `edition-local` are mutually exclusive; enable only one."
);

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

#[cfg(test)]
use axum::Router;
#[cfg(test)]
use orcinus_agent::build_default_server_router;
use orcinus_core::Edition;
use orcinus_store::Store;

#[cfg(test)]
#[derive(Clone)]
struct AppState {
    store: Arc<dyn Store>,
    edition: Edition,
}

#[cfg(test)]
fn build_router(state: AppState) -> Router {
    build_default_server_router(state.store, state.edition)
}

#[cfg(feature = "edition-local")]
async fn run() -> Result<(), Box<dyn std::error::Error>> {
    use orcinus_store_sqlite::keying::resolve_db_key;
    use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
    use secrecy::SecretString;

    let db_path = PathBuf::from(
        std::env::var("ORCINUS_DB_PATH").unwrap_or_else(|_| "./orcinus-local.db".to_string()),
    );
    let credentials_file = db_path.with_extension("credentials.json");
    let model_file = db_path.with_extension("model.json");
    let salt_path = db_path.with_extension("salt");
    let db_salt_path = salt_path.clone();
    let tombstone_file = db_path.with_extension("tombstones.json");
    let sandbox_dir = db_path.with_extension("sandboxes");
    let vault_salt_path = db_path.with_extension("vault.salt");
    let passphrase =
        orcinus_agent::runtime::secret_env("ORCINUS_DB_PASSPHRASE").map(SecretString::from);
    let passphrase_for_vault = passphrase.clone();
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
    let vault_passphrase = passphrase_for_vault.filter(|_| db_salt_path.exists());
    // The vault key comes from wherever the database key does, so adding or removing
    // ORCINUS_DB_PASSPHRASE later cannot silently change it.
    let vault_kek = resolve_db_key(
        &SqliteKeySource::KeychainOrPassphrase {
            service: "orcinusbot".to_string(),
            account: "vault-kek".to_string(),
            passphrase: vault_passphrase,
            salt_path: vault_salt_path.clone(),
        },
        vault_salt_path.exists(),
    )?;
    let mut keys = orcinus_agent::runtime::local_keys(vault_kek)?;
    keys.tombstone_file = Some(tombstone_file);
    keys.sandbox_dir = Some(sandbox_dir);
    keys.credentials_file = Some(credentials_file);
    keys.model_file = Some(model_file);
    let app = orcinus_agent::build_runtime_router(store, Edition::Local, keys).await?;
    tracing::info!(%addr, sandbox = orcinus_sandbox::CORE_CRATE, "server-local listening");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    // The peer address is how the starting password is limited to this computer.
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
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
        let _ = Edition::Local;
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
