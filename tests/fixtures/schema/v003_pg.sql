ALTER TABLE audit ADD COLUMN chain_key_version INT NOT NULL DEFAULT 1;
ALTER TABLE org_audit_keys ADD COLUMN version INT NOT NULL DEFAULT 1;
ALTER TABLE org_audit_keys DROP CONSTRAINT org_audit_keys_pkey, ADD PRIMARY KEY (org_id, version);

ALTER TABLE runs DROP CONSTRAINT runs_state_check,
  ADD CONSTRAINT runs_state_check CHECK (state IN
    ('queued','running','paused_lease','suspended_approval','needs_attention','completed','failed','cancelled'));

CREATE TABLE dek_envelopes (
  key_id       UUID PRIMARY KEY,
  org_id       UUID NOT NULL REFERENCES organizations(id),
  scope        TEXT NOT NULL CHECK (scope IN ('org','subject')),
  subject_id   UUID,
  wrapped_dek  BYTEA NOT NULL,
  kek_ref      TEXT NOT NULL,
  state        TEXT NOT NULL CHECK (state IN ('active','shredded')),
  created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
  shredded_at  TIMESTAMPTZ,
  CHECK ((scope='subject') = (subject_id IS NOT NULL))
);
CREATE INDEX dek_envelopes_org_subject_idx ON dek_envelopes (org_id, subject_id);

CREATE TABLE secrets (
  id              UUID PRIMARY KEY,
  org_id          UUID NOT NULL REFERENCES organizations(id),
  handle          TEXT NOT NULL,
  kind            TEXT NOT NULL,
  value_enc       BYTEA NOT NULL,
  key_id          UUID NOT NULL REFERENCES dek_envelopes(key_id),
  origin_pattern  TEXT NOT NULL,
  created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (org_id, handle)
);

CREATE TABLE secret_grants (
  id          UUID PRIMARY KEY,
  org_id      UUID NOT NULL REFERENCES organizations(id),
  secret_id   UUID NOT NULL REFERENCES secrets(id),
  bot_id      UUID NOT NULL REFERENCES bots(id),
  granted_by  UUID NOT NULL,
  revoked_at  TIMESTAMPTZ,
  created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX secret_grants_lookup_idx ON secret_grants (org_id, secret_id, bot_id);

CREATE TABLE policy_rules (
  id               UUID PRIMARY KEY,
  org_id           UUID NOT NULL REFERENCES organizations(id),
  bot_id           UUID,
  tool_glob        TEXT NOT NULL,
  risk_class       TEXT NOT NULL,
  origin_matcher   TEXT,
  taint_condition  TEXT NOT NULL CHECK (taint_condition IN ('any','tainted','untainted')),
  effect           TEXT NOT NULL CHECK (effect IN ('allow','ask','deny')),
  taint_safe       BOOLEAN NOT NULL DEFAULT false,
  scope            TEXT NOT NULL CHECK (scope IN ('always','run')),
  expires_at       TIMESTAMPTZ,
  created_by       UUID NOT NULL,
  version          INT NOT NULL DEFAULT 1
);
CREATE INDEX policy_rules_org_idx ON policy_rules (org_id, bot_id);

CREATE TABLE approvals (
  id              UUID PRIMARY KEY,
  org_id          UUID NOT NULL REFERENCES organizations(id),
  run_id          UUID NOT NULL REFERENCES runs(id),
  step_no         INT NOT NULL,
  request_hash    BYTEA NOT NULL CHECK (octet_length(request_hash) = 32),
  summary         TEXT NOT NULL,
  risk_class      TEXT NOT NULL,
  origin          TEXT,
  tainted         BOOLEAN NOT NULL,
  state           TEXT NOT NULL CHECK (state IN ('pending','approved','denied','expired')),
  expires_at      TIMESTAMPTZ NOT NULL,
  decided_by      UUID,
  decided_at      TIMESTAMPTZ,
  decision_scope  TEXT CHECK (decision_scope IN ('once','run','always')),
  decision_sig    BYTEA,
  created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX approvals_pending ON approvals (org_id, state, expires_at);

CREATE TABLE token_maps (
  run_id      UUID PRIMARY KEY REFERENCES runs(id),
  org_id      UUID NOT NULL REFERENCES organizations(id),
  map_enc     BYTEA NOT NULL,
  key_id      UUID NOT NULL REFERENCES dek_envelopes(key_id),
  expires_at  TIMESTAMPTZ NOT NULL
);
CREATE INDEX token_maps_expiry_idx ON token_maps (org_id, expires_at);

CREATE TABLE budgets (
  id                  UUID PRIMARY KEY,
  org_id              UUID NOT NULL REFERENCES organizations(id),
  scope               TEXT NOT NULL,
  scope_id            UUID,
  period              TEXT NOT NULL,
  cap_micro_eur       BIGINT NOT NULL CHECK (cap_micro_eur >= 0),
  spent_micro_eur     BIGINT NOT NULL DEFAULT 0,
  reserved_micro_eur  BIGINT NOT NULL DEFAULT 0,
  on_cap              TEXT NOT NULL CHECK (on_cap IN ('stop','ask','degrade')),
  CHECK (spent_micro_eur + reserved_micro_eur >= 0)
);
CREATE INDEX budgets_org_scope_idx ON budgets (org_id, scope, scope_id);

CREATE TABLE budget_reservations (
  id                UUID PRIMARY KEY,
  budget_id         UUID NOT NULL REFERENCES budgets(id),
  run_id            UUID NOT NULL REFERENCES runs(id),
  amount_micro_eur  BIGINT NOT NULL CHECK (amount_micro_eur >= 0),
  state             TEXT NOT NULL CHECK (state IN ('held','settled','released')),
  created_at        TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX budget_res_run_idx ON budget_reservations (budget_id, run_id);

CREATE TABLE erasure_requests (
  id             UUID PRIMARY KEY,
  org_id         UUID NOT NULL REFERENCES organizations(id),
  subject_id     UUID NOT NULL,
  requested_by   UUID NOT NULL,
  state          TEXT NOT NULL CHECK (state IN ('tombstoned','shredded','compacting','done')),
  tombstone_key  TEXT,
  created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
  completed_at   TIMESTAMPTZ
);
CREATE INDEX erasure_org_subject_idx ON erasure_requests (org_id, subject_id);

CREATE TABLE media_artifacts (
  id             UUID PRIMARY KEY,
  org_id         UUID NOT NULL REFERENCES organizations(id),
  subject_id     UUID NOT NULL,
  session_id     UUID REFERENCES sessions(id),
  s3_key         TEXT NOT NULL,
  resource_kind  TEXT NOT NULL DEFAULT 'media',
  created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
  tombstoned     BOOLEAN NOT NULL DEFAULT false
);
CREATE INDEX media_artifacts_ttl_idx ON media_artifacts (org_id, resource_kind, created_at);

ALTER TABLE messages ADD COLUMN tombstoned BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE sessions ADD COLUMN tombstoned BOOLEAN NOT NULL DEFAULT false;

-- Row-level security (fail-closed when app.org_id unset)
DO $$
DECLARE t TEXT;
BEGIN
  FOREACH t IN ARRAY ARRAY[
    'dek_envelopes','secrets','secret_grants','policy_rules','approvals',
    'token_maps','budgets','erasure_requests','media_artifacts'
  ]
  LOOP
    EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
    EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', t);
    EXECUTE format($p$CREATE POLICY tenant_isolation ON %I
      USING (org_id = nullif(current_setting('app.org_id', true), '')::uuid)
      WITH CHECK (org_id = nullif(current_setting('app.org_id', true), '')::uuid)$p$, t);
  END LOOP;
END $$;

ALTER TABLE budget_reservations ENABLE ROW LEVEL SECURITY;
ALTER TABLE budget_reservations FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON budget_reservations
  USING (EXISTS (
    SELECT 1 FROM budgets b
    WHERE b.id = budget_reservations.budget_id
      AND b.org_id = nullif(current_setting('app.org_id', true), '')::uuid
  ))
  WITH CHECK (EXISTS (
    SELECT 1 FROM budgets b
    WHERE b.id = budget_reservations.budget_id
      AND b.org_id = nullif(current_setting('app.org_id', true), '')::uuid
  ));

GRANT SELECT, INSERT, UPDATE, DELETE ON
  dek_envelopes, secrets, secret_grants, policy_rules, approvals,
  token_maps, budgets, budget_reservations, erasure_requests, media_artifacts
  TO orcinus_app;
