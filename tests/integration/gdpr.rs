use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, put};
use chrono::Utc;
use orcinus_agent::{
    ApiState, AuthPrincipal, GovernanceHandles, StaticTokenVerifier, ToolExecutor, ToolOutput,
    WsHub, build_governed_api_router,
};
use orcinus_core::{Edition, OrgId, OrgResidency, SubjectId};
use orcinus_llm::{FakeProvider, PriceTable, ProviderKind, ToolCall, ToolDefinition};
use orcinus_scheduler::reaper::{ObjectPurger, ReaperConfig, ReaperError, ReaperService};
use orcinus_store::{
    BotRecord, BotState, ChainStatus, DekEnvelopeRecord, MessageRole, SessionRecord, Store,
};
use orcinus_tests::PgTestHarness;
use orcinus_vault::tombstone::{S3TombstoneConfig, S3TombstoneStore, TombstoneReplayer};
use orcinus_vault::{DekScope, LocalKeySource, LocalKeychainBackend, SecretBytes, VaultService};
use tokio::net::TcpListener;
use tokio::sync::Mutex;
use uuid::Uuid;
use zeroize::Zeroizing;

struct NoopTools;
#[async_trait::async_trait]
impl ToolExecutor for NoopTools {
    fn definitions(&self) -> Vec<ToolDefinition> {
        Vec::new()
    }
    fn is_idempotent(&self, _name: &str) -> bool {
        false
    }
    async fn execute(
        &self,
        _c: &ToolCall,
        _k: &str,
    ) -> Result<ToolOutput, orcinus_agent::AgentError> {
        unreachable!()
    }
}

struct NoopPurger;
#[async_trait::async_trait]
impl ObjectPurger for NoopPurger {
    async fn purge_prefix(&self, _prefix: &str) -> Result<u64, ReaperError> {
        Ok(0)
    }
    async fn purge_keys(&self, keys: &[String]) -> Result<u64, ReaperError> {
        Ok(keys.len() as u64)
    }
}

#[derive(Clone, Default)]
struct MockS3 {
    objects: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

async fn put_obj(
    State(st): State<MockS3>,
    Path((_b, k)): Path<(String, String)>,
    body: Bytes,
) -> StatusCode {
    st.objects.lock().await.insert(k, body.to_vec());
    StatusCode::OK
}

async fn get_obj(
    State(st): State<MockS3>,
    Path((_b, k)): Path<(String, String)>,
) -> impl IntoResponse {
    match st.objects.lock().await.get(&k) {
        Some(v) => (StatusCode::OK, v.clone()).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn list_objs(
    State(st): State<MockS3>,
    Path(b): Path<String>,
    Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    let prefix = q.get("prefix").cloned().unwrap_or_default();
    let objs = st.objects.lock().await;
    let mut contents = String::new();
    for (k, v) in objs.iter() {
        if k.starts_with(&prefix) {
            contents.push_str(&format!(
                "<Contents><Key>{k}</Key><LastModified>2026-12-06T00:00:00Z</LastModified><ETag>\"abc\"</ETag><Size>{}</Size></Contents>",
                v.len()
            ));
        }
    }
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><ListBucketResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/"><Name>{b}</Name><Prefix>{prefix}</Prefix><MaxKeys>1000</MaxKeys><IsTruncated>false</IsTruncated>{contents}</ListBucketResult>"#
    );
    (
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, "application/xml")],
        xml,
    )
}

#[tokio::test]
async fn gdpr_erasure_rest_sync_shred_reaper_and_pitr_tombstone_replay_pg() {
    let s3_state = MockS3::default();
    let s3_app = Router::new()
        .route("/{bucket}/{*key}", put(put_obj).get(get_obj))
        .route("/{bucket}", get(list_objs))
        .route("/{bucket}/", get(list_objs))
        .with_state(s3_state);
    let s3_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let s3_addr = s3_listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(s3_listener, s3_app).await.unwrap();
    });
    let s3_endpoint = format!("http://{s3_addr}");

    let pg = PgTestHarness::start().await;
    pg.store.migrate().await.unwrap();
    let org_id = OrgId::new();
    pg.store.ensure_org(org_id, OrgResidency::Eu).await.unwrap();
    let store_arc = Arc::new(pg.store);
    let scope = store_arc.scope(org_id).await.unwrap();
    let sub = SubjectId::new();
    let now = Utc::now();

    let backend = Arc::new(
        LocalKeychainBackend::new(LocalKeySource::RawKek(Zeroizing::new([0x55u8; 32]))).unwrap(),
    );
    let vault = Arc::new(VaultService::new(backend, "local://gdpr-kek"));
    let (dek, _) = vault
        .ensure_dek(&*scope, DekScope::Subject(sub), now)
        .await
        .unwrap();
    vault
        .put_secret(
            &*scope,
            "erp-token",
            "bearer",
            &SecretBytes::from_vec(b"CANARY_GDPR_SECRET_VALUE".to_vec()),
            "https://erp.example.com",
            DekScope::Subject(sub),
            sub,
            now,
        )
        .await
        .unwrap();

    let bot_id = Uuid::new_v4();
    scope
        .bots()
        .upsert(BotRecord {
            id: bot_id,
            org_id,
            name: "pg-gdpr".into(),
            owner_subject: sub,
            config: serde_json::json!({}),
            state: BotState::Active,
            created_at: now,
            updated_at: now,
        })
        .await
        .unwrap();
    let sess_id = Uuid::new_v4();
    scope
        .sessions()
        .create(SessionRecord {
            id: sess_id,
            org_id,
            bot_id,
            subject_id: sub,
            title: None,
            created_at: now,
        })
        .await
        .unwrap();
    scope
        .messages()
        .append(
            sess_id,
            sub,
            MessageRole::User,
            scope.seal_interim(b"sensitive user text").unwrap(),
            "k1",
            false,
        )
        .await
        .unwrap();

    let s3_store = Arc::new(
        S3TombstoneStore::from_config(S3TombstoneConfig {
            bucket: "orcinus-staging-shredded-key-tombstones".into(),
            region: "eu-central-1".into(),
            endpoint_url: Some(s3_endpoint),
            force_path_style: true,
            object_lock_compliance: true,
            org_id,
        })
        .unwrap(),
    );

    let mut verifier = StaticTokenVerifier::new();
    verifier.insert(
        "tok-gdpr",
        AuthPrincipal {
            org_id,
            subject_id: sub,
            residency: OrgResidency::Eu,
        },
    );
    let gov = Arc::new(
        GovernanceHandles::new(true)
            .with_vault(vault)
            .with_tombstone_store(s3_store.clone()),
    );
    let app = build_governed_api_router(
        ApiState {
            store: store_arc.clone(),
            edition: Edition::Hosted,
            provider: Arc::new(FakeProvider::new(None)),
            tools: Arc::new(NoopTools),
            default_provider_kind: ProviderKind::Fake,
            price_table: PriceTable::embedded_v1(),
            auth: Arc::new(verifier),
            allowed_origins: vec!["http://127.0.0.1".into()],
            ws_hub: Arc::new(WsHub::default()),
            run_cancels: Arc::new(Mutex::new(HashMap::new())),
        },
        gov,
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let client = orcinus_llm::adapters::tls13_http_client().unwrap();
    let t0 = Instant::now();
    let resp = client
        .post(format!("http://{addr}/v1/erasure"))
        .bearer_auth("tok-gdpr")
        .json(&serde_json::json!({ "subject_id": sub.as_uuid() }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    assert!(
        t0.elapsed().as_secs_f64() < 1.0,
        "SC-004 sync erasure >= 1s"
    );

    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["state"], "compacting");

    // Reaper compacts tombstoned subject data asynchronously
    let reaped = ReaperService::run_once(&*scope, &NoopPurger, &ReaperConfig::default(), now)
        .await
        .unwrap();
    assert_eq!(reaped.completed_erasure_requests, 1);
    let msgs = scope
        .messages()
        .list_paginated(sess_id, 0, 100)
        .await
        .unwrap();
    assert!(msgs.is_empty());

    // Simulate PITR restore resurrecting the wrapped DEK row
    scope
        .dek_envelopes()
        .upsert(DekEnvelopeRecord {
            key_id: dek.key_id,
            org_id,
            scope: "subject".into(),
            subject_id: Some(sub),
            kek_ref: "local://gdpr-kek".into(),
            wrapped_dek: vec![0xAAu8; 40],
            state: "active".into(),
            created_at: now,
            shredded_at: None,
        })
        .await
        .unwrap();

    // Tombstone replay catches resurrected DEK and deletes it
    let deleted = TombstoneReplayer::replay(&*scope, s3_store.as_ref(), now)
        .await
        .unwrap();
    assert_eq!(deleted, 1);

    let final_dek = scope
        .dek_envelopes()
        .get(dek.key_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(final_dek.state, "shredded");
    assert!(final_dek.wrapped_dek.is_empty());

    // Audit chain verifies intact after entire lifecycle
    let report = scope.audit().verify(1).await.unwrap();
    assert_eq!(report.status, ChainStatus::Valid);
}
