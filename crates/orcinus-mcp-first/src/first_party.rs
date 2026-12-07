//! First-party connectors (`T020`, `FR-011`):
//! Discord, Google Meet, and MediaGen (`RiskClass::Spend` with `BudgetService` reserve/settle).

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::Utc;
use orcinus_approvals::policy::RiskClass;
use orcinus_llm::budget::{BudgetService, OnCapAction, ReserveOutcome};
use orcinus_mcp::{
    Connector, ConnectorContext, ConnectorEgressGuard, ConnectorManifest, ConnectorOutput,
    ConnectorRateLimiter, McpError, RmcpConnectorAdapter, ToolSpec,
};
use orcinus_store::{ConnectorTrust, OrgScope};
use orcinus_vault::SecretBytes;
use serde_json::Value;
use uuid::Uuid;

use crate::adapter::CatalogConnectorAdapter;
use crate::catalog::{first_party_manifests, manifest_by_id};
use crate::macros::define_catalog_connector;

/// Default estimated reservation for `generate_image` (0.05 EUR = 50,000 micro-EUR).
pub const DEFAULT_IMAGE_COST_MICRO_EUR: i64 = 50_000;
/// Default estimated reservation for `generate_video` (0.50 EUR = 500,000 micro-EUR).
pub const DEFAULT_VIDEO_COST_MICRO_EUR: i64 = 500_000;

define_catalog_connector!(
    /// First-party Discord connector (`connectors/discord.toml`).
    pub struct DiscordConnector,
    id = "discord"
);

define_catalog_connector!(
    /// First-party Google Meet connector (`connectors/meet.toml`).
    pub struct MeetConnector,
    id = "meet"
);

/// Bound org budget configuration used by [`MediaGenConnector`] during [`Connector::call`].
#[derive(Clone)]
pub struct MediaGenBudgetConfig {
    pub scope: Arc<dyn OrgScope>,
    pub budget_id: Uuid,
}

impl fmt::Debug for MediaGenBudgetConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MediaGenBudgetConfig")
            .field("org_id", &self.scope.org_id())
            .field("budget_id", &self.budget_id)
            .finish()
    }
}

/// First-party MediaGen connector (`connectors/mediagen.toml`) enforcing
/// [`RiskClass::Spend`] and atomic budget reserve/settle/release via [`BudgetService`].
pub struct MediaGenConnector {
    inner: CatalogConnectorAdapter,
    budget: Option<MediaGenBudgetConfig>,
    image_cost_micro_eur: i64,
    video_cost_micro_eur: i64,
}

impl fmt::Debug for MediaGenConnector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MediaGenConnector")
            .field("inner", &self.inner)
            .field("budget", &self.budget)
            .field("image_cost_micro_eur", &self.image_cost_micro_eur)
            .field("video_cost_micro_eur", &self.video_cost_micro_eur)
            .finish()
    }
}

impl MediaGenConnector {
    /// Built-in connector identifier (`"mediagen"`).
    pub const ID: &'static str = "mediagen";

    /// Returns the parsed built-in [`ConnectorManifest`] for `mediagen`.
    #[must_use]
    pub fn manifest() -> ConnectorManifest {
        manifest_by_id(Self::ID).expect("built-in mediagen manifest must exist")
    }

    /// Wraps an already-constructed [`CatalogConnectorAdapter`] after verifying it is `mediagen`.
    pub fn from_adapter(inner: CatalogConnectorAdapter) -> Result<Self, McpError> {
        if inner.manifest().connector.id != Self::ID {
            return Err(orcinus_mcp::McpError::InvalidManifest(format!(
                "expected connector `{}` manifest, got `{}`",
                Self::ID,
                inner.manifest().connector.id
            )));
        }
        Ok(Self {
            inner,
            budget: None,
            image_cost_micro_eur: DEFAULT_IMAGE_COST_MICRO_EUR,
            video_cost_micro_eur: DEFAULT_VIDEO_COST_MICRO_EUR,
        })
    }

    /// Connects `mediagen` over a running [`RmcpConnectorAdapter`].
    pub fn from_rmcp(
        trust: ConnectorTrust,
        adapter: Arc<RmcpConnectorAdapter>,
    ) -> Result<Self, McpError> {
        let inner = CatalogConnectorAdapter::from_rmcp(Self::manifest(), trust, adapter)?;
        Self::from_adapter(inner)
    }

    /// Constructs `mediagen` over an egress-guarded TLS 1.3 HTTP/JSON-RPC client.
    pub fn from_http(
        trust: ConnectorTrust,
        endpoint_override: Option<String>,
        egress_override: Option<ConnectorEgressGuard>,
    ) -> Result<Self, McpError> {
        let inner = CatalogConnectorAdapter::from_http(
            Self::manifest(),
            trust,
            endpoint_override,
            egress_override,
        )?;
        Self::from_adapter(inner)
    }

    /// Binds an org scope and `budget_id` so [`Connector::call`] automatically reserves
    /// and settles spend against `scope.budgets()`.
    #[must_use]
    pub fn with_budget(mut self, scope: Arc<dyn OrgScope>, budget_id: Uuid) -> Self {
        self.budget = Some(MediaGenBudgetConfig { scope, budget_id });
        self
    }

    /// Overrides default estimated costs (micro-EUR) for image and video generation tools.
    #[must_use]
    pub fn with_default_costs(mut self, image_micro_eur: i64, video_micro_eur: i64) -> Self {
        self.image_cost_micro_eur = image_micro_eur;
        self.video_cost_micro_eur = video_micro_eur;
        self
    }

    /// Overrides the shared [`ConnectorRateLimiter`].
    #[must_use]
    pub fn with_rate_limiter(mut self, rate_limiter: Arc<ConnectorRateLimiter>) -> Self {
        self.inner = self.inner.with_rate_limiter(rate_limiter);
        self
    }

    /// Overrides the [`ConnectorEgressGuard`].
    #[must_use]
    pub fn with_egress_guard(mut self, egress: ConnectorEgressGuard) -> Self {
        self.inner = self.inner.with_egress_guard(egress);
        self
    }

    /// Overrides the maximum serialized output byte cap.
    #[must_use]
    pub fn with_max_output_bytes(mut self, max_bytes: usize) -> Self {
        self.inner = self.inner.with_max_output_bytes(max_bytes);
        self
    }

    /// Attaches a Vault-opened API key.
    #[must_use]
    pub fn with_api_key(mut self, api_key: SecretBytes) -> Self {
        self.inner = self.inner.with_api_key(api_key);
        self
    }

    /// Borrows the underlying [`CatalogConnectorAdapter`].
    #[must_use]
    pub const fn inner(&self) -> &CatalogConnectorAdapter {
        &self.inner
    }

    /// Computes the reservation amount in micro-EUR for a spend tool call.
    pub fn estimate_cost_micro_eur(&self, tool: &str, args: &Value) -> Result<i64, McpError> {
        if let Some(raw_est) = args.get("estimated_micro_eur") {
            let amount = raw_est.as_i64().ok_or_else(|| {
                McpError::SchemaValidation("estimated_micro_eur must be an integer".into())
            })?;
            if amount <= 0 {
                return Err(McpError::SchemaValidation(
                    "estimated_micro_eur must be positive".into(),
                ));
            }
            return Ok(amount);
        }
        let default_cost = match tool {
            "generate_image" => self.image_cost_micro_eur,
            "generate_video" => self.video_cost_micro_eur,
            _ => self.image_cost_micro_eur,
        };
        if default_cost <= 0 {
            return Err(McpError::PolicyDenied(
                "mediagen default spend cost must be positive".into(),
            ));
        }
        Ok(default_cost)
    }

    /// Executes a `mediagen` tool call with explicit `scope` and `budget_id`:
    /// - Read tools (`list_models`, `get_generation_status`) run directly without spend reservation.
    /// - Spend tools (`generate_image`, `generate_video`) reserve from `scope.budgets()` via
    ///   [`BudgetService::reserve`], fail closed on budget exhaustion, release on transport error,
    ///   and settle actual cost via [`BudgetService::settle`] on success.
    pub async fn call_with_budget(
        &self,
        ctx: &ConnectorContext,
        scope: &dyn OrgScope,
        budget_id: Uuid,
        tool: &str,
        args: Value,
    ) -> Result<ConnectorOutput, McpError> {
        let specs = self.tools();
        let spec = specs
            .iter()
            .find(|t| t.name == tool)
            .ok_or_else(|| McpError::ToolNotFound {
                tool: tool.to_string(),
            })?;

        if spec.risk_class != RiskClass::Spend {
            return self.inner.call(ctx, tool, args).await;
        }

        let estimated = self.estimate_cost_micro_eur(tool, &args)?;
        let now = Utc::now();
        let outcome = BudgetService::reserve(
            scope,
            budget_id,
            ctx.run_id,
            estimated,
            ctx.subject_id,
            now,
        )
        .await
        .map_err(|e| McpError::PolicyDenied(format!("mediagen budget reserve failed: {e}")))?;

        let reservation = match outcome {
            ReserveOutcome::Reserved(rec) => rec,
            ReserveOutcome::CapReached {
                budget_id,
                action,
                cap_micro_eur,
                spent_micro_eur,
                reserved_micro_eur,
            } => {
                let msg = format!(
                    "mediagen budget {budget_id} cap reached ({spent_micro_eur}+{reserved_micro_eur}/{cap_micro_eur} micro-EUR)"
                );
                return match action {
                    OnCapAction::Ask => Err(McpError::ApprovalRequired(msg)),
                    OnCapAction::Stop | OnCapAction::Degrade => Err(McpError::PolicyDenied(msg)),
                };
            }
        };

        let call_res = self.inner.call(ctx, tool, args).await;
        match call_res {
            Ok(out) => {
                let actual = out
                    .raw_json
                    .get("actual_micro_eur")
                    .and_then(Value::as_i64)
                    .filter(|&v| v >= 0)
                    .unwrap_or(estimated);
                if let Err(err) = BudgetService::settle(scope, reservation.id, actual).await {
                    let _ = BudgetService::release(scope, reservation.id).await;
                    return Err(McpError::PolicyDenied(format!(
                        "mediagen budget settle failed: {err}"
                    )));
                }
                debug_assert!(out.tainted);
                Ok(out)
            }
            Err(err) => {
                let _ = BudgetService::release(scope, reservation.id).await;
                Err(err)
            }
        }
    }
}

#[async_trait]
impl Connector for MediaGenConnector {
    fn id(&self) -> &str {
        self.inner.id()
    }

    fn tools(&self) -> Vec<ToolSpec> {
        let mut tools = self.inner.tools();
        for tool in &mut tools {
            if matches!(tool.name.as_str(), "generate_image" | "generate_video") {
                tool.risk_class = RiskClass::Spend;
                tool.idempotent = false;
            }
        }
        tools
    }

    async fn call(
        &self,
        ctx: &ConnectorContext,
        tool: &str,
        args: Value,
    ) -> Result<ConnectorOutput, McpError> {
        let specs = self.tools();
        let spec = specs
            .iter()
            .find(|t| t.name == tool)
            .ok_or_else(|| McpError::ToolNotFound {
                tool: tool.to_string(),
            })?;

        if spec.risk_class != RiskClass::Spend {
            return self.inner.call(ctx, tool, args).await;
        }

        let Some(ref cfg) = self.budget else {
            return Err(McpError::PolicyDenied(
                "mediagen spend tool requires a configured org budget".into(),
            ));
        };
        self.call_with_budget(ctx, cfg.scope.as_ref(), cfg.budget_id, tool, args)
            .await
    }

    async fn health(&self) -> Result<(), McpError> {
        self.inner.health().await
    }
}

/// Namespace & catalog helpers for all First-Party connectors.
#[derive(Debug, Clone, Copy, Default)]
pub struct FirstPartyConnectors;

impl FirstPartyConnectors {
    /// Stable connector IDs for First-Party connectors.
    pub const IDS: &'static [&'static str] = &[
        DiscordConnector::ID,
        MeetConnector::ID,
        MediaGenConnector::ID,
    ];

    /// Returns all parsed First-Party [`ConnectorManifest`] definitions.
    #[must_use]
    pub fn manifests() -> Vec<ConnectorManifest> {
        first_party_manifests()
    }
}
