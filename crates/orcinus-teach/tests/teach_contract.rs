use orcinus_core::{OrgId, OrgResidency, SubjectId};
use orcinus_skills::allowlist::ensure_skill_allowed;
use orcinus_store::{BotRecord, BotState, ProposalKind, ProposalState, Store, audit};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use orcinus_teach::error::TeachError;
use orcinus_teach::proposal::ProposalService;
use orcinus_teach::recorder::{
    AccessibilityRef, RawTakeControlEvent, RecordedActionKind, TeachRecorder,
};
use orcinus_teach::replay::{PageSnapshot, ReplayEngine, ReplayOutcome, SnapshotNode};
use orcinus_vault::{LocalKeySource, LocalKeychainBackend, VaultService};
use std::sync::Arc;
use tempfile::tempdir;
use uuid::Uuid;
use zeroize::Zeroizing;

#[tokio::test]
async fn teach_recorder_omits_secrets_rejects_coords_only_requires_approval_and_revalidates_replay()
{
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("teach.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x31u8; 32])),
        audit_kek: Some([0x41u8; 32]),
        max_connections: 4,
    })
    .await
    .unwrap();
    store.migrate().await.unwrap();
    let org_id = OrgId::new();
    store.ensure_org(org_id, OrgResidency::Eu).await.unwrap();
    let scope = store.scope(org_id).await.unwrap();
    let now = audit::normalize_timestamp(chrono::Utc::now());
    let sub = SubjectId::new();
    let bot_id = Uuid::new_v4();

    scope
        .bots()
        .upsert(BotRecord {
            id: bot_id,
            org_id,
            name: "teach-bot".into(),
            owner_subject: sub,
            config: serde_json::json!({}),
            state: BotState::Active,
            created_at: now,
            updated_at: now,
        })
        .await
        .unwrap();

    let backend = Arc::new(
        LocalKeychainBackend::new(LocalKeySource::RawKek(Zeroizing::new([0x77u8; 32]))).unwrap(),
    );
    let vault = VaultService::new(backend, "local-kek");

    // 1. Reject coordinates-only events (`FR-013`)
    let coords_only = vec![RawTakeControlEvent {
        kind: RecordedActionKind::Click,
        accessibility_ref: None,
        fallback_coords: Some((120, 240)),
        typed_text: None,
        is_secret_field: false,
        snapshot_diff_summary: "clicked (120, 240)".into(),
    }];
    assert!(matches!(
        TeachRecorder::record_and_propose(
            scope.as_ref(),
            &vault,
            bot_id,
            sub,
            "bad-coords-skill",
            &coords_only,
            false,
            now,
        )
        .await,
        Err(TeachError::MissingAccessibilityRef)
    ));

    // 2. Record valid steps mixed with a secret password field input -> secret text stripped cleanly!
    let secret_value = "SuperSecretPassword-XYZ-999";
    let events = vec![
        RawTakeControlEvent {
            kind: RecordedActionKind::TypeText,
            accessibility_ref: Some(AccessibilityRef {
                role: "textbox".into(),
                name: "Password".into(),
                ax_path: "/form/input[@name='password']".into(),
            }),
            fallback_coords: Some((100, 120)),
            typed_text: Some(secret_value.into()),
            is_secret_field: true,
            snapshot_diff_summary: "entered secret field".into(),
        },
        RawTakeControlEvent {
            kind: RecordedActionKind::Click,
            accessibility_ref: Some(AccessibilityRef {
                role: "button".into(),
                name: "Approve Invoice".into(),
                ax_path: "/main/section[1]/button[@name='approve']".into(),
            }),
            fallback_coords: Some((200, 300)),
            typed_text: None,
            is_secret_field: false,
            snapshot_diff_summary: "invoice status changed draft->approved".into(),
        },
    ];

    let created = TeachRecorder::record_and_propose(
        scope.as_ref(),
        &vault,
        bot_id,
        sub,
        "approve-invoice-ui",
        &events,
        false,
        now,
    )
    .await
    .unwrap();

    // Nothing saved into `skills` yet before human approval (`FR-013`)
    assert!(
        scope
            .skills()
            .get_skill_by_name("approve-invoice-ui")
            .await
            .unwrap()
            .is_none()
    );
    // Secret value is nowhere in compiled steps or proposal evidence
    let prop = scope
        .proposals()
        .get_proposal(created.proposal_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(prop.kind, ProposalKind::TeachSkill);
    assert_eq!(prop.state, ProposalState::Open);
    let ev_str = prop.evidence.to_string();
    assert!(!ev_str.contains(secret_value));
    assert!(
        !serde_json::to_string(&created.compiled_steps)
            .unwrap()
            .contains(secret_value)
    );

    // 3. Approve proposal -> publishes immutable version and allows bot_id
    let version =
        ProposalService::approve_teach_skill(scope.as_ref(), &vault, created.proposal_id, sub, now)
            .await
            .unwrap();
    assert!(
        ensure_skill_allowed(scope.as_ref(), bot_id, version.skill_id, version.id)
            .await
            .is_ok()
    );

    // 4. Replay re-validates accessibility refs:
    //    - Matches live snapshot cleanly (`SC-008` >= 90%, here 10/10 = 100%)
    let matching_snap = PageSnapshot {
        url: "https://erp.example.internal/invoices".into(),
        nodes: vec![
            SnapshotNode {
                role: "textbox".into(),
                name: "Password".into(),
                ax_path: "/form/input[@name='password']".into(),
            },
            SnapshotNode {
                role: "button".into(),
                name: "Approve Invoice".into(),
                ax_path: "/main/section[1]/button[@name='approve']".into(),
            },
        ],
    };
    let mut successes = 0usize;
    for _ in 0..10 {
        if matches!(
            ReplayEngine::replay(&created.compiled_steps, &matching_snap),
            ReplayOutcome::Completed { executed_steps: 2 }
        ) {
            successes += 1;
        }
    }
    assert!(successes >= 9, "replay rate {successes}/10 < 90%");

    //    - Changed page pauses and asks owner instead of blindly clicking
    let changed_snap = PageSnapshot {
        url: "https://erp.example.internal/invoices".into(),
        nodes: vec![SnapshotNode {
            role: "button".into(),
            name: "Delete All Data".into(),
            ax_path: "/main/section[1]/button[@name='approve']".into(),
        }],
    };
    let outcome = ReplayEngine::replay(&created.compiled_steps, &changed_snap);
    assert!(matches!(outcome, ReplayOutcome::NeedsConfirmation { .. }));

    // Double approval or approving rejected proposal fails closed
    assert!(matches!(
        ProposalService::approve_teach_skill(scope.as_ref(), &vault, created.proposal_id, sub, now)
            .await,
        Err(TeachError::ProposalNotOpen)
    ));
    let draft2 = TeachRecorder::record_and_propose(
        scope.as_ref(),
        &vault,
        bot_id,
        sub,
        "reject-skill",
        &events,
        false,
        now,
    )
    .await
    .unwrap();
    assert!(
        ProposalService::reject_proposal(scope.as_ref(), draft2.proposal_id, sub, now)
            .await
            .unwrap()
    );
}
