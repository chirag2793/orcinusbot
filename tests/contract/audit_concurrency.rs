use std::sync::Arc;

use orcinus_core::{ActorId, OrgId, OrgResidency};
use orcinus_store::{NewAudit, Store, audit};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use orcinus_tests::PgTestHarness;
use tempfile::tempdir;
use zeroize::Zeroizing;

async fn assert_concurrent_appends_linear(store: Arc<dyn Store>, org: OrgId, tasks: usize) {
    let salt = [0x66u8; 32];
    let mut handles = Vec::with_capacity(tasks);
    for i in 0..tasks {
        let st = Arc::clone(&store);
        handles.push(tokio::spawn(async move {
            let sc = st.scope(org).await.unwrap();
            let phmac = audit::compute_payload_hmac(&salt, &("conc", i)).unwrap();
            sc.audit()
                .append(NewAudit {
                    id: None,
                    actor_uuid: ActorId::new(),
                    action_class: format!("conc.{i}"),
                    payload_hmac: phmac,
                    created_at: None,
                })
                .await
                .expect("concurrent append succeeds")
        }));
    }

    let mut rows = Vec::with_capacity(tasks);
    for h in handles {
        rows.push(h.await.unwrap());
    }
    rows.sort_by_key(|r| r.seq);
    for (idx, row) in rows.iter().enumerate() {
        assert_eq!(row.seq, (idx as u64) + 1);
    }

    let sc = store.scope(org).await.unwrap();
    let report = sc.audit().verify(1).await.unwrap();
    assert!(report.is_valid(), "concurrent chain invalid: {report:?}");
    assert_eq!(report.checked_rows, tasks as u64);
}

#[tokio::test]
async fn sqlite_and_postgres_concurrent_audit_appends_yield_zero_forks() {
    let dir = tempdir().unwrap();
    let sqlite = Arc::new(
        SqliteStore::open(SqliteStoreConfig {
            db_path: dir.path().join("conc.db"),
            key_source: SqliteKeySource::RawKey(Zeroizing::new([0x21u8; 32])),
            audit_kek: Some([0x22u8; 32]),
            max_connections: 4,
        })
        .await
        .unwrap(),
    );
    sqlite.migrate().await.unwrap();
    let org_sq = OrgId::new();
    sqlite.ensure_org(org_sq, OrgResidency::Eu).await.unwrap();
    assert_concurrent_appends_linear(sqlite, org_sq, 24).await;

    let pg = PgTestHarness::start().await;
    pg.store.migrate().await.unwrap();
    let org_pg = OrgId::new();
    pg.store.ensure_org(org_pg, OrgResidency::Eu).await.unwrap();
    let pg_arc: Arc<dyn Store> = Arc::new(pg.store);
    assert_concurrent_appends_linear(pg_arc, org_pg, 24).await;
    drop(pg._container);
}
