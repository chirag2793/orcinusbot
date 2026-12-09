CREATE TABLE guest_images (
  id           UUID PRIMARY KEY,
  os           TEXT NOT NULL CHECK (os IN ('linux','windows','macos')),
  version      TEXT NOT NULL,
  format       TEXT NOT NULL CHECK (format IN ('oci','wsl2_rootfs','kernel_disk')),
  digest       BYTEA NOT NULL CHECK (octet_length(digest) = 32),
  signature    BYTEA NOT NULL,
  capabilities JSONB NOT NULL DEFAULT '{}',
  local_path   TEXT,
  verified_at  TIMESTAMPTZ,
  UNIQUE (os, version, format)
);

CREATE TABLE app_settings (
  org_id UUID NOT NULL REFERENCES organizations(id),
  key    TEXT NOT NULL,
  value  JSONB NOT NULL,
  PRIMARY KEY (org_id, key)
);

CREATE TABLE policy_lock_state (
  org_id      UUID PRIMARY KEY REFERENCES organizations(id),
  lock        JSONB NOT NULL,
  signature   BYTEA NOT NULL,
  fetched_at  TIMESTAMPTZ NOT NULL,
  valid_until TIMESTAMPTZ NOT NULL
);

CREATE TABLE stt_models (
  id          TEXT PRIMARY KEY,
  size_bytes  BIGINT NOT NULL CHECK (size_bytes >= 0),
  sha256      BYTEA NOT NULL CHECK (octet_length(sha256) = 32),
  local_path  TEXT,
  verified_at TIMESTAMPTZ
);

CREATE TABLE import_sessions (
  id         UUID PRIMARY KEY,
  org_id     UUID NOT NULL REFERENCES organizations(id),
  source     TEXT NOT NULL CHECK (source IN ('1password','bitwarden')),
  mode       TEXT NOT NULL CHECK (mode IN ('reference','copy')),
  item_count INT NOT NULL CHECK (item_count >= 0),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX import_sessions_org_idx ON import_sessions (org_id, created_at);

CREATE TABLE update_state (
  id                    INT PRIMARY KEY CHECK (id = 1),
  channel               TEXT NOT NULL CHECK (channel IN ('stable','beta')),
  last_manifest_version TEXT NOT NULL,
  last_manifest_pub_date TIMESTAMPTZ NOT NULL,
  previous_bundle_path  TEXT
);

-- Row-level security on org-scoped tables (fail-closed when app.org_id unset)
DO $$
DECLARE t TEXT;
BEGIN
  FOREACH t IN ARRAY ARRAY['app_settings','policy_lock_state','import_sessions']
  LOOP
    EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
    EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', t);
    EXECUTE format($p$CREATE POLICY tenant_isolation ON %I
      USING (org_id = nullif(current_setting('app.org_id', true), '')::uuid)
      WITH CHECK (org_id = nullif(current_setting('app.org_id', true), '')::uuid)$p$, t);
  END LOOP;
END $$;

GRANT SELECT, INSERT, UPDATE, DELETE ON
  guest_images, app_settings, policy_lock_state, stt_models, import_sessions, update_state
  TO orcinus_app;
