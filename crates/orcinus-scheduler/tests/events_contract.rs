use chrono::{Duration, Utc};
use orcinus_core::{OrgId, OrgResidency, SubjectId};
use orcinus_scheduler::events::{
    AppEvent, EventBurstAction, EventDeliveryMode, EventDisposition, EventEngine, EventSource,
    StaticEventSource, summarize_away_activity,
};
use orcinus_store::{
    BotRecord, BotState, BudgetRecord, ConnectorGrantRecord, ConnectorInstallRecord,
    ConnectorInstallState, ConnectorListingRecord, ConnectorReviewStatus, ConnectorTrust,
    ConnectorVisibility, EventSubscriptionRecord, ProposalKind, ProposalRecord, ProposalState,
    RoutineAutonomy, RoutineCatchup, RoutineRecord, SessionRecord, Store, audit,
};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use tempfile::tempdir;
use uuid::Uuid;
use zeroize::Zeroizing;

#[tokio::test]
async fn event_sources_dedupe_self_trigger_taint_rate_budget_and_away_summary() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("events.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x72u8; 32])),
        audit_kek: Some([0x82u8; 32]),
        max_connections: 4,
    })
    .await
    .unwrap();
    store.migrate().await.unwrap();
    let org_id = OrgId::new();
    store.ensure_org(org_id, OrgResidency::Eu).await.unwrap();
    let scope = store.scope(org_id).await.unwrap();
    let now = audit::normalize_timestamp(Utc::now());
    let sub = SubjectId::new();
    let bot_id = Uuid::new_v4();

    scope
        .bots()
        .upsert(BotRecord {
            id: bot_id,
            org_id,
            name: "event-bot".into(),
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
            title: Some("evt".into()),
            created_at: now,
        })
        .await
        .unwrap();

    // Wire 005 connector listing + install + active grant
    let listing_id = Uuid::new_v4();
    scope
        .connectors_catalog()
        .upsert_listing(ConnectorListingRecord {
            id: listing_id,
            connector_id: "slack".into(),
            version: "1.0.0".into(),
            manifest_digest: [0x11u8; 32],
            manifest: serde_json::json!({"id": "slack"}),
            publisher: "orcinus".into(),
            signature: None,
            countersignature: None,
            review_status: ConnectorReviewStatus::Verified,
            visibility: ConnectorVisibility::FirstParty,
            created_at: now,
        })
        .await
        .unwrap();
    let install_id = Uuid::new_v4();
    scope
        .connector_installs()
        .install(ConnectorInstallRecord {
            id: install_id,
            org_id,
            listing_id,
            pinned_digest: [0x11u8; 32],
            trust: ConnectorTrust::Verified,
            state: ConnectorInstallState::Connected,
            oauth_app_ref: None,
            token_secret_id: None,
            installed_by: sub,
            created_at: now,
        })
        .await
        .unwrap();

    let budget_id = Uuid::new_v4();
    scope
        .budgets()
        .upsert(BudgetRecord {
            id: budget_id,
            org_id,
            scope: "subscription".into(),
            scope_id: Some(bot_id),
            period: "daily".into(),
            cap_micro_eur: 100_000,
            spent_micro_eur: 0,
            reserved_micro_eur: 0,
            on_cap: "stop".into(),
        })
        .await
        .unwrap();

    let routine_id = Uuid::new_v4();
    scope
        .routines()
        .upsert(RoutineRecord {
            id: routine_id,
            org_id,
            bot_id,
            name: "on-mention".into(),
            trigger: serde_json::json!({"kind": "event"}),
            tz: "UTC".into(),
            prompt: "Handle event".into(),
            skill_ids: vec![],
            autonomy: RoutineAutonomy::Supervised,
            catchup: RoutineCatchup::Skip,
            catchup_max: 1,
            max_concurrent: 4,
            retry: serde_json::json!({"max": 2, "backoff_s": [10]}),
            budget_id: Some(budget_id),
            enabled: true,
            version: 1,
            created_at: now,
        })
        .await
        .unwrap();

    let sub_id = Uuid::new_v4();
    scope
        .events()
        .upsert_subscription(EventSubscriptionRecord {
            id: sub_id,
            org_id,
            routine_id,
            connector: "slack".into(),
            event_kind: "mention".into(),
            filter: serde_json::json!({}),
            cursor: None,
            max_per_hour: 2,
            enabled: true,
        })
        .await
        .unwrap();

    let sample_event = AppEvent {
        event_id: "slack-evt-1".into(),
        connector: "slack".into(),
        kind: "mention".into(),
        actor_id: "user-alice".into(),
        self_caused: false,
        summary: "Please check invoice #42".into(),
        occurred_at: now,
    };

    // Missing connector grant -> denied fail-closed
    assert!(matches!(
        EventEngine::ingest_event(
            scope.as_ref(),
            &sample_event,
            sub_id,
            install_id,
            sess_id,
            &["bot-self".into()],
            "search_messages",
            EventBurstAction::Batch,
            1_000,
            now,
        )
        .await
        .unwrap(),
        EventDisposition::MissingGrant
    ));

    // Grant active connector permission for bot_id
    scope
        .connector_grants()
        .grant(ConnectorGrantRecord {
            id: Uuid::new_v4(),
            org_id,
            install_id,
            bot_id,
            tools_allowed: vec!["search_messages".into()],
            granted_by: sub,
            revoked_at: None,
            created_at: now,
        })
        .await
        .unwrap();

    // 1. Accepted first event -> started & run is marked tainted = true
    let d1 = EventEngine::ingest_event(
        scope.as_ref(),
        &sample_event,
        sub_id,
        install_id,
        sess_id,
        &["bot-self".into()],
        "search_messages",
        EventBurstAction::Batch,
        1_000,
        now,
    )
    .await
    .unwrap();
    let run1 = match d1 {
        EventDisposition::Started { run_id, tainted } => {
            assert!(tainted, "event run must be marked tainted");
            run_id
        }
        other => panic!("unexpected disposition {other:?}"),
    };
    assert!(scope.runs().get(run1).await.unwrap().unwrap().tainted);

    // 2. SC-006: 500 redeliveries of same event_id + 500 self-caused events start 0 runs
    for _ in 0..500 {
        assert_eq!(
            EventEngine::ingest_event(
                scope.as_ref(),
                &sample_event,
                sub_id,
                install_id,
                sess_id,
                &["bot-self".into()],
                "search_messages",
                EventBurstAction::Batch,
                1_000,
                now,
            )
            .await
            .unwrap(),
            EventDisposition::DuplicateIgnored
        );
        let self_evt = AppEvent {
            event_id: format!("self-{}", Uuid::new_v4()),
            connector: "slack".into(),
            kind: "mention".into(),
            actor_id: "bot-self".into(),
            self_caused: true,
            summary: "echo".into(),
            occurred_at: now,
        };
        assert_eq!(
            EventEngine::ingest_event(
                scope.as_ref(),
                &self_evt,
                sub_id,
                install_id,
                sess_id,
                &["bot-self".into()],
                "search_messages",
                EventBurstAction::Batch,
                1_000,
                now,
            )
            .await
            .unwrap(),
            EventDisposition::SelfCausedIgnored
        );
    }

    // 3. Second event starts (max_per_hour = 2), third exceeds rate limit and is Batched
    let evt2 = AppEvent {
        event_id: "slack-evt-2".into(),
        ..sample_event.clone()
    };
    assert!(matches!(
        EventEngine::ingest_event(
            scope.as_ref(),
            &evt2,
            sub_id,
            install_id,
            sess_id,
            &["bot-self".into()],
            "search_messages",
            EventBurstAction::Batch,
            1_000,
            now,
        )
        .await
        .unwrap(),
        EventDisposition::Started { .. }
    ));

    let evt3 = AppEvent {
        event_id: "slack-evt-3".into(),
        ..sample_event.clone()
    };
    assert_eq!(
        EventEngine::ingest_event(
            scope.as_ref(),
            &evt3,
            sub_id,
            install_id,
            sess_id,
            &["bot-self".into()],
            "search_messages",
            EventBurstAction::Batch,
            1_000,
            now,
        )
        .await
        .unwrap(),
        EventDisposition::RateLimitedBatched
    );

    // 4. Polling a source advances its cursor
    let source =
        StaticEventSource::new("mail", EventDeliveryMode::Poll, vec![sample_event.clone()]);
    assert_eq!(source.connector_id(), "mail");
    assert_eq!(source.mode(), EventDeliveryMode::Poll);
    let page = source.poll(None).await.unwrap();
    assert_eq!(page.events.len(), 1);
    let next = page.next_cursor.unwrap();
    assert!(source.poll(Some(&next)).await.unwrap().events.is_empty());

    // 5. "While you were away" summary reports started, batched, dropped, waiting proposals
    scope
        .proposals()
        .create_proposal(ProposalRecord {
            id: Uuid::new_v4(),
            org_id,
            kind: ProposalKind::TeachSkill,
            target_id: bot_id,
            diff_enc: b"diff".to_vec(),
            evidence: serde_json::json!({}),
            tainted: true,
            state: ProposalState::Open,
            decided_by: None,
            decided_at: None,
            created_at: now,
        })
        .await
        .unwrap();

    let summary = summarize_away_activity(scope.as_ref(), sub_id, now - Duration::hours(1))
        .await
        .unwrap();
    assert_eq!(summary.started_runs, 2);
    assert_eq!(summary.batched_events, 1);
    assert_eq!(summary.dropped_events, 0);
    assert_eq!(summary.waiting_proposals, 1);
}
