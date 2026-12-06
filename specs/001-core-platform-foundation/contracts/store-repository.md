# Contract: Store Repository (`orcinus-store`)

```rust
#[async_trait]
pub trait Store: Send + Sync {
    async fn scope(&self, org: OrgId) -> Result<Box<dyn OrgScope>, StoreError>; // sets tenant context
    async fn migrate(&self) -> Result<(), StoreError>;     // forward-only; Err(SchemaTooNew)
    async fn health(&self) -> Result<(), StoreError>;
}
pub trait OrgScope: Send + Sync {
    fn subject_keys(&self) -> &dyn SubjectKeyRepo;
    fn provider_policies(&self) -> &dyn ProviderPolicyRepo;
    fn retention(&self) -> &dyn RetentionRepo;
    fn audit(&self) -> &dyn AuditRepo;
}
pub trait AuditRepo {
    async fn append(&self, e: NewAudit) -> Result<AuditRow, StoreError>;   // handles seq/prev/row_hash
    async fn verify(&self, from_seq: u64) -> Result<ChainReport, StoreError>; // first broken seq or Ok
}
pub enum StoreError { WrongKey, SchemaTooNew{found:u32,max:u32}, TenantMissing, Conflict, Backend(String) }
```

## Contract suite obligations (`run_all` — executed against pg and sqlite)
1. CRUD round-trips for each repo; unique/CHECK violations map to the same `StoreError` variants.
2. Waiver both-or-neither enforced.
3. `append` yields contiguous `seq`, correct `prev_hash`; concurrent appends (N tasks) yield no forks.
4. `verify` detects modify / delete / reorder (mutation done through a test-only raw handle).
5. UPDATE/DELETE on `audit` rejected.
6. Cross-tenant: scope(A) never sees B's rows; pg-only extra test: raw connection without `app.org_id` returns 0 rows and rejects inserts.
7. `migrate` twice is a no-op; DB with higher version → `SchemaTooNew`.
8. SQLite-only: wrong key → `WrongKey`; raw file scan contains no seeded marker string.
9. pg-only: connection refused when server offers < TLS 1.3.
