use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{Duration as ChronoDuration, Utc};
use orcinus_agent::{
    AgentError, ControlLeaseService, RunConfig, ToolExecutor, ToolOutput, execute_or_resume_run,
};
use orcinus_core::{
    ActorId, OrgResidency, ProviderZdrMetadata, Region, SandboxId, SubjectId, ZdrStatus,
};
use orcinus_llm::{
    Delta, FakeProvider, FakeResponse, FinishReason, LlmError, PriceTable, ProviderCallContext,
    ToolCall, ToolDefinition,
};
use orcinus_store::{
    BotRecord, BotState, MessageRole, RunRecord, RunState, SandboxRecord, SessionRecord, Store,
};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use serde_json::json;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;
use zeroize::Zeroizing;

struct MalformedOrDyingTool {
    die_on_non_idempotent: bool,
}

#[async_trait]
impl ToolExecutor for MalformedOrDyingTool {
    fn definitions(&self) -> Vec<ToolDefinition> {
        vec![ToolDefinition {
            name: "sandbox_write".into(),
            description: "Write inside sandbox".into(),
            input_schema: json!({"type":"object"}),
        }]
    }

    fn is_idempotent(&self, _tool_name: &str) -> bool {
        !self.die_on_non_idempotent
    }

    async fn execute(&self, call: &ToolCall, _key: &str) -> Result<ToolOutput, AgentError> {
        if self.die_on_non_idempotent {
            return Err(AgentError::ToolFailed(
                "sandbox disconnected mid-step".into(),
            ));
        }
        // Handle malformed tool args gracefully as an observed invalid JSON report without panicking
        let valid_json = serde_json::from_str::<serde_json::Value>(&call.arguments_json).is_ok();
        Ok(ToolOutput {
            summary: format!("valid_json={valid_json}"),
            raw_json: json!({"valid_json": valid_json}),
            idempotent: true,
            tainted: true,
        })
    }
}

#[tokio::test]
async fn failure_injection_provider_drop_malformed_tool_sandbox_death_and_lease_expiry() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(
        SqliteStore::open(SqliteStoreConfig {
            db_path: dir.path().join("fi_002.db"),
            key_source: SqliteKeySource::RawKey(Zeroizing::new([0x71u8; 32])),
            audit_kek: Some([0x72u8; 32]),
            max_connections: 4,
        })
        .await
        .unwrap(),
    );
    store.migrate().await.unwrap();
    let org_id = orcinus_core::LOCAL_ORG_ID;
    store.ensure_org(org_id, OrgResidency::Eu).await.unwrap();
    let scope = store.scope(org_id).await.unwrap();
    let subject = SubjectId::new();
    let now = Utc::now();

    let bot_id = Uuid::new_v4();
    scope
        .bots()
        .upsert(BotRecord {
            id: bot_id,
            org_id,
            name: "fi-bot".into(),
            owner_subject: subject,
            config: json!({}),
            state: BotState::Active,
            created_at: now,
            updated_at: now,
        })
        .await
        .unwrap();
    let sandbox_id = SandboxId::new();
    scope
        .sandboxes()
        .upsert(SandboxRecord {
            id: sandbox_id,
            org_id,
            bot_id,
            driver: "container".into(),
            state: "running".into(),
            host_ref: None,
            created_at: now,
        })
        .await
        .unwrap();
    let session_id = Uuid::new_v4();
    scope
        .sessions()
        .create(SessionRecord {
            id: session_id,
            org_id,
            bot_id,
            subject_id: subject,
            title: Some("FI".into()),
            created_at: now,
        })
        .await
        .unwrap();
    let msg_enc = scope.seal_interim(b"run fault scenarios").unwrap();
    scope
        .messages()
        .append(
            session_id,
            subject,
            MessageRole::User,
            msg_enc,
            "interim-v1",
            false,
        )
        .await
        .unwrap();

    let provider = FakeProvider::new(Some(ProviderZdrMetadata {
        region: Region::EuCentral1,
        zdr_status: ZdrStatus::PlatformManagedZdr,
    }));
    let cfg = RunConfig {
        worker_id: "fi-worker".into(),
        provider_ctx: ProviderCallContext {
            org_residency: OrgResidency::Eu,
            waiver: None,
            now,
        },
        model: "fake-model".into(),
        system_prompt: None,
        max_steps: 4,
        sandbox_id: Some(sandbox_id),
    };

    // 1. Provider drops mid-stream -> error returned cleanly without panic
    let r1 = Uuid::new_v4();
    scope
        .runs()
        .create(RunRecord {
            id: r1,
            org_id,
            session_id,
            bot_id,
            state: RunState::Queued,
            claimed_by: None,
            claim_expires_at: None,
            tainted: false,
            created_at: now,
            finished_at: None,
        })
        .await
        .unwrap();
    provider
        .push_response(FakeResponse::FailMidStream {
            before_error: vec![Delta::Text("partial".into())],
            error: LlmError::Transport("upstream reset by peer".into()),
        })
        .await;
    let err1 = execute_or_resume_run(
        &*scope,
        &provider,
        &MalformedOrDyingTool {
            die_on_non_idempotent: false,
        },
        r1,
        &cfg,
        &PriceTable::embedded_v1(),
        None,
        CancellationToken::new(),
    )
    .await;
    assert!(err1.is_err());

    // 2. Malformed tool call JSON args -> handled safely without crash
    let r2 = Uuid::new_v4();
    scope
        .runs()
        .create(RunRecord {
            id: r2,
            org_id,
            session_id,
            bot_id,
            state: RunState::Queued,
            claimed_by: None,
            claim_expires_at: None,
            tainted: false,
            created_at: now,
            finished_at: None,
        })
        .await
        .unwrap();
    provider
        .push_response(FakeResponse::Stream {
            deltas: vec![
                Delta::ToolCallStart {
                    index: 0,
                    id: "bad_tc".into(),
                    name: "sandbox_write".into(),
                },
                Delta::ToolCallArgsDelta {
                    index: 0,
                    json_fragment: "{not-valid-json".into(),
                },
                Delta::Done(FinishReason::ToolUse),
            ],
            per_delta_delay: Duration::from_millis(1),
        })
        .await;
    provider
        .push_response(FakeResponse::Stream {
            deltas: vec![
                Delta::Text("Recovered cleanly after invalid tool args.".into()),
                Delta::Done(FinishReason::Stop),
            ],
            per_delta_delay: Duration::from_millis(1),
        })
        .await;
    let s2 = execute_or_resume_run(
        &*scope,
        &provider,
        &MalformedOrDyingTool {
            die_on_non_idempotent: false,
        },
        r2,
        &cfg,
        &PriceTable::embedded_v1(),
        None,
        CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(s2, RunState::Completed);

    // 3. Sandbox dies mid non-idempotent tool -> paused safely or failed cleanly without panic
    let r3 = Uuid::new_v4();
    scope
        .runs()
        .create(RunRecord {
            id: r3,
            org_id,
            session_id,
            bot_id,
            state: RunState::Queued,
            claimed_by: None,
            claim_expires_at: None,
            tainted: false,
            created_at: now,
            finished_at: None,
        })
        .await
        .unwrap();
    provider
        .push_response(FakeResponse::Stream {
            deltas: vec![
                Delta::ToolCallStart {
                    index: 0,
                    id: "dead_tc".into(),
                    name: "sandbox_write".into(),
                },
                Delta::ToolCallArgsDelta {
                    index: 0,
                    json_fragment: "{}".into(),
                },
                Delta::Done(FinishReason::ToolUse),
            ],
            per_delta_delay: Duration::from_millis(1),
        })
        .await;
    let res3 = execute_or_resume_run(
        &*scope,
        &provider,
        &MalformedOrDyingTool {
            die_on_non_idempotent: true,
        },
        r3,
        &cfg,
        &PriceTable::embedded_v1(),
        None,
        CancellationToken::new(),
    )
    .await;
    assert!(res3.is_err());

    // Simulate worker re-picking up r3 after in-flight non-idempotent step recorded -> NeedsAttention!
    let s3_resume = execute_or_resume_run(
        &*scope,
        &provider,
        &MalformedOrDyingTool {
            die_on_non_idempotent: true,
        },
        r3,
        &cfg,
        &PriceTable::embedded_v1(),
        None,
        CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(s3_resume, RunState::NeedsAttention);

    // 4. Lease holder disconnects -> TTL expiry clears lease & audits lease.expired
    let lease =
        ControlLeaseService::acquire(&*scope, sandbox_id, subject, ActorId(subject.0), now, 15)
            .await
            .unwrap();
    assert!(
        ControlLeaseService::is_active(&*scope, sandbox_id, now)
            .await
            .unwrap()
    );
    let expired = ControlLeaseService::expire_if_stale(
        &*scope,
        sandbox_id,
        ActorId(subject.0),
        now + ChronoDuration::seconds(16),
    )
    .await
    .unwrap();
    assert!(expired);
    assert!(
        !ControlLeaseService::is_active(&*scope, sandbox_id, now + ChronoDuration::seconds(16))
            .await
            .unwrap()
    );
    let _ = lease;

    // 5. T074 KMS/seal key mismatch fails closed without plaintext fallback
    let sealed_secret = scope.seal_interim(b"sensitive-session-payload").unwrap();
    assert_ne!(sealed_secret, b"sensitive-session-payload");
    let wrong_kek_store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("fi_002.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x71u8; 32])),
        audit_kek: Some([0xFFu8; 32]),
        max_connections: 2,
    })
    .await
    .unwrap();
    let wrong_scope = wrong_kek_store.scope(org_id).await.unwrap();
    assert!(
        wrong_scope.unseal_interim(&sealed_secret).is_err(),
        "wrong audit KEK must fail closed without plaintext fallback"
    );

    // 6. T074 Clock backward skew clamps safely without underflow or panics
    let mut idle_ctrl = orcinus_agent::LayeredIdleController::new(now, 60, 300, 900, 3600);
    idle_ctrl.record_activity(now);
    assert_eq!(
        idle_ctrl.poll(now - ChronoDuration::seconds(120)),
        orcinus_agent::IdleAction::Active
    );

    // 7. T074 DB connection loss returns explicit Err instead of silent data loss
    wrong_kek_store.close().await;
    assert!(wrong_scope.bots().list(false).await.is_err());
}
