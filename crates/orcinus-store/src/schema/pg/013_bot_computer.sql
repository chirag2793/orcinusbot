CREATE TABLE browser_profiles (
  bot_id     UUID PRIMARY KEY REFERENCES bots(id),
  org_id     UUID NOT NULL REFERENCES organizations(id),
  object_ref TEXT NOT NULL,
  key_id     UUID NOT NULL REFERENCES dek_envelopes(key_id),
  size_bytes BIGINT NOT NULL DEFAULT 0 CHECK (size_bytes >= 0),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE help_requests (
  id         UUID PRIMARY KEY,
  org_id     UUID NOT NULL REFERENCES organizations(id),
  run_id     UUID NOT NULL REFERENCES runs(id),
  reason     TEXT NOT NULL CHECK (reason IN ('sign_in','one_time_code','captcha','other')),
  state      TEXT NOT NULL CHECK (state IN ('waiting','done','declined','expired')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  expires_at TIMESTAMPTZ NOT NULL
);
CREATE INDEX help_requests_run_idx ON help_requests (org_id, run_id, state);

CREATE TABLE bot_files (
  id         UUID PRIMARY KEY,
  org_id     UUID NOT NULL REFERENCES organizations(id),
  bot_id     UUID NOT NULL REFERENCES bots(id),
  run_id     UUID REFERENCES runs(id),
  name       TEXT NOT NULL,
  size_bytes BIGINT NOT NULL CHECK (size_bytes >= 0),
  digest     BYTEA NOT NULL CHECK (octet_length(digest) = 32),
  direction  TEXT NOT NULL CHECK (direction IN ('from_user','from_bot')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX bot_files_bot_idx ON bot_files (org_id, bot_id, created_at);

CREATE TABLE bot_egress_rules (
  bot_id UUID NOT NULL REFERENCES bots(id),
  org_id UUID NOT NULL REFERENCES organizations(id),
  suffix TEXT NOT NULL,
  effect TEXT NOT NULL CHECK (effect IN ('allow','block')),
  PRIMARY KEY (bot_id, suffix)
);

-- Row-level security on all 013 tenant-scoped tables (fail-closed when app.org_id unset)
DO $$
DECLARE t TEXT;
BEGIN
  FOREACH t IN ARRAY ARRAY['browser_profiles','help_requests','bot_files','bot_egress_rules']
  LOOP
    EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
    EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', t);
    EXECUTE format($p$CREATE POLICY tenant_isolation ON %I
      USING (org_id = nullif(current_setting('app.org_id', true), '')::uuid)
      WITH CHECK (org_id = nullif(current_setting('app.org_id', true), '')::uuid)$p$, t);
  END LOOP;
END $$;

GRANT SELECT, INSERT, UPDATE, DELETE ON
  browser_profiles, help_requests, bot_files, bot_egress_rules
  TO orcinus_app;
