use async_trait::async_trait;
use orcinus_core::OrgId;
use orcinus_store::contract::{RawStoreControl, run_all};
use orcinus_store::{StoreError, audit};
use orcinus_store_sqlite::{SqliteKeySource, SqliteStore, SqliteStoreConfig};
use tempfile::tempdir;
use zeroize::Zeroizing;

struct SqliteRawHandle<'a> {
    store: &'a SqliteStore,
}

#[async_trait]
impl RawStoreControl for SqliteRawHandle<'_> {
    async fn raw_update_audit(
        &self,
        org: OrgId,
        seq: u64,
        new_action: &str,
    ) -> Result<(), StoreError> {
        sqlx::query("UPDATE audit SET action_class = ?1 WHERE org_id = ?2 AND seq = ?3")
            .bind(new_action)
            .bind(org.as_uuid().as_bytes().as_slice())
            .bind(seq as i64)
            .execute(self.store.pool())
            .await
            .map(|_| ())
            .map_err(|e| {
                if e.to_string().contains("audit is append-only") {
                    StoreError::AuditImmutable(e.to_string())
                } else {
                    StoreError::Backend(e.to_string())
                }
            })
    }

    async fn raw_delete_audit(&self, org: OrgId, seq: u64) -> Result<(), StoreError> {
        sqlx::query("DELETE FROM audit WHERE org_id = ?1 AND seq = ?2")
            .bind(org.as_uuid().as_bytes().as_slice())
            .bind(seq as i64)
            .execute(self.store.pool())
            .await
            .map(|_| ())
            .map_err(|e| {
                if e.to_string().contains("audit is append-only") {
                    StoreError::AuditImmutable(e.to_string())
                } else {
                    StoreError::Backend(e.to_string())
                }
            })
    }

    async fn tamper_modify_audit_row(
        &self,
        org: OrgId,
        seq: u64,
        new_action: &str,
    ) -> Result<(), StoreError> {
        let mut tx = self.store.pool().begin().await.unwrap();
        sqlx::query("DROP TRIGGER IF EXISTS audit_no_update")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("UPDATE audit SET action_class = ?1 WHERE org_id = ?2 AND seq = ?3")
            .bind(new_action)
            .bind(org.as_uuid().as_bytes().as_slice())
            .bind(seq as i64)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query(
            "CREATE TRIGGER IF NOT EXISTS audit_no_update BEFORE UPDATE ON audit
             BEGIN SELECT RAISE(ABORT, 'audit is append-only'); END;",
        )
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
        Ok(())
    }

    async fn tamper_delete_audit_row(&self, org: OrgId, seq: u64) -> Result<(), StoreError> {
        let mut tx = self.store.pool().begin().await.unwrap();
        sqlx::query("DROP TRIGGER IF EXISTS audit_no_delete")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("DELETE FROM audit WHERE org_id = ?1 AND seq = ?2")
            .bind(org.as_uuid().as_bytes().as_slice())
            .bind(seq as i64)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query(
            "CREATE TRIGGER IF NOT EXISTS audit_no_delete BEFORE DELETE ON audit
             BEGIN SELECT RAISE(ABORT, 'audit is append-only'); END;",
        )
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
        Ok(())
    }

    async fn tamper_swap_audit_seq(
        &self,
        org: OrgId,
        seq_a: u64,
        seq_b: u64,
    ) -> Result<(), StoreError> {
        let mut tx = self.store.pool().begin().await.unwrap();
        sqlx::query("DROP TRIGGER IF EXISTS audit_no_update")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("UPDATE audit SET seq = 999999 WHERE org_id = ?1 AND seq = ?2")
            .bind(org.as_uuid().as_bytes().as_slice())
            .bind(seq_a as i64)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("UPDATE audit SET seq = ?3 WHERE org_id = ?1 AND seq = ?2")
            .bind(org.as_uuid().as_bytes().as_slice())
            .bind(seq_b as i64)
            .bind(seq_a as i64)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("UPDATE audit SET seq = ?2 WHERE org_id = ?1 AND seq = 999999")
            .bind(org.as_uuid().as_bytes().as_slice())
            .bind(seq_b as i64)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query(
            "CREATE TRIGGER IF NOT EXISTS audit_no_update BEFORE UPDATE ON audit
             BEGIN SELECT RAISE(ABORT, 'audit is append-only'); END;",
        )
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
        Ok(())
    }

    async fn raw_insert_half_waiver(
        &self,
        org: OrgId,
        provider_id: &str,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO provider_zdr_policies
               (org_id, provider_id, region, zdr_status, waiver_signed_by, waiver_signed_at)
             VALUES (?1, ?2, 'us-east-1', 'byo_key_unverified', ?3, NULL)",
        )
        .bind(org.as_uuid().as_bytes().as_slice())
        .bind(provider_id)
        .bind(uuid::Uuid::new_v4().as_bytes().as_slice())
        .execute(self.store.pool())
        .await
        .map(|_| ())
        .map_err(|e| StoreError::Constraint(e.to_string()))
    }

    async fn raw_insert_future_migration(&self, version: u32) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO schema_migrations (version, checksum, applied_at) VALUES (?1, ?2, ?3)",
        )
        .bind(version as i64)
        .bind(vec![0u8; 32])
        .bind(audit::format_timestamp_rfc3339(chrono::Utc::now()))
        .execute(self.store.pool())
        .await
        .map(|_| ())
        .map_err(|e| StoreError::Backend(e.to_string()))
    }
}

#[tokio::test]
async fn sqlite_passes_shared_store_contract() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("contract.db");
    let store = SqliteStore::open(SqliteStoreConfig {
        db_path,
        key_source: SqliteKeySource::RawKey(Zeroizing::new([0x77u8; 32])),
        audit_kek: Some([0x55u8; 32]),
        max_connections: 4,
    })
    .await
    .expect("open sqlite store");

    let raw = SqliteRawHandle { store: &store };
    run_all(&store, &raw, OrgId::new(), OrgId::new()).await;
}
