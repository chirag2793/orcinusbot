#[cfg(all(feature = "edition-hosted", feature = "edition-local"))]
compile_error!(
    "Features `edition-hosted` and `edition-local` are mutually exclusive; enable only one."
);

#[cfg(feature = "edition-hosted")]
async fn run() -> Result<(), Box<dyn std::error::Error>> {
    use std::sync::Arc;

    use orcinus_core::Edition;
    use orcinus_store::Store;
    use orcinus_store_pg::{PgStore, PgStoreConfig};

    let app_url =
        std::env::var("ORCINUS_PG_URL").map_err(|_| "ORCINUS_PG_URL must be set for worker")?;
    let ca_pem = match std::env::var("ORCINUS_PG_CA_FILE") {
        Ok(path) => Some(std::fs::read(path)?),
        Err(_) => None,
    };
    let mut audit_kek = [0u8; 32];
    hex::decode_to_slice(
        std::env::var("ORCINUS_AUDIT_KEK_HEX")?.trim(),
        &mut audit_kek,
    )
    .map_err(|_| "ORCINUS_AUDIT_KEK_HEX must be 64 hex characters")?;
    let store = Arc::new(
        PgStore::connect(PgStoreConfig {
            app_url,
            provisioning_url: std::env::var("ORCINUS_PG_PROVISIONING_URL").ok(),
            ca_pem,
            audit_kek,
            max_connections: 8,
        })
        .await?,
    );
    store.migrate().await?;

    orcinus_agent::runtime::install_crypto_provider();
    let keys = orcinus_agent::runtime::hosted_keys_from_env()?;
    orcinus_agent::run_worker(store, Edition::Hosted, keys).await?;
    Ok(())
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
        return Err("worker requires --features edition-hosted".into());
    }
    Ok(())
}
