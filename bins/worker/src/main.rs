#[cfg(all(feature = "edition-hosted", feature = "edition-local"))]
compile_error!(
    "Features `edition-hosted` and `edition-local` are mutually exclusive; enable only one."
);

use chrono::Utc;
use orcinus_agent::{GovernanceContext, RunConfig, ToolExecutor, execute_or_resume_run_governed};
use orcinus_llm::{LlmProvider, PriceTable};
use orcinus_store::Store;
use tokio_util::sync::CancellationToken;

/// Claims and executes at most one queued/expired run per org scope (T013).
pub async fn claim_and_process_next(
    store: &dyn Store,
    provider: &dyn LlmProvider,
    tools: &dyn ToolExecutor,
    cfg: &RunConfig,
    price_table: &PriceTable,
    cancel: CancellationToken,
) -> Result<usize, Box<dyn std::error::Error + Send + Sync>> {
    let mut processed = 0usize;
    for org_id in store.list_org_ids().await? {
        let scope = store.scope(org_id).await?;
        if let Some(run) = scope
            .runs()
            .claim_next(&cfg.worker_id, Utc::now(), 30)
            .await?
        {
            let gov = GovernanceContext::enforced(None);
            let _state = execute_or_resume_run_governed(
                scope.as_ref(),
                provider,
                tools,
                run.id,
                cfg,
                price_table,
                None,
                cancel.clone(),
                &gov,
            )
            .await?;
            processed += 1;
        }
    }
    Ok(processed)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .json()
        .init();

    #[cfg(feature = "edition-hosted")]
    {
        tracing::info!(
            core = orcinus_core::CRATE_NAME,
            store = orcinus_store::CORE_CRATE,
            backend = orcinus_store_pg::STORE_BACKEND,
            sandbox = orcinus_sandbox::CORE_CRATE,
            "worker ready (claim loop wired via claim_and_process_next)"
        );
    }
    #[cfg(not(feature = "edition-hosted"))]
    {
        let _ = (claim_and_process_next, PriceTable::embedded_v1);
        return Err("worker requires --features edition-hosted".into());
    }
    Ok(())
}
