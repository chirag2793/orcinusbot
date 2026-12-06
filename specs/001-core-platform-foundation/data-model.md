# Data Model: Core Platform Foundation

## Entities

| Entity | Key fields | Notes |
| --- | --- | --- |
| organizations | id, residency (`eu`/`other`), created_at | Local edition has one constant row |
| subject_keys | subject_id, org_id, kms_key_ref, audit_salt_enc, rotated_at | Erasure (S2) destroys key + salt |
| provider_zdr_policies | org_id, provider_id, region, zdr_status, waiver_signed_by, waiver_signed_at | Waiver both-or-neither |
| retention_policies | org_id, resource_kind, ttl_days | Default 7 days for media kinds (applied in S2) |
| org_audit_keys | org_id, chain_key_enc, created_at | Wrapped chain key for `row_hash` |
| audit | id, org_id, seq, actor_uuid, action_class, payload_hmac, prev_hash, row_hash, created_at | Append-only, zero PII |
| schema_migrations | version, checksum, applied_at | Forward-only |

Relationships: every table except `organizations` references `organizations(id)`. `audit.actor_uuid` and `subject_keys.subject_id` are opaque UUIDs with no FK to any PII table.

State rules: `audit` rows are immutable; `provider_zdr_policies.zdr_status` ∈ {`platform_managed_zdr`, `byo_key_unverified`}; a waiver exists only if both `waiver_signed_by` and `waiver_signed_at` are set.

## Postgres DDL — `crates/orcinus-store/src/schema/pg/001_privacy_audit.sql`

```sql
-- Roles are created by infra bootstrap: orcinus_owner (owns objects), orcinus_app (runtime, NOBYPASSRLS).
CREATE TABLE schema_migrations (
  version     INT PRIMARY KEY,
  checksum    BYTEA NOT NULL,
  applied_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE organizations (
  id          UUID PRIMARY KEY,
  residency   TEXT NOT NULL CHECK (residency IN ('eu','other')),
  created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE subject_keys (
  subject_id      UUID PRIMARY KEY,
  org_id          UUID NOT NULL REFERENCES organizations(id),
  kms_key_ref     TEXT NOT NULL,
  audit_salt_enc  BYTEA NOT NULL,
  rotated_at      TIMESTAMPTZ NOT NULL
);
CREATE INDEX subject_keys_org_idx ON subject_keys (org_id);

CREATE TABLE provider_zdr_policies (
  org_id            UUID NOT NULL REFERENCES organizations(id),
  provider_id       TEXT NOT NULL,
  region            TEXT NOT NULL,
  zdr_status        TEXT NOT NULL CHECK (zdr_status IN ('platform_managed_zdr','byo_key_unverified')),
  waiver_signed_by  UUID,
  waiver_signed_at  TIMESTAMPTZ,
  PRIMARY KEY (org_id, provider_id),
  CHECK ((waiver_signed_by IS NULL) = (waiver_signed_at IS NULL))
);

CREATE TABLE retention_policies (
  org_id         UUID NOT NULL REFERENCES organizations(id),
  resource_kind  TEXT NOT NULL,
  ttl_days       INT  NOT NULL CHECK (ttl_days > 0),
  PRIMARY KEY (org_id, resource_kind)
);

CREATE TABLE org_audit_keys (
  org_id         UUID PRIMARY KEY REFERENCES organizations(id),
  chain_key_enc  BYTEA NOT NULL,
  created_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE audit (
  id            UUID NOT NULL,
  org_id        UUID NOT NULL REFERENCES organizations(id),
  seq           BIGINT NOT NULL CHECK (seq >= 1),
  actor_uuid    UUID NOT NULL,
  action_class  TEXT NOT NULL,
  payload_hmac  BYTEA NOT NULL CHECK (octet_length(payload_hmac) = 32),
  prev_hash     BYTEA NOT NULL CHECK (octet_length(prev_hash) = 32),
  row_hash      BYTEA NOT NULL CHECK (octet_length(row_hash) = 32),
  created_at    TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (org_id, seq),
  UNIQUE (id)
);

-- Append-only enforcement
CREATE FUNCTION audit_immutable() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN RAISE EXCEPTION 'audit is append-only'; END $$;
CREATE TRIGGER audit_no_update BEFORE UPDATE OR DELETE ON audit
  FOR EACH ROW EXECUTE FUNCTION audit_immutable();
CREATE TRIGGER audit_no_truncate BEFORE TRUNCATE ON audit
  FOR EACH STATEMENT EXECUTE FUNCTION audit_immutable();

-- Row-level security (fail-closed when app.org_id unset)
DO $$
DECLARE t TEXT;
BEGIN
  FOREACH t IN ARRAY ARRAY['subject_keys','provider_zdr_policies','retention_policies','org_audit_keys','audit']
  LOOP
    EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
    EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', t);
    EXECUTE format($p$CREATE POLICY tenant_isolation ON %I
      USING (org_id = nullif(current_setting('app.org_id', true), '')::uuid)
      WITH CHECK (org_id = nullif(current_setting('app.org_id', true), '')::uuid)$p$, t);
  END LOOP;
END $$;
ALTER TABLE organizations ENABLE ROW LEVEL SECURITY;
ALTER TABLE organizations FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON organizations
  USING (id = nullif(current_setting('app.org_id', true), '')::uuid)
  WITH CHECK (id = nullif(current_setting('app.org_id', true), '')::uuid);

GRANT SELECT, INSERT ON audit, org_audit_keys TO orcinus_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON subject_keys, provider_zdr_policies, retention_policies TO orcinus_app;
GRANT SELECT ON organizations TO orcinus_app;
```

Notes: org creation and `schema_migrations` run under a separate provisioning role (not `orcinus_app`). The `audit` trigger also blocks the reaper from deleting rows, which is intended since rows hold no PII.

## SQLite DDL — `crates/orcinus-store/src/schema/sqlite/001_privacy_audit.sql`

Same tables with these type mappings: `UUID`→`BLOB(16)` (CHECK length 16), `TIMESTAMPTZ`→`TEXT` RFC 3339 UTC, `BYTEA`→`BLOB`, `BIGINT`→`INTEGER`. No RLS (single constant org; every repository call binds the constant org id). Triggers:

```sql
CREATE TRIGGER audit_no_update BEFORE UPDATE ON audit BEGIN SELECT RAISE(ABORT,'audit is append-only'); END;
CREATE TRIGGER audit_no_delete BEFORE DELETE ON audit BEGIN SELECT RAISE(ABORT,'audit is append-only'); END;
```

Connection PRAGMAs (after keying): `cipher_page_size=4096`, `journal_mode=WAL`, `foreign_keys=ON`, `secure_delete=ON`.

## Audit chain algorithm

```
genesis_prev = 32 × 0x00
payload_hmac = HMAC-SHA256(audit_salt(subject or org), canonical_cbor(payload))
row_hash     = HMAC-SHA256(chain_key(org),
                 be64(seq) ‖ id ‖ actor_uuid ‖ utf8(action_class) ‖ payload_hmac ‖ prev_hash ‖ rfc3339(created_at))
append:  tail = SELECT seq,row_hash FROM audit WHERE org_id=$1 ORDER BY seq DESC LIMIT 1
         INSERT seq = tail.seq+1, prev_hash = tail.row_hash  -- unique (org_id,seq) rejects racing writers → retry
verify:  recompute row_hash for each row in seq order; check seq contiguous from 1 and prev_hash == previous row_hash
```
