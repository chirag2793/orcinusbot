use async_trait::async_trait;
use orcinus_core::OrgId;
use orcinus_store::StoreError;
use orcinus_store::contract::{RawStoreControl, run_all};
use orcinus_tests::{PgTestHarness, map_pg_raw_error};
use sqlx::PgPool;

struct PgRawHandle<'a> {
    admin_pool: &'a PgPool,
    owner_pool: &'a PgPool,
}

#[async_trait]
impl RawStoreControl for PgRawHandle<'_> {
    async fn raw_update_audit(
        &self,
        org: OrgId,
        seq: u64,
        new_action: &str,
    ) -> Result<(), StoreError> {
        let mut tx = self.owner_pool.begin().await.map_err(map_pg_raw_error)?;
        sqlx::query("SELECT set_config('app.org_id', $1, true)")
            .bind(org.to_string())
            .execute(&mut *tx)
            .await
            .map_err(map_pg_raw_error)?;
        sqlx::query("UPDATE audit SET action_class = $1 WHERE org_id = $2 AND seq = $3")
            .bind(new_action)
            .bind(org.as_uuid())
            .bind(seq as i64)
            .execute(&mut *tx)
            .await
            .map(|_| ())
            .map_err(map_pg_raw_error)
    }

    async fn raw_delete_audit(&self, org: OrgId, seq: u64) -> Result<(), StoreError> {
        let mut tx = self.owner_pool.begin().await.map_err(map_pg_raw_error)?;
        sqlx::query("SELECT set_config('app.org_id', $1, true)")
            .bind(org.to_string())
            .execute(&mut *tx)
            .await
            .map_err(map_pg_raw_error)?;
        sqlx::query("DELETE FROM audit WHERE org_id = $1 AND seq = $2")
            .bind(org.as_uuid())
            .bind(seq as i64)
            .execute(&mut *tx)
            .await
            .map(|_| ())
            .map_err(map_pg_raw_error)
    }

    async fn tamper_modify_audit_row(
        &self,
        org: OrgId,
        seq: u64,
        new_action: &str,
    ) -> Result<(), StoreError> {
        sqlx::query("ALTER TABLE audit DISABLE TRIGGER audit_no_update")
            .execute(self.admin_pool)
            .await
            .unwrap();
        sqlx::query("UPDATE audit SET action_class = $1 WHERE org_id = $2 AND seq = $3")
            .bind(new_action)
            .bind(org.as_uuid())
            .bind(seq as i64)
            .execute(self.admin_pool)
            .await
            .unwrap();
        sqlx::query("ALTER TABLE audit ENABLE TRIGGER audit_no_update")
            .execute(self.admin_pool)
            .await
            .unwrap();
        Ok(())
    }

    async fn tamper_delete_audit_row(&self, org: OrgId, seq: u64) -> Result<(), StoreError> {
        sqlx::query("ALTER TABLE audit DISABLE TRIGGER audit_no_update")
            .execute(self.admin_pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM audit WHERE org_id = $1 AND seq = $2")
            .bind(org.as_uuid())
            .bind(seq as i64)
            .execute(self.admin_pool)
            .await
            .unwrap();
        sqlx::query("ALTER TABLE audit ENABLE TRIGGER audit_no_update")
            .execute(self.admin_pool)
            .await
            .unwrap();
        Ok(())
    }

    async fn tamper_swap_audit_seq(
        &self,
        org: OrgId,
        seq_a: u64,
        seq_b: u64,
    ) -> Result<(), StoreError> {
        sqlx::query("ALTER TABLE audit DISABLE TRIGGER audit_no_update")
            .execute(self.admin_pool)
            .await
            .unwrap();
        sqlx::query("UPDATE audit SET seq = 999999 WHERE org_id = $1 AND seq = $2")
            .bind(org.as_uuid())
            .bind(seq_a as i64)
            .execute(self.admin_pool)
            .await
            .unwrap();
        sqlx::query("UPDATE audit SET seq = $3 WHERE org_id = $1 AND seq = $2")
            .bind(org.as_uuid())
            .bind(seq_b as i64)
            .bind(seq_a as i64)
            .execute(self.admin_pool)
            .await
            .unwrap();
        sqlx::query("UPDATE audit SET seq = $2 WHERE org_id = $1 AND seq = 999999")
            .bind(org.as_uuid())
            .bind(seq_b as i64)
            .execute(self.admin_pool)
            .await
            .unwrap();
        sqlx::query("ALTER TABLE audit ENABLE TRIGGER audit_no_update")
            .execute(self.admin_pool)
            .await
            .unwrap();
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
             VALUES ($1, $2, 'us-east-1', 'byo_key_unverified', $3, NULL)",
        )
        .bind(org.as_uuid())
        .bind(provider_id)
        .bind(uuid::Uuid::new_v4())
        .execute(self.admin_pool)
        .await
        .map(|_| ())
        .map_err(map_pg_raw_error)
    }

    async fn raw_insert_future_migration(&self, version: u32) -> Result<(), StoreError> {
        sqlx::query("INSERT INTO schema_migrations (version, checksum) VALUES ($1, $2)")
            .bind(version as i32)
            .bind(vec![0u8; 32])
            .execute(self.admin_pool)
            .await
            .map(|_| ())
            .map_err(map_pg_raw_error)
    }
}

#[tokio::test]
async fn postgres_passes_shared_store_contract() {
    let harness = PgTestHarness::start().await;
    let raw = PgRawHandle {
        admin_pool: &harness.admin_pool,
        owner_pool: harness.store.provisioning_pool(),
    };
    run_all(&harness.store, &raw, OrgId::new(), OrgId::new()).await;
}
