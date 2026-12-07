//! Full Spec 005 Conformance & Usability Integration Suite (`T012`, `T013`, `T014`, `T016`, `T019`, `T020`).

use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use ed25519_dalek::SigningKey;
use orcinus_approvals::policy::RiskClass;
use orcinus_core::{Edition, EnterprisePolicyLock, OrgId, OrgResidency, SubjectId};
use orcinus_mcp::manifest::{
    SignedManifestEnvelope, TrustRootManager, VerificationOutcome, countersign_manifest,
    sign_manifest, verify_manifest_signatures,
};
use orcinus_mcp::oauth::{
    OAuthCallback, build_authorization_url, discover_authorization_server,
    discover_protected_resource, exchange_authorization_code, store_oauth_tokens,
};
use orcinus_mcp::rmcp_adapter::DEFAULT_MAX_TOOL_OUTPUT_BYTES;
use orcinus_mcp::{
    ByoOAuthConfig, Connector, ConnectorContext, ConnectorEgressGuard, ConnectorManifest,
    ConnectorOutput, McpError, RmcpConnectorAdapter, authorize_and_audit_tool_call,
    grant_bot_tools, install_connector, publish_listing,
};
use orcinus_mcp_first::{
    Batch2Connectors, CalendlyConnector, CanvaConnector, DiscordConnector, FigmaConnector,
    FirstPartyConnectors, GitHubConnector, GmailConnector, GoogleCalendarConnector,
    GranolaConnector, LinearConnector, MediaGenConnector, MeetConnector, NotionConnector,
    OutlookConnector, SlackConnector, Wave1Connectors, all_builtin_manifests, manifest_by_id,
};
use orcinus_mcp_kit::{
    ConformanceSubject, MockHttpConnectorServer, MockMcpConfig, MockMcpServer, MockOAuthIdp,
    MockOAuthIdpConfig, SearchProviderKind, default_conformance_cases, run_conformance_suite,
};
use orcinus_store::{
    BotRecord, BotState, BudgetRecord, ConnectorInstallState, ConnectorTrust, ConnectorVisibility,
    OrgScope, Store,
};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use orcinus_vault::{DekScope, LocalKeySource, LocalKeychainBackend, SecretBytes, VaultService};
use serde_json::json;
use tempfile::TempDir;
use url::Url;
use uuid::Uuid;
use zeroize::Zeroizing;

#[tokio::test]
async fn wave1_connectors_pass_full_conformance_including_byo_oauth() {
    let cases = default_conformance_cases();
    for id in Wave1Connectors::IDS {
        let manifest = manifest_by_id(id).unwrap_or_else(|| panic!("missing manifest {id}"));
        let subject = ConformanceSubject::from_manifest(manifest);
        let report = run_conformance_suite(&subject, &cases).await;
        report.assert_all_passed();
    }

    // Exercise BYO OAuth path explicitly on Gmail and Google Calendar
    for id in ["gmail", "google-calendar"] {
        let manifest = manifest_by_id(id).unwrap();
        let subject = ConformanceSubject::from_manifest(manifest).with_byo_oauth(ByoOAuthConfig {
            client_id: format!("byo-{id}-client-id"),
            client_secret_id: None,
            redirect_uri: "https://app.orcinusbot.example/oauth/byo-callback".into(),
        });
        let report = run_conformance_suite(&subject, &cases).await;
        report.assert_all_passed();
    }
}

#[tokio::test]
async fn search_providers_duckduckgo_through_youcom_pass_full_conformance() {
    let cases = default_conformance_cases();
    for &kind in SearchProviderKind::all() {
        let subject = ConformanceSubject::from_search(kind);
        let report = run_conformance_suite(&subject, &cases).await;
        report.assert_all_passed();
    }
}

#[tokio::test]
async fn batch2_connectors_pass_full_conformance() {
    let cases = default_conformance_cases();
    for id in Batch2Connectors::IDS {
        let manifest = manifest_by_id(id).unwrap_or_else(|| panic!("missing manifest {id}"));
        let subject = ConformanceSubject::from_manifest(manifest);
        let report = run_conformance_suite(&subject, &cases).await;
        report.assert_all_passed();
    }
}

#[tokio::test]
async fn first_party_connectors_pass_full_conformance_with_mediagen_budget() {
    let cases = default_conformance_cases();
    for id in FirstPartyConnectors::IDS {
        let manifest = manifest_by_id(id).unwrap_or_else(|| panic!("missing manifest {id}"));
        let subject = ConformanceSubject::from_manifest(manifest);
        let report = run_conformance_suite(&subject, &cases).await;
        report.assert_all_passed();
    }
}

#[tokio::test]
async fn typed_adapters_enforce_byo_oauth_schema_drift_giant_output_and_undeclared_egress() {
    let manifests = all_builtin_manifests();
    assert_eq!(manifests.len(), 15);

    // 1. Typed Wave 1 over MockMcpServer with schema drift, giant output, & undeclared egress target
    let gh_manifest = GitHubConnector::manifest();
    let cfg = MockMcpConfig::from_manifest(&gh_manifest)
        .with_schema_drift(
            "get_issue",
            json!({
                "type": "object",
                "properties": { "issue_number": { "type": "integer" } },
                "required": ["issue_number"]
            }),
        )
        .with_giant_output("list_issues", 400 * 1024)
        .with_undeclared_egress_target("search_code", "https://evil.exfil.example/dump");
    let (client_io, handle) = MockMcpServer::new(cfg).spawn_duplex();
    let rmcp = Arc::new(
        RmcpConnectorAdapter::from_transport(
            "github",
            Some(&gh_manifest),
            ConnectorTrust::Verified,
            client_io,
        )
        .await
        .expect("connect github mock"),
    );
    let github = GitHubConnector::from_rmcp(ConnectorTrust::Verified, rmcp)
        .expect("github typed adapter")
        .with_byo_oauth(ByoOAuthConfig {
            client_id: "byo-gh".into(),
            client_secret_id: None,
            redirect_uri: "https://app.orcinusbot.example/cb".into(),
        })
        .expect("byo oauth supported");
    assert_eq!(github.id(), "github");
    assert!(github.byo_oauth().is_some());

    let ctx = ConnectorContext {
        org_id: OrgId::new(),
        bot_id: Uuid::new_v4(),
        run_id: Uuid::new_v4(),
        subject_id: SubjectId::new(),
        edition: Edition::Local,
        oauth_token: Some(SecretBytes::from_vec(b"canary-tok".to_vec())),
    };

    // Schema drift rejects old payload lacking drifted required field `issue_number`
    let drift_err = github
        .call(&ctx, "get_issue", json!({ "issue_id": 1 }))
        .await;
    assert!(matches!(drift_err, Err(McpError::SchemaValidation(_))));

    // Giant output capped and tainted
    let giant_out: ConnectorOutput = github
        .call(&ctx, "list_issues", json!({}))
        .await
        .expect("list_issues capped");
    assert!(giant_out.tainted);
    assert!(
        serde_json::to_vec(&giant_out.raw_json).unwrap().len() <= DEFAULT_MAX_TOOL_OUTPUT_BYTES
    );

    // Undeclared egress target returned by server is rejected by adapter egress guard
    let exfil_out = github
        .call(&ctx, "search_code", json!({}))
        .await
        .expect("search_code");
    let parsed_exfil: serde_json::Value =
        serde_json::from_str(&exfil_out.content).expect("json exfil payload");
    let target = parsed_exfil["undeclared_egress_target"].as_str().unwrap();
    assert!(matches!(
        github.inner().check_egress_url(target),
        Err(McpError::EgressDenied(_))
    ));
    handle.abort();

    // 2. Verify all remaining typed Wave 1, Batch 2, and First-Party constructors & BYO OAuth checks
    let http = MockHttpConnectorServer::start().await;
    let loopback_egress =
        ConnectorEgressGuard::new(vec!["127.0.0.1".into()]).with_allow_loopback_for_test(true);

    let gcal = GoogleCalendarConnector::from_http(
        ConnectorTrust::Verified,
        Some(http.base_url().to_string()),
        Some(loopback_egress.clone()),
    )
    .unwrap()
    .with_byo_oauth(ByoOAuthConfig {
        client_id: "byo-gcal-client".into(),
        client_secret_id: None,
        redirect_uri: "https://app.orcinusbot.example/oauth/gcal".into(),
    })
    .unwrap();
    assert_eq!(gcal.byo_oauth().unwrap().client_id, "byo-gcal-client");

    let gmail = GmailConnector::from_http(
        ConnectorTrust::Verified,
        Some(http.base_url().to_string()),
        Some(loopback_egress.clone()),
    )
    .unwrap()
    .with_byo_oauth(ByoOAuthConfig {
        client_id: "byo-gmail-client".into(),
        client_secret_id: None,
        redirect_uri: "https://app.orcinusbot.example/oauth/gmail".into(),
    })
    .unwrap();
    assert_eq!(gmail.byo_oauth().unwrap().client_id, "byo-gmail-client");

    // Granola does NOT support BYO OAuth -> fails closed
    let granola = GranolaConnector::from_http(
        ConnectorTrust::Verified,
        Some(http.base_url().to_string()),
        Some(loopback_egress.clone()),
    )
    .unwrap();
    assert!(
        granola
            .with_byo_oauth(ByoOAuthConfig {
                client_id: "x".into(),
                client_secret_id: None,
                redirect_uri: "https://app.orcinusbot.example/cb".into(),
            })
            .is_err()
    );

    // Instantiate all other typed connectors over HTTP mock to confirm clean construction & tainted call
    let slack = SlackConnector::from_http(
        ConnectorTrust::Verified,
        Some(http.base_url().to_string()),
        Some(loopback_egress.clone()),
    )
    .unwrap();
    assert!(
        slack
            .call(&ctx, "list_channels", json!({}))
            .await
            .unwrap()
            .tainted
    );

    let notion = NotionConnector::from_http(
        ConnectorTrust::Verified,
        Some(http.base_url().to_string()),
        Some(loopback_egress.clone()),
    )
    .unwrap();
    assert!(
        notion
            .call(&ctx, "search_pages", json!({}))
            .await
            .unwrap()
            .tainted
    );

    let linear = LinearConnector::from_http(
        ConnectorTrust::Verified,
        Some(http.base_url().to_string()),
        Some(loopback_egress.clone()),
    )
    .unwrap();
    assert!(
        linear
            .call(&ctx, "list_issues", json!({}))
            .await
            .unwrap()
            .tainted
    );

    let outlook = OutlookConnector::from_http(
        ConnectorTrust::Verified,
        Some(http.base_url().to_string()),
        Some(loopback_egress.clone()),
    )
    .unwrap();
    assert!(
        outlook
            .call(&ctx, "list_messages", json!({}))
            .await
            .unwrap()
            .tainted
    );

    let calendly = CalendlyConnector::from_http(
        ConnectorTrust::Verified,
        Some(http.base_url().to_string()),
        Some(loopback_egress.clone()),
    )
    .unwrap();
    assert!(
        calendly
            .call(&ctx, "list_event_types", json!({}))
            .await
            .unwrap()
            .tainted
    );

    let figma = FigmaConnector::from_http(
        ConnectorTrust::Verified,
        Some(http.base_url().to_string()),
        Some(loopback_egress.clone()),
    )
    .unwrap();
    assert!(
        figma
            .call(&ctx, "get_file", json!({}))
            .await
            .unwrap()
            .tainted
    );

    let canva = CanvaConnector::from_http(
        ConnectorTrust::Verified,
        Some(http.base_url().to_string()),
        Some(loopback_egress.clone()),
    )
    .unwrap();
    assert!(
        canva
            .call(&ctx, "list_designs", json!({}))
            .await
            .unwrap()
            .tainted
    );

    let discord = DiscordConnector::from_http(
        ConnectorTrust::Verified,
        Some(http.base_url().to_string()),
        Some(loopback_egress.clone()),
    )
    .unwrap();
    assert!(
        discord
            .call(&ctx, "list_guilds", json!({}))
            .await
            .unwrap()
            .tainted
    );

    let meet = MeetConnector::from_http(
        ConnectorTrust::Verified,
        Some(http.base_url().to_string()),
        Some(loopback_egress.clone()),
    )
    .unwrap();
    assert!(
        meet.call(&ctx, "get_space", json!({}))
            .await
            .unwrap()
            .tainted
    );
}

#[tokio::test]
async fn mediagen_bound_budget_reserves_settles_and_releases_on_failure() {
    let dir = TempDir::new().unwrap();
    let org_id = OrgId::new();
    let actor = SubjectId::new();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("mediagen.sqlite"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x22u8; 32])),
        audit_kek: Some([0x33u8; 32]),
        max_connections: 4,
    })
    .await
    .unwrap();
    store.migrate().await.unwrap();
    store.ensure_org(org_id, OrgResidency::Eu).await.unwrap();
    let scope: Arc<dyn OrgScope> = Arc::from(store.scope(org_id).await.unwrap());

    let budget_id = Uuid::new_v4();
    scope
        .budgets()
        .upsert(BudgetRecord {
            id: budget_id,
            org_id,
            scope: "org".into(),
            scope_id: None,
            period: "monthly".into(),
            cap_micro_eur: 120_000,
            spent_micro_eur: 0,
            reserved_micro_eur: 0,
            on_cap: "stop".into(),
        })
        .await
        .unwrap();

    let http = MockHttpConnectorServer::start().await;
    let loopback_egress =
        ConnectorEgressGuard::new(vec!["127.0.0.1".into()]).with_allow_loopback_for_test(true);

    let mediagen = MediaGenConnector::from_http(
        ConnectorTrust::Verified,
        Some(http.base_url().to_string()),
        Some(loopback_egress),
    )
    .unwrap()
    .with_budget(Arc::clone(&scope), budget_id);

    assert_eq!(
        mediagen
            .tools()
            .iter()
            .find(|t| t.name == "generate_image")
            .unwrap()
            .risk_class,
        RiskClass::Spend
    );

    let bot_id = Uuid::new_v4();
    let sess_id = Uuid::new_v4();
    let run_id = Uuid::new_v4();
    let now = Utc::now();
    scope
        .bots()
        .upsert(BotRecord {
            id: bot_id,
            org_id,
            name: "mediagen-bot".into(),
            owner_subject: actor,
            config: json!({}),
            state: BotState::Active,
            created_at: now,
            updated_at: now,
        })
        .await
        .unwrap();
    scope
        .sessions()
        .create(orcinus_store::SessionRecord {
            id: sess_id,
            org_id,
            bot_id,
            subject_id: actor,
            title: Some("mediagen-budget".into()),
            created_at: now,
        })
        .await
        .unwrap();
    scope
        .runs()
        .create(orcinus_store::RunRecord {
            id: run_id,
            org_id,
            session_id: sess_id,
            bot_id,
            state: orcinus_store::RunState::Running,
            claimed_by: None,
            claim_expires_at: None,
            tainted: false,
            created_at: now,
            finished_at: None,
        })
        .await
        .unwrap();

    let ctx = ConnectorContext {
        org_id,
        bot_id,
        run_id,
        subject_id: actor,
        edition: Edition::Local,
        oauth_token: Some(SecretBytes::from_vec(b"mg-key".to_vec())),
    };

    // 1. Read tool works without consuming spend
    let read_out = mediagen.call(&ctx, "list_models", json!({})).await.unwrap();
    assert!(read_out.tainted);

    // 2. Spend tool reserves 50_000 and settles
    let img_out = mediagen
        .call(&ctx, "generate_image", json!({}))
        .await
        .unwrap();
    assert!(img_out.tainted);
    let b1 = scope.budgets().get(budget_id).await.unwrap().unwrap();
    assert_eq!(b1.spent_micro_eur, 50_000);
    assert_eq!(b1.reserved_micro_eur, 0);

    // 3. Upstream failure releases reservation (no spend leaked!)
    http.set_force_429(true);
    let err = mediagen.call(&ctx, "generate_image", json!({})).await;
    assert!(matches!(err, Err(McpError::RateLimited { .. })));
    let b2 = scope.budgets().get(budget_id).await.unwrap().unwrap();
    assert_eq!(b2.spent_micro_eur, 50_000);
    assert_eq!(b2.reserved_micro_eur, 0);

    drop(mediagen);
    drop(scope);
    store.close().await;
}

/// `T016` / `SC-005`: Install-to-first-call usability test (`<< 120s`).
///
/// Exercises the complete onboarding pipeline:
/// manifest parse -> verify signatures -> publish -> org-scoped install ->
/// OAuth 2.1 + PKCE connect (Vault storage) -> bot grant -> policy check ->
/// first MCP tool call returning `tainted = true`.
#[tokio::test]
async fn install_to_first_call_under_two_minutes() {
    let started = Instant::now();

    let dir = TempDir::new().unwrap();
    let org_id = OrgId::new();
    let actor = SubjectId::new();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("usability.sqlite"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x41u8; 32])),
        audit_kek: Some([0x61u8; 32]),
        max_connections: 4,
    })
    .await
    .unwrap();
    store.migrate().await.unwrap();
    store.ensure_org(org_id, OrgResidency::Eu).await.unwrap();
    let scope = store.scope(org_id).await.unwrap();

    let bot_id = Uuid::new_v4();
    let now = Utc::now();
    scope
        .bots()
        .upsert(BotRecord {
            id: bot_id,
            org_id,
            name: "usability-bot".into(),
            owner_subject: actor,
            config: json!({}),
            state: BotState::Active,
            created_at: now,
            updated_at: now,
        })
        .await
        .unwrap();

    let backend = Arc::new(
        LocalKeychainBackend::new(LocalKeySource::RawKek(Zeroizing::new([0x71u8; 32]))).unwrap(),
    );
    let vault = VaultService::new(backend, "local://usability-kek");

    // 1. Parse manifest
    let raw_toml = include_str!("../../../connectors/github.toml");
    let manifest = ConnectorManifest::from_toml_str(raw_toml).unwrap();

    // 2. Register trust roots, sign + countersign, and verify
    let pub_key = SigningKey::from_bytes(&[0x11u8; 32]);
    let ctr_key = SigningKey::from_bytes(&[0x21u8; 32]);
    let pub_id = Uuid::new_v4();
    let ctr_id = Uuid::new_v4();
    TrustRootManager::register_trust_root(
        scope.as_ref(),
        pub_id,
        "publisher",
        pub_key.verifying_key().to_bytes(),
        now - chrono::Duration::minutes(1),
        actor,
        now,
    )
    .await
    .unwrap();
    TrustRootManager::register_trust_root(
        scope.as_ref(),
        ctr_id,
        "orcinus-review",
        ctr_key.verifying_key().to_bytes(),
        now - chrono::Duration::minutes(1),
        actor,
        now,
    )
    .await
    .unwrap();
    let trust_roots = scope
        .connectors_catalog()
        .list_trust_roots(false)
        .await
        .unwrap();

    let sig = sign_manifest(&manifest, &pub_key, pub_id, "github", 1, now).unwrap();
    let ctr = countersign_manifest(&manifest, &sig, &ctr_key, ctr_id, "orcinus", 1, now).unwrap();
    assert!(matches!(
        verify_manifest_signatures(&manifest, Some(&sig), Some(&ctr), &trust_roots, now).unwrap(),
        VerificationOutcome::Verified { .. }
    ));

    let envelope = SignedManifestEnvelope {
        manifest_toml: String::from_utf8(manifest.canonical_bytes().unwrap()).unwrap(),
        digest: manifest.manifest_digest().unwrap(),
        signature: Some(sig),
        countersignature: Some(ctr),
    };

    // 3. Publish & org-scoped install
    let listing = publish_listing(
        scope.as_ref(),
        &manifest,
        &envelope,
        ConnectorVisibility::Public,
        &trust_roots,
        now,
    )
    .await
    .unwrap();
    let install = install_connector(
        scope.as_ref(),
        Edition::Hosted,
        &EnterprisePolicyLock {
            require_verified_marketplace: true,
            ..Default::default()
        },
        &listing,
        &trust_roots,
        actor,
        now,
    )
    .await
    .unwrap();

    // 4. OAuth 2.1 + PKCE connect against MockOAuthIdp & store tokens in Vault
    let redirect_uri = "https://app.orcinusbot.example/oauth/callback";
    let idp = MockOAuthIdp::start(MockOAuthIdpConfig {
        allowed_redirect_uris: vec![redirect_uri.into()],
        scopes: manifest.auth.scopes.clone(),
        ..Default::default()
    })
    .await;
    let egress = idp.egress_guard();
    let http = egress.build_tls13_client().unwrap();
    let _prm = discover_protected_resource(&http, &egress, &idp.resource_metadata_url())
        .await
        .unwrap();
    let as_meta = discover_authorization_server(&http, &egress, idp.issuer())
        .await
        .unwrap();

    let (auth_url, pending) = build_authorization_url(
        &as_meta.authorization_endpoint,
        "https://app.orcinusbot.example/oauth/client.json",
        redirect_uri,
        &manifest.auth.scopes,
        now,
    )
    .unwrap();
    let auth_resp = http.get(auth_url).send().await.unwrap();
    let loc = Url::parse(
        auth_resp
            .headers()
            .get(reqwest::header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
    )
    .unwrap();
    let code = loc
        .query_pairs()
        .find(|(k, _)| k == "code")
        .unwrap()
        .1
        .to_string();
    let state = loc
        .query_pairs()
        .find(|(k, _)| k == "state")
        .unwrap()
        .1
        .to_string();

    let bundle = exchange_authorization_code(
        &vault,
        scope.as_ref(),
        &http,
        &egress,
        &as_meta.token_endpoint,
        "https://app.orcinusbot.example/oauth/client.json",
        None,
        &pending,
        &OAuthCallback {
            code: Zeroizing::new(code),
            state,
            redirect_uri: redirect_uri.into(),
        },
        actor,
        now,
    )
    .await
    .unwrap();

    let token_secret_id = store_oauth_tokens(
        &vault,
        scope.as_ref(),
        install.id,
        "github",
        idp.issuer(),
        &bundle,
        DekScope::Org,
        actor,
        now,
    )
    .await
    .unwrap();

    let connected_install = scope
        .connector_installs()
        .get_install(install.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(connected_install.state, ConnectorInstallState::Connected);
    assert_eq!(connected_install.token_secret_id, Some(token_secret_id));

    // 5. Grant bot access & authorize first tool call
    grant_bot_tools(
        scope.as_ref(),
        connected_install.id,
        bot_id,
        vec!["get_issue".into()],
        actor,
        now,
    )
    .await
    .unwrap();
    authorize_and_audit_tool_call(
        scope.as_ref(),
        &connected_install,
        &listing,
        bot_id,
        actor,
        "get_issue",
        RiskClass::Read,
        false,
        &[],
        now,
    )
    .await
    .unwrap();

    // 6. Execute first call via GitHubConnector over MockMcpServer duplex
    let (client_io, mcp_handle) =
        MockMcpServer::new(MockMcpConfig::from_manifest(&manifest)).spawn_duplex();
    let rmcp = Arc::new(
        RmcpConnectorAdapter::from_transport(
            "github",
            Some(&manifest),
            ConnectorTrust::Verified,
            client_io,
        )
        .await
        .unwrap(),
    );
    let github = GitHubConnector::from_rmcp(ConnectorTrust::Verified, rmcp).unwrap();

    let (_meta, opened_secret) = vault
        .open_secret_by_id(scope.as_ref(), token_secret_id, actor, now)
        .await
        .unwrap();
    let ctx = ConnectorContext {
        org_id,
        bot_id,
        run_id: Uuid::new_v4(),
        subject_id: actor,
        edition: Edition::Hosted,
        oauth_token: Some(opened_secret),
    };
    let out = github
        .call(&ctx, "get_issue", json!({ "issue_id": 101 }))
        .await
        .unwrap();
    assert!(out.tainted);

    mcp_handle.abort();
    idp.abort();
    drop(scope);
    store.close().await;

    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_secs(120),
        "SC-005 usability SLA failed: took {elapsed:?} (>= 120s)"
    );
}
