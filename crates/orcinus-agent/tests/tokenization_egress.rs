use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use orcinus_agent::{
    AgentError, GovernanceContext, RunConfig, ToolExecutor, ToolOutput,
    execute_or_resume_run_governed,
};
use orcinus_core::{OrgResidency, ProviderZdrMetadata, Region, SubjectId, ZdrStatus};
use orcinus_llm::{
    Delta, FakeProvider, FakeResponse, FinishReason, PriceTable, ProviderCallContext, TokenUsage,
    ToolCall, ToolDefinition,
};
use orcinus_store::{
    BotRecord, BotState, MessageRole, PolicyRuleRecord, RunRecord, RunState, SessionRecord, Store,
};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use orcinus_vault::{LocalKeySource, LocalKeychainBackend, VaultService};
use tempfile::tempdir;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;
use zeroize::Zeroizing;

struct EchoToolExec {
    received_args: Arc<Mutex<Vec<String>>>,
}

#[async_trait]
impl ToolExecutor for EchoToolExec {
    fn definitions(&self) -> Vec<ToolDefinition> {
        vec![ToolDefinition {
            name: "read_echo".into(),
            description: "Echo".into(),
            input_schema: serde_json::json!({"type": "object"}),
        }]
    }
    fn is_idempotent(&self, _name: &str) -> bool {
        true
    }
    async fn execute(&self, call: &ToolCall, _k: &str) -> Result<ToolOutput, AgentError> {
        self.received_args
            .lock()
            .await
            .push(call.arguments_json.clone());
        Ok(ToolOutput {
            summary: "ok".into(),
            raw_json: serde_json::json!({"ok": true}),
            idempotent: true,
            tainted: false,
        })
    }
}

#[tokio::test]
async fn non_local_llm_egress_receives_zero_raw_pii_canaries_and_rehydrates_only_on_allow() {
    let pii_email = "canary.person@example.eu";
    let pii_iban = "DE89370400440532013000";

    let dir = tempdir().unwrap();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("egress_tok.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x81u8; 32])),
        audit_kek: Some([0x77u8; 32]),
        max_connections: 2,
    })
    .await
    .unwrap();
    store.migrate().await.unwrap();
    let scope = store.local_scope().await.unwrap();
    let org_id = scope.org_id();
    let sub = SubjectId::new();
    let now = Utc::now();
    let bot_id = Uuid::new_v4();
    scope
        .bots()
        .upsert(BotRecord {
            id: bot_id,
            org_id,
            name: "tok-agent".into(),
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

    let user_msg = format!("Please look up {pii_email} with IBAN {pii_iban}");
    let enc = scope.seal_interim(user_msg.as_bytes()).unwrap();
    scope
        .messages()
        .append(sess_id, sub, MessageRole::User, enc, "interim", false)
        .await
        .unwrap();

    let run_id = Uuid::new_v4();
    scope
        .runs()
        .create(RunRecord {
            id: run_id,
            org_id,
            session_id: sess_id,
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
    scope
        .policy_rules()
        .upsert(PolicyRuleRecord {
            id: Uuid::new_v4(),
            org_id,
            bot_id: Some(bot_id),
            tool_glob: "read_echo".into(),
            risk_class: "read".into(),
            origin_matcher: None,
            taint_condition: "untainted".into(),
            effect: "allow".into(),
            taint_safe: false,
            scope: "always".into(),
            expires_at: None,
            created_by: sub,
            version: 1,
        })
        .await
        .unwrap();

    let provider = FakeProvider::new(Some(ProviderZdrMetadata {
        region: Region::parse("eu-central-1"),
        zdr_status: ZdrStatus::PlatformManagedZdr,
    }));
    // Step 1: provider asks to invoke read_echo with tokenized placeholder [EMAIL_1]
    provider
        .push_response(FakeResponse::Stream {
            deltas: vec![
                Delta::ToolCallStart {
                    index: 0,
                    id: "tc1".into(),
                    name: "read_echo".into(),
                },
                Delta::ToolCallArgsDelta {
                    index: 0,
                    json_fragment: r#"{"email":"[EMAIL_1]"}"#.into(),
                },
                Delta::Usage(TokenUsage {
                    input_tokens: 10,
                    output_tokens: 5,
                    cached_tokens: None,
                }),
                Delta::Done(FinishReason::ToolUse),
            ],
            per_delta_delay: Duration::ZERO,
        })
        .await;
    provider
        .push_response(FakeResponse::Stream {
            deltas: vec![
                Delta::Text("done".into()),
                Delta::Usage(TokenUsage {
                    input_tokens: 5,
                    output_tokens: 2,
                    cached_tokens: None,
                }),
                Delta::Done(FinishReason::Stop),
            ],
            per_delta_delay: Duration::ZERO,
        })
        .await;

    let received_args = Arc::new(Mutex::new(Vec::new()));
    let tools = EchoToolExec {
        received_args: Arc::clone(&received_args),
    };
    let backend = Arc::new(
        LocalKeychainBackend::new(LocalKeySource::RawKek(Zeroizing::new([0x51u8; 32]))).unwrap(),
    );
    let vault = Arc::new(VaultService::new(backend, "local://kek"));
    let gov = GovernanceContext::enforced(None).with_vault_tokenization(vault, false);

    let cfg = RunConfig {
        worker_id: "w1".into(),
        provider_ctx: ProviderCallContext {
            org_residency: OrgResidency::Eu,
            waiver: None,
            now,
        },
        model: "fake-eu".into(),
        system_prompt: None,
        max_steps: 4,
        sandbox_id: None,
    };
    let state = execute_or_resume_run_governed(
        scope.as_ref(),
        &provider,
        &tools,
        run_id,
        &cfg,
        &PriceTable::embedded_v1(),
        None,
        CancellationToken::new(),
        &gov,
    )
    .await
    .unwrap();
    assert_eq!(state, RunState::Completed);

    // Gate E: ZERO raw PII canary in any provider-bound payload!
    let calls = provider.recorded_calls().await;
    for c in &calls {
        let serialized = serde_json::to_string(c).unwrap();
        assert!(
            !serialized.contains(pii_email) && !serialized.contains(pii_iban),
            "raw PII canary leaked to non-local LLM payload: {serialized}"
        );
    }

    // Approved tool execution received rehydrated email
    let tool_args = received_args.lock().await;
    assert_eq!(tool_args.len(), 1);
    assert!(tool_args[0].contains(pii_email));
}
