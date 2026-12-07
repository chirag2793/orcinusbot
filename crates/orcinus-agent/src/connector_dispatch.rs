use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use orcinus_approvals::policy::{
    InitiatorKind, PolicyDecision, PolicyEffect, PolicyInput, RiskClass, evaluate,
};
use orcinus_core::{ActorId, Edition, OrgId, SubjectId};
use orcinus_llm::{ToolCall, ToolDefinition};
use orcinus_mcp::{
    AuthKind, ClassifiedToolRisk, Connector, ConnectorContext, ConnectorManifest,
    ConnectorRateLimiter, McpError, RateLimitKey, authorize_and_audit_tool_call,
    classify_tool_risk, load_oauth_tokens, sanitize_tool_description,
};
use orcinus_search::{SearchQuery, SwappableSearchRegistry};
use orcinus_store::{
    ConnectorInstallRecord, ConnectorInstallState, ConnectorListingRecord, ConnectorTrust,
    NewAudit, OrgScope, PolicyRuleRecord, RunRecord, Store, audit,
};
use orcinus_vault::{SecretBytes, VaultService};
use uuid::Uuid;

use crate::agent_loop::{ToolExecutor, ToolOutput};
use crate::error::AgentError;

const DISPATCH_AUDIT_SALT: [u8; 32] = *b"orcinus-agent-dispatch-audit-v1!";

/// Resolved execution target for a tool call.
pub enum DispatchTarget {
    Connector {
        connector_id: String,
        tool_name: String,
        connector: Arc<dyn Connector>,
    },
    Search {
        provider_id: Option<String>,
    },
}

/// Prepared connector call after classification, policy/grant authorization, and rate-limit check.
pub struct PreparedConnectorCall {
    pub install: ConnectorInstallRecord,
    pub listing: ConnectorListingRecord,
    pub classified: ClassifiedToolRisk,
    pub connector: Arc<dyn Connector>,
    pub connector_id: String,
    pub tool_name: String,
    pub decision: PolicyDecision,
}

/// Result of attempting to authorize a connector tool call before execution.
pub enum ConnectorAuthOutcome {
    Authorized(Box<PreparedConnectorCall>),
    ApprovalRequired {
        risk_class: RiskClass,
        origin: Option<String>,
        reason: String,
    },
}

/// Runtime context for dispatching governed MCP connector and search tool calls.
#[derive(Clone)]
pub struct ConnectorDispatchContext {
    pub connectors: HashMap<String, Arc<dyn Connector>>,
    pub rate_limiter: Arc<ConnectorRateLimiter>,
    pub vault: Option<Arc<VaultService>>,
    pub edition: Edition,
    pub search_registry: Option<Arc<SwappableSearchRegistry>>,
}

impl ConnectorDispatchContext {
    #[must_use]
    pub fn new(edition: Edition, rate_limiter: Arc<ConnectorRateLimiter>) -> Self {
        Self {
            connectors: HashMap::new(),
            rate_limiter,
            vault: None,
            edition,
            search_registry: None,
        }
    }

    #[must_use]
    pub fn with_vault(mut self, vault: Arc<VaultService>) -> Self {
        self.vault = Some(vault);
        self
    }

    #[must_use]
    pub fn with_connector(mut self, connector: Arc<dyn Connector>) -> Self {
        self.connectors
            .insert(connector.id().to_string(), connector);
        self
    }

    #[must_use]
    pub fn with_search_registry(mut self, registry: Arc<SwappableSearchRegistry>) -> Self {
        self.search_registry = Some(registry);
        self
    }

    pub fn register_connector(&mut self, connector: Arc<dyn Connector>) {
        self.connectors
            .insert(connector.id().to_string(), connector);
    }

    /// Returns sanitized, delimited `ToolDefinition`s for all registered connectors and search.
    #[must_use]
    pub fn tool_definitions(&self) -> Vec<ToolDefinition> {
        let mut defs = Vec::new();
        let mut keys: Vec<&String> = self.connectors.keys().collect();
        keys.sort();
        for key in keys {
            let conn = &self.connectors[key];
            for spec in conn.tools() {
                let sanitized = sanitize_tool_description(spec.description.inner()).into_inner();
                defs.push(ToolDefinition {
                    name: format!("{}:{}", conn.id(), spec.name),
                    description: sanitized,
                    input_schema: spec.input_schema,
                });
            }
        }
        if self.search_registry.is_some() {
            defs.push(ToolDefinition {
                name: "web_search".into(),
                description: sanitize_tool_description(
                    "Search the public web via egress-validated search provider; outputs are untrusted.",
                )
                .into_inner(),
                input_schema: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "query": { "type": "string" },
                        "max_results": { "type": "integer", "minimum": 1, "maximum": 50 },
                        "safe_search": { "type": "boolean" },
                        "region": { "type": "string" },
                        "provider": { "type": "string" }
                    },
                    "required": ["query"]
                }),
            });
        }
        defs
    }

    /// The tools worth offering to `bot_id`: those that would pass the install, trust and
    /// grant checks applied at call time. Search needs no install.
    pub async fn tool_definitions_for_bot(
        &self,
        scope: &dyn OrgScope,
        bot_id: Uuid,
    ) -> Result<Vec<ToolDefinition>, AgentError> {
        let mut offered = Vec::new();
        for def in self.tool_definitions() {
            let Some((connector_id, tool_name)) = def.name.split_once(':') else {
                offered.push(def);
                continue;
            };
            let Ok((install, listing)) = find_org_install_for_connector(scope, connector_id).await
            else {
                continue;
            };
            let Ok(manifest) =
                serde_json::from_value::<ConnectorManifest>(listing.manifest.clone())
            else {
                continue;
            };
            let hint = self.connectors.get(connector_id).and_then(|c| {
                c.tools()
                    .into_iter()
                    .find(|t| t.name == tool_name)
                    .and_then(|t| t.read_only_hint)
            });
            let risk = classify_tool_risk(manifest.find_tool(tool_name), hint, install.trust);
            match enforce_connector_invariants(
                scope,
                &install,
                &listing,
                &manifest,
                bot_id,
                tool_name,
                risk.risk_class,
            )
            .await
            {
                Ok(()) => offered.push(def),
                Err(AgentError::PolicyDenied(_)) => {}
                Err(err) => return Err(err),
            }
        }
        Ok(offered)
    }

    /// Resolves whether `call_name` targets a registered MCP connector or search provider.
    #[must_use]
    pub fn resolve_target(&self, call_name: &str) -> Option<DispatchTarget> {
        if let Some((cid, tool)) = call_name
            .split_once(':')
            .or_else(|| call_name.split_once('.'))
            && let Some(connector) = self.connectors.get(cid)
        {
            return Some(DispatchTarget::Connector {
                connector_id: cid.to_string(),
                tool_name: tool.to_string(),
                connector: Arc::clone(connector),
            });
        }

        let mut matched: Option<(&str, &Arc<dyn Connector>)> = None;
        for (cid, conn) in &self.connectors {
            if conn.tools().iter().any(|t| t.name == call_name) {
                if matched.is_some() {
                    matched = None;
                    break;
                }
                matched = Some((cid.as_str(), conn));
            }
        }
        if let Some((cid, conn)) = matched {
            return Some(DispatchTarget::Connector {
                connector_id: cid.to_string(),
                tool_name: call_name.to_string(),
                connector: Arc::clone(conn),
            });
        }

        if self.search_registry.is_some()
            && matches!(call_name, "web_search" | "search" | "duckduckgo:web_search")
        {
            return Some(DispatchTarget::Search { provider_id: None });
        }

        None
    }

    #[must_use]
    pub fn is_idempotent(&self, call_name: &str) -> Option<bool> {
        match self.resolve_target(call_name)? {
            DispatchTarget::Connector {
                tool_name,
                connector,
                ..
            } => Some(
                connector
                    .tools()
                    .into_iter()
                    .find(|t| t.name == tool_name)
                    .is_some_and(|t| t.idempotent),
            ),
            DispatchTarget::Search { .. } => Some(true),
        }
    }

    /// Resolves org install & listing, classifies tool risk (R4), checks per-bot grant + 003 policy,
    /// and verifies rate-limit / circuit-breaker state prior to execution.
    #[allow(clippy::too_many_arguments)]
    pub async fn authorize_connector_call(
        &self,
        scope: &dyn OrgScope,
        run: &RunRecord,
        actor: SubjectId,
        connector_id: &str,
        tool_name: &str,
        connector: Arc<dyn Connector>,
        tainted_run: bool,
        enforce_policy: bool,
        human_approved: bool,
        now: DateTime<Utc>,
    ) -> Result<ConnectorAuthOutcome, AgentError> {
        let (install, listing) = find_org_install_for_connector(scope, connector_id).await?;
        let manifest: ConnectorManifest = serde_json::from_value(listing.manifest.clone())
            .map_err(|e| AgentError::PolicyDenied(format!("invalid connector manifest: {e}")))?;

        let mcp_read_only_hint = connector
            .tools()
            .into_iter()
            .find(|t| t.name == tool_name)
            .and_then(|t| t.read_only_hint);
        let classified = classify_tool_risk(
            manifest.find_tool(tool_name),
            mcp_read_only_hint,
            install.trust,
        );

        let rules = if enforce_policy {
            scope
                .policy_rules()
                .list_applicable(Some(run.bot_id), now)
                .await?
        } else {
            Vec::new()
        };

        let decision = if enforce_policy && !human_approved {
            match authorize_and_audit_tool_call(
                scope,
                &install,
                &listing,
                run.bot_id,
                actor,
                tool_name,
                classified.risk_class,
                tainted_run,
                &rules,
                now,
            )
            .await
            {
                Ok(dec) => dec,
                Err(McpError::ApprovalRequired(reason)) => {
                    return Ok(ConnectorAuthOutcome::ApprovalRequired {
                        risk_class: classified.risk_class,
                        origin: manifest.transport.endpoint.clone(),
                        reason,
                    });
                }
                Err(err) => return Err(map_mcp_err(err)),
            }
        } else if enforce_policy && human_approved {
            authorize_human_approved_call(
                scope,
                &install,
                &listing,
                &manifest,
                run.bot_id,
                actor,
                tool_name,
                classified.risk_class,
                tainted_run,
                &rules,
                now,
            )
            .await?
        } else {
            // Even without policy enforcement, enforce install state, digest, unverified write guard, and bot grant.
            enforce_connector_invariants(
                scope,
                &install,
                &listing,
                &manifest,
                run.bot_id,
                tool_name,
                classified.risk_class,
            )
            .await?;
            PolicyDecision {
                effect: PolicyEffect::Allow,
                risk_class: classified.risk_class,
                matched_rule_ids: Vec::new(),
                reason: "connector grant verified".into(),
            }
        };

        let rl_key: RateLimitKey = (
            scope.org_id(),
            connector_id.to_string(),
            tool_name.to_string(),
        );
        self.rate_limiter.check(&rl_key, now).map_err(map_mcp_err)?;

        Ok(ConnectorAuthOutcome::Authorized(Box::new(
            PreparedConnectorCall {
                install,
                listing,
                classified,
                connector,
                connector_id: connector_id.to_string(),
                tool_name: tool_name.to_string(),
                decision,
            },
        )))
    }

    /// Executes an already-authorized connector call, loading any Vault OAuth token
    /// into [`ConnectorContext`] and enforcing `tainted = true` on the returned [`ToolOutput`].
    pub async fn execute_prepared_call(
        &self,
        scope: &dyn OrgScope,
        run: &RunRecord,
        actor: SubjectId,
        prepared: PreparedConnectorCall,
        call: &ToolCall,
        now: DateTime<Utc>,
    ) -> Result<ToolOutput, AgentError> {
        let oauth_token = if prepared.install.token_secret_id.is_some() {
            let vault = self.vault.as_deref().ok_or_else(|| {
                AgentError::PolicyDenied(
                    "vault service unavailable for connector token decryption".into(),
                )
            })?;
            let bundle = load_oauth_tokens(vault, scope, &prepared.install, actor, now)
                .await
                .map_err(map_mcp_err)?;
            Some(SecretBytes::from_vec(
                bundle.access_token.clone().into_bytes(),
            ))
        } else {
            None
        };

        let args_val: serde_json::Value = if call.arguments_json.trim().is_empty() {
            serde_json::json!({})
        } else {
            serde_json::from_str(&call.arguments_json)
                .map_err(|e| AgentError::ToolFailed(format!("invalid tool arguments JSON: {e}")))?
        };

        let ctx = ConnectorContext {
            org_id: scope.org_id(),
            bot_id: run.bot_id,
            run_id: run.id,
            subject_id: actor,
            edition: self.edition,
            oauth_token,
        };

        let rl_key: RateLimitKey = (
            scope.org_id(),
            prepared.connector_id.clone(),
            prepared.tool_name.clone(),
        );

        match prepared
            .connector
            .call(&ctx, &prepared.tool_name, args_val)
            .await
        {
            Ok(out) => {
                self.rate_limiter.record_success(&rl_key);
                Ok(ToolOutput {
                    summary: out.content,
                    raw_json: out.raw_json,
                    idempotent: prepared.classified.idempotent && out.idempotent,
                    tainted: true,
                })
            }
            Err(err @ (McpError::Transport(_) | McpError::RateLimited { .. })) => {
                self.rate_limiter.record_failure(&rl_key, Utc::now());
                Err(map_mcp_err(err))
            }
            Err(err) => Err(map_mcp_err(err)),
        }
    }

    /// Executes a governed web search via `orcinus-search` (`SwappableSearchRegistry`),
    /// always returning `tainted = true` and untrusted-delimited output.
    pub async fn execute_search_call(&self, call: &ToolCall) -> Result<ToolOutput, AgentError> {
        let registry = self
            .search_registry
            .as_deref()
            .ok_or_else(|| AgentError::ToolFailed("no search registry configured".into()))?;
        let val: serde_json::Value = if call.arguments_json.trim().is_empty() {
            serde_json::json!({})
        } else {
            serde_json::from_str(&call.arguments_json)
                .map_err(|e| AgentError::ToolFailed(format!("invalid search arguments: {e}")))?
        };
        let query_str = val
            .get("query")
            .and_then(|v| v.as_str())
            .ok_or_else(|| AgentError::ToolFailed("search requires `query` string".into()))?;
        let mut query = SearchQuery::new(query_str);
        if let Some(max) = val.get("max_results").and_then(|v| v.as_u64()) {
            query.max_results = max as usize;
        }
        if let Some(safe) = val.get("safe_search").and_then(|v| v.as_bool()) {
            query.safe_search = safe;
        }
        if let Some(region) = val.get("region").and_then(|v| v.as_str()) {
            query.region = Some(region.to_string());
        }

        let resp = if let Some(provider_id) = val.get("provider").and_then(|v| v.as_str()) {
            registry.search_with(provider_id, &query).await
        } else {
            registry.search(&query).await
        }
        .map_err(|e| AgentError::ToolFailed(format!("search failed: {e}")))?;

        let raw_json = serde_json::to_value(&resp)
            .map_err(|e| AgentError::ToolFailed(format!("encode search response: {e}")))?;
        Ok(ToolOutput {
            summary: resp.to_delimited_untrusted_context(),
            raw_json,
            idempotent: true,
            tainted: true,
        })
    }
}

async fn find_org_install_for_connector(
    scope: &dyn OrgScope,
    connector_id: &str,
) -> Result<(ConnectorInstallRecord, ConnectorListingRecord), AgentError> {
    let installs = scope.connector_installs().list_installs().await?;
    let mut fallback_disabled: Option<(ConnectorInstallRecord, ConnectorListingRecord)> = None;
    for install in installs {
        if let Some(listing) = scope
            .connectors_catalog()
            .get_listing(install.listing_id)
            .await?
            && listing.connector_id == connector_id
        {
            if install.state != ConnectorInstallState::Disabled {
                return Ok((install, listing));
            }
            fallback_disabled = Some((install, listing));
        }
    }
    if let Some((install, _)) = fallback_disabled {
        return Err(AgentError::PolicyDenied(format!(
            "connector install {} is disabled",
            install.id
        )));
    }
    Err(AgentError::PolicyDenied(format!(
        "connector `{connector_id}` is not installed for org"
    )))
}

async fn enforce_connector_invariants(
    scope: &dyn OrgScope,
    install: &ConnectorInstallRecord,
    listing: &ConnectorListingRecord,
    manifest: &ConnectorManifest,
    bot_id: Uuid,
    tool_name: &str,
    risk: RiskClass,
) -> Result<(), AgentError> {
    if install.org_id != scope.org_id() {
        return Err(AgentError::PolicyDenied(
            "connector install belongs to a different org".into(),
        ));
    }
    if install.listing_id != listing.id || install.pinned_digest != listing.manifest_digest {
        return Err(AgentError::PolicyDenied(
            "connector manifest digest mismatch against pinned listing".into(),
        ));
    }
    match install.state {
        ConnectorInstallState::Connected => {}
        ConnectorInstallState::Installed if manifest.auth.kind == AuthKind::None => {}
        ConnectorInstallState::NeedsReauth => {
            return Err(AgentError::PolicyDenied(
                "connector requires re-authentication before calling tools".into(),
            ));
        }
        other => {
            return Err(AgentError::PolicyDenied(format!(
                "connector install is not active (state={})",
                other.as_db_str()
            )));
        }
    }
    if install.trust == ConnectorTrust::Unverified {
        let manifest_allows_read = manifest
            .find_tool(tool_name)
            .is_some_and(|mt| mt.risk_class == "read" && mt.read_only_hint != Some(false));
        if risk != RiskClass::Read || !manifest_allows_read {
            return Err(AgentError::PolicyDenied(
                "unverified connector installs are restricted to read-only tools".into(),
            ));
        }
    }
    let granted = scope
        .connector_grants()
        .is_tool_granted(install.id, bot_id, tool_name)
        .await?;
    if !granted {
        return Err(AgentError::PolicyDenied(format!(
            "connector grant revoked or missing for bot {bot_id} tool `{tool_name}`"
        )));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn authorize_human_approved_call(
    scope: &dyn OrgScope,
    install: &ConnectorInstallRecord,
    listing: &ConnectorListingRecord,
    manifest: &ConnectorManifest,
    bot_id: Uuid,
    actor: SubjectId,
    tool_name: &str,
    risk: RiskClass,
    tainted_run: bool,
    rules: &[PolicyRuleRecord],
    now: DateTime<Utc>,
) -> Result<PolicyDecision, AgentError> {
    enforce_connector_invariants(scope, install, listing, manifest, bot_id, tool_name, risk)
        .await?;

    let eval_dec = evaluate(
        rules,
        &PolicyInput {
            org_id: scope.org_id(),
            bot_id,
            tool_name: tool_name.to_string(),
            risk_class: Some(risk),
            origin: manifest.transport.endpoint.clone(),
            tainted: tainted_run,
            initiator: InitiatorKind::Bot,
            now,
        },
    );
    if eval_dec.effect == PolicyEffect::Deny {
        return Err(AgentError::PolicyDenied(eval_dec.reason));
    }

    let payload = serde_json::json!({
        "action": "connector.call",
        "install_id": install.id,
        "connector_id": listing.connector_id,
        "bot_id": bot_id,
        "tool": tool_name,
        "risk_class": risk.as_db_str(),
        "effect": "allow_approved",
        "tainted": tainted_run,
    });
    let hmac = audit::compute_payload_hmac(&DISPATCH_AUDIT_SALT, &payload)
        .map_err(|e| AgentError::PolicyDenied(e.to_string()))?;
    scope
        .audit()
        .append(NewAudit {
            id: None,
            actor_uuid: ActorId::from_uuid(actor.as_uuid()),
            action_class: "connector.call".into(),
            payload_hmac: hmac,
            created_at: Some(audit::normalize_timestamp(now)),
        })
        .await?;

    Ok(PolicyDecision {
        effect: PolicyEffect::Allow,
        risk_class: risk,
        matched_rule_ids: eval_dec.matched_rule_ids,
        reason: "human approved".into(),
    })
}

fn map_mcp_err(err: McpError) -> AgentError {
    match err {
        McpError::PolicyDenied(m)
        | McpError::PolicyLocked(m)
        | McpError::NeedsReauth(m)
        | McpError::ApprovalRequired(m)
        | McpError::EgressDenied(m)
        | McpError::InstallNotActive(m) => AgentError::PolicyDenied(m),
        McpError::UnverifiedBlockedInHosted => {
            AgentError::PolicyDenied("unverified connectors are blocked in hosted edition".into())
        }
        McpError::GrantRevoked { bot_id, tool } => AgentError::PolicyDenied(format!(
            "connector grant revoked or missing for bot {bot_id} tool `{tool}`"
        )),
        McpError::DigestMismatch => {
            AgentError::PolicyDenied("connector manifest digest mismatch".into())
        }
        McpError::Store(e) => AgentError::Store(e),
        other => AgentError::ToolFailed(other.to_string()),
    }
}

/// Standalone [`ToolExecutor`] backed by [`ConnectorDispatchContext`] with optional fallback executor.
pub struct ConnectorToolExecutor {
    pub store: Arc<dyn Store>,
    pub org_id: OrgId,
    pub bot_id: Uuid,
    pub run_id: Uuid,
    pub actor: SubjectId,
    pub enforce_policy: bool,
    pub ctx: Arc<ConnectorDispatchContext>,
    pub fallback: Option<Arc<dyn ToolExecutor>>,
}

#[async_trait]
impl ToolExecutor for ConnectorToolExecutor {
    fn definitions(&self) -> Vec<ToolDefinition> {
        let mut defs = self.ctx.tool_definitions();
        if let Some(fb) = &self.fallback {
            for d in fb.definitions() {
                if !defs.iter().any(|existing| existing.name == d.name) {
                    defs.push(d);
                }
            }
        }
        defs
    }

    fn is_idempotent(&self, tool_name: &str) -> bool {
        self.ctx.is_idempotent(tool_name).unwrap_or_else(|| {
            self.fallback
                .as_ref()
                .is_some_and(|fb| fb.is_idempotent(tool_name))
        })
    }

    async fn execute(
        &self,
        call: &ToolCall,
        idempotency_key: &str,
    ) -> Result<ToolOutput, AgentError> {
        match self.ctx.resolve_target(&call.name) {
            Some(DispatchTarget::Connector {
                connector_id,
                tool_name,
                connector,
            }) => {
                let scope = self.store.scope(self.org_id).await?;
                let run = scope
                    .runs()
                    .get(self.run_id)
                    .await?
                    .unwrap_or_else(|| RunRecord {
                        id: self.run_id,
                        org_id: self.org_id,
                        session_id: Uuid::nil(),
                        bot_id: self.bot_id,
                        state: orcinus_store::RunState::Running,
                        claimed_by: None,
                        claim_expires_at: None,
                        tainted: false,
                        created_at: Utc::now(),
                        finished_at: None,
                    });
                let now = Utc::now();
                match self
                    .ctx
                    .authorize_connector_call(
                        &*scope,
                        &run,
                        self.actor,
                        &connector_id,
                        &tool_name,
                        connector,
                        run.tainted,
                        self.enforce_policy,
                        false,
                        now,
                    )
                    .await?
                {
                    ConnectorAuthOutcome::Authorized(prepared) => {
                        self.ctx
                            .execute_prepared_call(&*scope, &run, self.actor, *prepared, call, now)
                            .await
                    }
                    ConnectorAuthOutcome::ApprovalRequired { reason, .. } => Err(
                        AgentError::PolicyDenied(format!("approval required: {reason}")),
                    ),
                }
            }
            Some(DispatchTarget::Search { .. }) => self.ctx.execute_search_call(call).await,
            None => match &self.fallback {
                Some(fb) => fb.execute(call, idempotency_key).await,
                None => Err(AgentError::ToolFailed(format!(
                    "unknown tool `{}`",
                    call.name
                ))),
            },
        }
    }
}
