-- Roles are created by scripts/pg-bootstrap.sql:
--   orcinus_owner (NOLOGIN or provisioning role, owns tables)
--   orcinus_app   (LOGIN, NOSUPERUSER, NOCREATEDB, NOCREATEROLE, NOBYPASSRLS)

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
BEGIN
  RAISE EXCEPTION 'audit is append-only';
END
$$;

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
