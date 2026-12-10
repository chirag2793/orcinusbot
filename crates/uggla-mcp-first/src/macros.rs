macro_rules! define_catalog_connector {
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident, id = $id:literal
    ) => {
        $(#[$meta])*
        #[derive(Debug)]
        $vis struct $name {
            inner: $crate::adapter::CatalogConnectorAdapter,
        }

        impl $name {
            /// Built-in connector identifier matching `connectors/<id>.toml`.
            pub const ID: &'static str = $id;

            /// Returns the parsed built-in [`uggla_mcp::ConnectorManifest`] for this connector.
            #[must_use]
            pub fn manifest() -> uggla_mcp::ConnectorManifest {
                $crate::catalog::manifest_by_id(Self::ID)
                    .expect("built-in catalog manifest must exist")
            }

            /// Wraps an already-constructed [`$crate::adapter::CatalogConnectorAdapter`].
            pub fn from_adapter(inner: $crate::adapter::CatalogConnectorAdapter) -> Result<Self, uggla_mcp::McpError> {
                if inner.manifest().connector.id != Self::ID {
                    return Err(uggla_mcp::McpError::InvalidManifest(format!(
                        "expected connector `{}` manifest, got `{}`",
                        Self::ID,
                        inner.manifest().connector.id
                    )));
                }
                Ok(Self { inner })
            }

            /// Connects this typed connector over a running [`uggla_mcp::RmcpConnectorAdapter`].
            pub fn from_rmcp(
                trust: uggla_store::ConnectorTrust,
                adapter: std::sync::Arc<uggla_mcp::RmcpConnectorAdapter>,
            ) -> Result<Self, uggla_mcp::McpError> {
                let inner = $crate::adapter::CatalogConnectorAdapter::from_rmcp(
                    Self::manifest(),
                    trust,
                    adapter,
                )?;
                Ok(Self { inner })
            }

            /// Constructs this typed connector over an egress-guarded TLS 1.3 HTTP/JSON-RPC client.
            pub fn from_http(
                trust: uggla_store::ConnectorTrust,
                endpoint_override: Option<String>,
                egress_override: Option<uggla_mcp::ConnectorEgressGuard>,
            ) -> Result<Self, uggla_mcp::McpError> {
                let inner = $crate::adapter::CatalogConnectorAdapter::from_http(
                    Self::manifest(),
                    trust,
                    endpoint_override,
                    egress_override,
                )?;
                Ok(Self { inner })
            }

            /// Overrides the shared [`uggla_mcp::ConnectorRateLimiter`].
            #[must_use]
            pub fn with_rate_limiter(
                mut self,
                rate_limiter: std::sync::Arc<uggla_mcp::ConnectorRateLimiter>,
            ) -> Self {
                self.inner = self.inner.with_rate_limiter(rate_limiter);
                self
            }

            /// Overrides the [`uggla_mcp::ConnectorEgressGuard`].
            #[must_use]
            pub fn with_egress_guard(
                mut self,
                egress: uggla_mcp::ConnectorEgressGuard,
            ) -> Self {
                self.inner = self.inner.with_egress_guard(egress);
                self
            }

            /// Attaches a [`uggla_mcp::ByoOAuthConfig`] when supported by the connector manifest.
            pub fn with_byo_oauth(
                mut self,
                config: uggla_mcp::ByoOAuthConfig,
            ) -> Result<Self, uggla_mcp::McpError> {
                self.inner = self.inner.with_byo_oauth(config)?;
                Ok(self)
            }

            /// Overrides the maximum serialized output byte cap.
            #[must_use]
            pub fn with_max_output_bytes(mut self, max_bytes: usize) -> Self {
                self.inner = self.inner.with_max_output_bytes(max_bytes);
                self
            }

            /// Attaches a Vault-opened API key or bot token.
            #[must_use]
            pub fn with_api_key(mut self, api_key: uggla_vault::SecretBytes) -> Self {
                self.inner = self.inner.with_api_key(api_key);
                self
            }

            /// Returns the configured [`uggla_mcp::ByoOAuthConfig`], if any.
            #[must_use]
            pub const fn byo_oauth(&self) -> Option<&uggla_mcp::ByoOAuthConfig> {
                self.inner.byo_oauth()
            }

            /// Borrows the underlying [`$crate::adapter::CatalogConnectorAdapter`].
            #[must_use]
            pub const fn inner(&self) -> &$crate::adapter::CatalogConnectorAdapter {
                &self.inner
            }

            /// Consumes the typed wrapper and returns the inner [`$crate::adapter::CatalogConnectorAdapter`].
            #[must_use]
            pub fn into_inner(self) -> $crate::adapter::CatalogConnectorAdapter {
                self.inner
            }
        }

        #[async_trait::async_trait]
        impl uggla_mcp::Connector for $name {
            fn id(&self) -> &str {
                self.inner.id()
            }

            fn tools(&self) -> Vec<uggla_mcp::ToolSpec> {
                self.inner.tools()
            }

            async fn call(
                &self,
                ctx: &uggla_mcp::ConnectorContext,
                tool: &str,
                args: serde_json::Value,
            ) -> Result<uggla_mcp::ConnectorOutput, uggla_mcp::McpError> {
                self.inner.call(ctx, tool, args).await
            }

            async fn health(&self) -> Result<(), uggla_mcp::McpError> {
                self.inner.health().await
            }
        }
    };
}

pub(crate) use define_catalog_connector;
