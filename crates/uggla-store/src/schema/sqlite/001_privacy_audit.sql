CREATE TABLE schema_migrations (
  version     INTEGER PRIMARY KEY,
  checksum    BLOB NOT NULL,
  applied_at  TEXT NOT NULL
);

CREATE TABLE organizations (
  id          BLOB PRIMARY KEY CHECK (length(id) = 16),
  residency   TEXT NOT NULL CHECK (residency IN ('eu','other')),
  created_at  TEXT NOT NULL
);

CREATE TABLE subject_keys (
  subject_id      BLOB PRIMARY KEY CHECK (length(subject_id) = 16),
  org_id          BLOB NOT NULL REFERENCES organizations(id),
  kms_key_ref     TEXT NOT NULL,
  audit_salt_enc  BLOB NOT NULL,
  rotated_at      TEXT NOT NULL
);
CREATE INDEX subject_keys_org_idx ON subject_keys (org_id);

CREATE TABLE provider_zdr_policies (
  org_id            BLOB NOT NULL REFERENCES organizations(id),
  provider_id       TEXT NOT NULL,
  region            TEXT NOT NULL,
  zdr_status        TEXT NOT NULL CHECK (zdr_status IN ('platform_managed_zdr','byo_key_unverified')),
  waiver_signed_by  BLOB CHECK (waiver_signed_by IS NULL OR length(waiver_signed_by) = 16),
  waiver_signed_at  TEXT,
  PRIMARY KEY (org_id, provider_id),
  CHECK ((waiver_signed_by IS NULL) = (waiver_signed_at IS NULL))
);

CREATE TABLE retention_policies (
  org_id         BLOB NOT NULL REFERENCES organizations(id),
  resource_kind  TEXT NOT NULL,
  ttl_days       INTEGER NOT NULL CHECK (ttl_days > 0),
  PRIMARY KEY (org_id, resource_kind)
);

CREATE TABLE org_audit_keys (
  org_id         BLOB PRIMARY KEY REFERENCES organizations(id),
  chain_key_enc  BLOB NOT NULL,
  created_at     TEXT NOT NULL
);

CREATE TABLE audit (
  id            BLOB NOT NULL CHECK (length(id) = 16),
  org_id        BLOB NOT NULL REFERENCES organizations(id),
  seq           INTEGER NOT NULL CHECK (seq >= 1),
  actor_uuid    BLOB NOT NULL CHECK (length(actor_uuid) = 16),
  action_class  TEXT NOT NULL,
  payload_hmac  BLOB NOT NULL CHECK (length(payload_hmac) = 32),
  prev_hash     BLOB NOT NULL CHECK (length(prev_hash) = 32),
  row_hash      BLOB NOT NULL CHECK (length(row_hash) = 32),
  created_at    TEXT NOT NULL,
  PRIMARY KEY (org_id, seq),
  UNIQUE (id)
);

CREATE TRIGGER audit_no_update BEFORE UPDATE ON audit
BEGIN
  SELECT RAISE(ABORT, 'audit is append-only');
END;

CREATE TRIGGER audit_no_delete BEFORE DELETE ON audit
BEGIN
  SELECT RAISE(ABORT, 'audit is append-only');
END;
