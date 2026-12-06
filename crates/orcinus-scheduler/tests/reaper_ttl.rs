use std::sync::Arc;

use async_trait::async_trait;
use chrono::{Duration, Utc};
use orcinus_core::SubjectId;
use orcinus_scheduler::reaper::{ObjectPurger, ReaperConfig, ReaperError, ReaperService};
use orcinus_store::{
    BotRecord, BotState, ErasureRequestRecord, MediaArtifactRecord, MessageRole,
    RetentionPolicyRecord, SessionRecord, Store,
};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use tempfile::tempdir;
use tokio::sync::Mutex;
use uuid::Uuid;
use zeroize::Zeroizing;

#[derive(Default)]
struct RecordingPurger {
    purged_prefixes: Mutex<Vec<String>>,
    purged_keys: Mutex<Vec<String>>,
}

#[async_trait]
impl ObjectPurger for RecordingPurger {
    async fn purge_prefix(&self, prefix: &str) -> Result<u64, ReaperError> {
        self.purged_prefixes.lock().await.push(prefix.to_string());
        Ok(1)
    }

    async fn purge_keys(&self, keys: &[String]) -> Result<u64, ReaperError> {
        let mut g = self.purged_keys.lock().await;
        for k in keys {
            g.push(k.clone());
        }
        Ok(keys.len() as u64)
    }
}

#[tokio::test]
async fn reaper_compacts_tombstoned_erasure_and_purges_expired_media_by_retention_policy() {
    let dir = tempdir().unwrap();
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path: dir.path().join("reaper.db"),
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x51u8; 32])),
        audit_kek: Some([0x77u8; 32]),
        max_connections: 4,
    })
    .await
    .unwrap();
    store.migrate().await.unwrap();
    let scope = store.local_scope().await.unwrap();
    let org_id = scope.org_id();
    let now = Utc::now();

    let sub_erased = SubjectId::new();
    let sub_active = SubjectId::new();

    let bot_id = Uuid::new_v4();
    scope
        .bots()
        .upsert(BotRecord {
            id: bot_id,
            org_id,
            name: "reaper-bot".into(),
            owner_subject: sub_active,
            config: serde_json::json!({}),
            state: BotState::Active,
            created_at: now,
            updated_at: now,
        })
        .await
        .unwrap();

    // Seed tombstoned subject data
    let sess_erased = Uuid::new_v4();
    scope
        .sessions()
        .create(SessionRecord {
            id: sess_erased,
            org_id,
            bot_id,
            subject_id: sub_erased,
            title: None,
            created_at: now,
        })
        .await
        .unwrap();
    scope
        .messages()
        .append(
            sess_erased,
            sub_erased,
            MessageRole::User,
            scope.seal_interim(b"erase me").unwrap(),
            "k1",
            false,
        )
        .await
        .unwrap();
    scope
        .erasures()
        .mark_subject_tombstoned(sub_erased)
        .await
        .unwrap();
    let er_id = Uuid::new_v4();
    scope
        .erasures()
        .create(ErasureRequestRecord {
            id: er_id,
            org_id,
            subject_id: sub_erased,
            requested_by: sub_erased,
            state: "compacting".into(),
            tombstone_key: Some(format!("subject/{}", sub_erased.as_uuid())),
            created_at: now,
            completed_at: None,
        })
        .await
        .unwrap();

    // Seed media artifacts: default 7-day policy vs custom 3-day screenshot policy
    scope
        .retention()
        .upsert(RetentionPolicyRecord {
            org_id,
            resource_kind: "screenshot".into(),
            ttl_days: 3,
        })
        .await
        .unwrap();

    let expired_default = MediaArtifactRecord {
        id: Uuid::new_v4(),
        org_id,
        subject_id: sub_active,
        session_id: None,
        s3_key: "media/expired_8d.png".into(),
        resource_kind: "media".into(),
        created_at: now - Duration::days(8),
        tombstoned: false,
    };
    let fresh_default = MediaArtifactRecord {
        id: Uuid::new_v4(),
        org_id,
        subject_id: sub_active,
        session_id: None,
        s3_key: "media/fresh_2d.png".into(),
        resource_kind: "media".into(),
        created_at: now - Duration::days(2),
        tombstoned: false,
    };
    let expired_custom = MediaArtifactRecord {
        id: Uuid::new_v4(),
        org_id,
        subject_id: sub_active,
        session_id: None,
        s3_key: "screenshots/expired_4d.png".into(),
        resource_kind: "screenshot".into(),
        created_at: now - Duration::days(4),
        tombstoned: false,
    };
    scope
        .media_artifacts()
        .insert(expired_default)
        .await
        .unwrap();
    scope
        .media_artifacts()
        .insert(fresh_default.clone())
        .await
        .unwrap();
    scope
        .media_artifacts()
        .insert(expired_custom)
        .await
        .unwrap();

    let purger = Arc::new(RecordingPurger::default());
    let outcome = ReaperService::run_once(&*scope, purger.as_ref(), &ReaperConfig::default(), now)
        .await
        .unwrap();

    assert_eq!(outcome.completed_erasure_requests, 1);
    assert!(outcome.compacted_rows >= 2);
    assert_eq!(outcome.purged_media_rows, 2);

    let er = scope.erasures().get(er_id).await.unwrap().unwrap();
    assert_eq!(er.state, "done");
    assert!(er.completed_at.is_some());

    let keys = purger.purged_keys.lock().await;
    assert!(keys.contains(&"media/expired_8d.png".to_string()));
    assert!(keys.contains(&"screenshots/expired_4d.png".to_string()));
    assert!(!keys.contains(&"media/fresh_2d.png".to_string()));
    drop(keys);

    // Idempotent second run changes nothing
    let second = ReaperService::run_once(&*scope, purger.as_ref(), &ReaperConfig::default(), now)
        .await
        .unwrap();
    assert_eq!(second.completed_erasure_requests, 0);
    assert_eq!(second.purged_media_rows, 0);
}
