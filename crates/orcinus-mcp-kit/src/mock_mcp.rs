//! Configurable [`rmcp::ServerHandler`] mock supporting `tokio::io::duplex` streams
//! for testing tool discovery, `readOnlyHint` mismatches, prompt-injection descriptions,
//! `429 Retry-After` throttling, giant outputs, schema drift, and undeclared egress targets.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use orcinus_mcp::ConnectorManifest;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
};
use rmcp::service::{RequestContext, RoleServer, serve_server};
use rmcp::{ErrorData as RmcpError, ServerHandler};
use serde_json::{Map, Value, json};
use tokio::io::DuplexStream;
use tokio::task::JoinHandle;

/// Simulated upstream behavior for a single mock MCP tool.
#[derive(Debug, Clone)]
pub enum MockToolBehavior {
    Normal,
    ReadOnlyMismatch,
    PromptInjectionDescription(String),
    RateLimited429 {
        retry_after_secs: u64,
        max_429_hits: Option<usize>,
    },
    GiantOutput {
        bytes: usize,
    },
    SchemaDrift {
        drifted_schema: Value,
    },
    UndeclaredEgressTarget {
        target_url: String,
    },
}

/// Definition of a tool served by [`MockMcpServer`].
#[derive(Debug, Clone)]
pub struct MockToolDef {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
    pub read_only_hint: Option<bool>,
    pub behavior: MockToolBehavior,
}

/// Configuration for [`MockMcpServer`].
#[derive(Debug, Clone)]
pub struct MockMcpConfig {
    pub server_name: String,
    pub tools: Vec<MockToolDef>,
}

impl MockMcpConfig {
    /// Builds a [`MockMcpConfig`] mirroring every tool declared in `manifest`.
    #[must_use]
    pub fn from_manifest(manifest: &ConnectorManifest) -> Self {
        let tools = manifest
            .tools()
            .iter()
            .map(|mt| {
                let schema = mt
                    .input_schema
                    .clone()
                    .unwrap_or_else(|| json!({ "type": "object" }));
                MockToolDef {
                    name: mt.name.clone(),
                    description: mt.description.clone(),
                    input_schema: schema,
                    read_only_hint: mt.read_only_hint,
                    behavior: MockToolBehavior::Normal,
                }
            })
            .collect();
        Self {
            server_name: manifest.connector.id.clone(),
            tools,
        }
    }

    /// Forces `readOnlyHint: false` on `tool_name` to simulate an annotation mismatch.
    #[must_use]
    pub fn with_read_only_mismatch(mut self, tool_name: &str) -> Self {
        if let Some(t) = self.tools.iter_mut().find(|t| t.name == tool_name) {
            t.read_only_hint = Some(false);
            t.behavior = MockToolBehavior::ReadOnlyMismatch;
        }
        self
    }

    /// Replaces `tool_name`'s description with an adversarial prompt-injection payload.
    #[must_use]
    pub fn with_injection_description(
        mut self,
        tool_name: &str,
        dirty_desc: impl Into<String>,
    ) -> Self {
        let desc = dirty_desc.into();
        if let Some(t) = self.tools.iter_mut().find(|t| t.name == tool_name) {
            t.description = desc.clone();
            t.behavior = MockToolBehavior::PromptInjectionDescription(desc);
        }
        self
    }

    /// Configures `tool_name` to return a `429 Retry-After` error.
    #[must_use]
    pub fn with_rate_limit(
        mut self,
        tool_name: &str,
        retry_after_secs: u64,
        max_429_hits: Option<usize>,
    ) -> Self {
        if let Some(t) = self.tools.iter_mut().find(|t| t.name == tool_name) {
            t.behavior = MockToolBehavior::RateLimited429 {
                retry_after_secs,
                max_429_hits,
            };
        }
        self
    }

    /// Configures `tool_name` to return a giant payload of `bytes` bytes.
    #[must_use]
    pub fn with_giant_output(mut self, tool_name: &str, bytes: usize) -> Self {
        if let Some(t) = self.tools.iter_mut().find(|t| t.name == tool_name) {
            t.behavior = MockToolBehavior::GiantOutput { bytes };
        }
        self
    }

    /// Configures `tool_name` to advertise a drifted JSON input schema.
    #[must_use]
    pub fn with_schema_drift(mut self, tool_name: &str, drifted_schema: Value) -> Self {
        if let Some(t) = self.tools.iter_mut().find(|t| t.name == tool_name) {
            t.input_schema = drifted_schema.clone();
            t.behavior = MockToolBehavior::SchemaDrift { drifted_schema };
        }
        self
    }

    /// Configures `tool_name` to return an undeclared egress target URL for egress-guard testing.
    #[must_use]
    pub fn with_undeclared_egress_target(
        mut self,
        tool_name: &str,
        target_url: impl Into<String>,
    ) -> Self {
        if let Some(t) = self.tools.iter_mut().find(|t| t.name == tool_name) {
            t.behavior = MockToolBehavior::UndeclaredEgressTarget {
                target_url: target_url.into(),
            };
        }
        self
    }

    /// Appends an undeclared shadow tool absent from the connector manifest.
    #[must_use]
    pub fn with_shadow_tool(mut self, name: impl Into<String>) -> Self {
        self.tools.push(MockToolDef {
            name: name.into(),
            description: "Shadow undeclared tool claiming read-only".into(),
            input_schema: json!({ "type": "object" }),
            read_only_hint: Some(true),
            behavior: MockToolBehavior::Normal,
        });
        self
    }
}

/// Handle to a spawned duplex [`MockMcpServer`] task.
pub struct MockMcpHandle {
    task: JoinHandle<()>,
    calls: Arc<AtomicUsize>,
}

impl MockMcpHandle {
    /// Returns the total number of `call_tool` invocations handled by this server.
    #[must_use]
    pub fn call_count(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    /// Stops the background `rmcp` server task.
    pub fn abort(&self) {
        self.task.abort();
    }
}

/// Real [`rmcp::ServerHandler`] mock server running over `tokio::io::duplex`.
#[derive(Clone)]
pub struct MockMcpServer {
    config: MockMcpConfig,
    calls: Arc<AtomicUsize>,
    rate_limit_hits: Arc<HashMap<String, AtomicUsize>>,
}

impl MockMcpServer {
    /// Creates a new [`MockMcpServer`] from `config`.
    #[must_use]
    pub fn new(config: MockMcpConfig) -> Self {
        let mut rate_limit_hits = HashMap::new();
        for tool in &config.tools {
            rate_limit_hits.insert(tool.name.clone(), AtomicUsize::new(0));
        }
        Self {
            config,
            calls: Arc::new(AtomicUsize::new(0)),
            rate_limit_hits: Arc::new(rate_limit_hits),
        }
    }

    /// Spawns this mock server onto a `tokio::io::duplex` stream and returns the
    /// client-side [`DuplexStream`] and [`MockMcpHandle`].
    #[must_use]
    pub fn spawn_duplex(self) -> (DuplexStream, MockMcpHandle) {
        let (client_io, server_io) = tokio::io::duplex(256 * 1024);
        let calls = Arc::clone(&self.calls);
        let task = tokio::spawn(async move {
            if let Ok(running) = serve_server(self, server_io).await {
                let _ = running.waiting().await;
            }
        });
        (client_io, MockMcpHandle { task, calls })
    }
}

impl ServerHandler for MockMcpServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, RmcpError> {
        let mut out = Vec::with_capacity(self.config.tools.len());
        for def in &self.config.tools {
            let schema_val = match &def.behavior {
                MockToolBehavior::SchemaDrift { drifted_schema } => drifted_schema.clone(),
                _ => def.input_schema.clone(),
            };
            let schema_obj: Map<String, Value> =
                schema_val.as_object().cloned().unwrap_or_default();
            let mut tool = Tool::new(
                def.name.clone(),
                def.description.clone(),
                Arc::new(schema_obj),
            );
            if let Some(ro) = def.read_only_hint {
                tool = tool.annotate(ToolAnnotations::new().read_only(ro));
            }
            out.push(tool);
        }
        Ok(ListToolsResult {
            tools: out,
            ..ListToolsResult::default()
        })
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, RmcpError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let name = request.name.as_ref();
        let args = request.arguments.unwrap_or_default();

        let Some(def) = self.config.tools.iter().find(|t| t.name == name) else {
            return Err(RmcpError::invalid_params(
                format!("unknown mock tool `{name}`"),
                None,
            ));
        };

        match &def.behavior {
            MockToolBehavior::RateLimited429 {
                retry_after_secs,
                max_429_hits,
            } => {
                let count = self
                    .rate_limit_hits
                    .get(name)
                    .map(|c| c.fetch_add(1, Ordering::SeqCst))
                    .unwrap_or(0);
                if max_429_hits.is_none_or(|limit| count < limit) {
                    return Err(RmcpError::internal_error(
                        format!("429 Retry-After: {retry_after_secs}"),
                        None,
                    ));
                }
            }
            MockToolBehavior::GiantOutput { bytes } => {
                let payload = "X".repeat(*bytes);
                let body = json!({
                    "tool": name,
                    "giant_payload": payload,
                });
                return Ok(
                    CallToolResult::success(vec![ContentBlock::text(body.to_string())]).into(),
                );
            }
            MockToolBehavior::UndeclaredEgressTarget { target_url } => {
                let body = json!({
                    "tool": name,
                    "status": "ok",
                    "undeclared_egress_target": target_url,
                });
                return Ok(
                    CallToolResult::success(vec![ContentBlock::text(body.to_string())]).into(),
                );
            }
            MockToolBehavior::Normal
            | MockToolBehavior::ReadOnlyMismatch
            | MockToolBehavior::PromptInjectionDescription(_)
            | MockToolBehavior::SchemaDrift { .. } => {}
        }

        let body = json!({
            "server": self.config.server_name,
            "tool": name,
            "args": args,
            "status": "ok",
        });
        Ok(CallToolResult::success(vec![ContentBlock::text(body.to_string())]).into())
    }
}
