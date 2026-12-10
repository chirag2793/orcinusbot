//! Conformance kit, mock MCP server, mock HTTP server, and mock OAuth IdP
//! for Spec 005 (`T004`, `T006`, `T012`, `T016`).

pub mod conformance;
pub mod mock_http;
pub mod mock_idp;
pub mod mock_mcp;

pub use conformance::{
    ConformanceCase, ConformanceCheckResult, ConformanceReport, ConformanceSubject,
    GrantedReadTaintedOutputCase, ImmediateGrantRevocationCase, OAuthAndVaultStorageCase,
    RateLimit429AndBreakerCase, SearchProviderKind, ToolListSanitizationAndRiskCase,
    UndeclaredEgressBlockedCase, WriteAskAndSpendBudgetCase, default_conformance_cases,
    run_conformance_suite,
};
pub use mock_http::MockHttpConnectorServer;
pub use mock_idp::{MockOAuthIdp, MockOAuthIdpConfig};
pub use mock_mcp::{MockMcpConfig, MockMcpHandle, MockMcpServer, MockToolBehavior, MockToolDef};
