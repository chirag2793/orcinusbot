ALTER TABLE audit ADD COLUMN chain_key_version INTEGER NOT NULL DEFAULT 1;

CREATE TABLE org_audit_keys_v3 (
  org_id         BLOB NOT NULL REFERENCES organizations(id),
  version        INTEGER NOT NULL DEFAULT 1,
  chain_key_enc  BLOB NOT NULL,
  created_at     TEXT NOT NULL,
  PRIMARY KEY (org_id, version)
);
INSERT INTO org_audit_keys_v3 (org_id, version, chain_key_enc, created_at)
SELECT org_id, 1, chain_key_enc, created_at FROM org_audit_keys;
DROP TABLE org_audit_keys;
ALTER TABLE org_audit_keys_v3 RENAME TO org_audit_keys;

CREATE TABLE runs_v3 (
  id                BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id            BLOB NOT NULL REFERENCES organizations(id),
  session_id        BLOB NOT NULL REFERENCES sessions(id),
  bot_id            BLOB NOT NULL REFERENCES bots(id),
  state             TEXT NOT NULL CHECK (state IN
    ('queued','running','paused_lease','suspended_approval','needs_attention','completed','failed','cancelled')),
  claimed_by        TEXT,
  claim_expires_at  TEXT,
  tainted           INTEGER NOT NULL DEFAULT 0 CHECK (tainted IN (0,1)),
  created_at        TEXT NOT NULL,
  finished_at       TEXT
);
INSERT INTO runs_v3 (id, org_id, session_id, bot_id, state, claimed_by, claim_expires_at, tainted, created_at, finished_at)
SELECT id, org_id, session_id, bot_id, state, claimed_by, claim_expires_at, tainted, created_at, finished_at FROM runs;
DROP TABLE runs;
ALTER TABLE runs_v3 RENAME TO runs;
CREATE INDEX runs_claim_idx ON runs (state, claim_expires_at);

CREATE TABLE dek_envelopes (
  key_id       BLOB PRIMARY KEY CHECK (length(key_id) = 16),
  org_id       BLOB NOT NULL REFERENCES organizations(id),
  scope        TEXT NOT NULL CHECK (scope IN ('org','subject')),
  subject_id   BLOB CHECK (subject_id IS NULL OR length(subject_id) = 16),
  wrapped_dek  BLOB NOT NULL,
  kek_ref      TEXT NOT NULL,
  state        TEXT NOT NULL CHECK (state IN ('active','shredded')),
  created_at   TEXT NOT NULL,
  shredded_at  TEXT,
  CHECK ((scope='subject') = (subject_id IS NOT NULL))
);
CREATE INDEX dek_envelopes_org_subject_idx ON dek_envelopes (org_id, subject_id);

CREATE TABLE secrets (
  id              BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id          BLOB NOT NULL REFERENCES organizations(id),
  handle          TEXT NOT NULL,
  kind            TEXT NOT NULL,
  value_enc       BLOB NOT NULL,
  key_id          BLOB NOT NULL REFERENCES dek_envelopes(key_id),
  origin_pattern  TEXT NOT NULL,
  created_at      TEXT NOT NULL,
  UNIQUE (org_id, handle)
);

CREATE TABLE secret_grants (
  id          BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id      BLOB NOT NULL REFERENCES organizations(id),
  secret_id   BLOB NOT NULL REFERENCES secrets(id),
  bot_id      BLOB NOT NULL REFERENCES bots(id),
  granted_by  BLOB NOT NULL CHECK (length(granted_by) = 16),
  revoked_at  TEXT,
  created_at  TEXT NOT NULL
);
CREATE INDEX secret_grants_lookup_idx ON secret_grants (org_id, secret_id, bot_id);

CREATE TABLE policy_rules (
  id               BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id           BLOB NOT NULL REFERENCES organizations(id),
  bot_id           BLOB CHECK (bot_id IS NULL OR length(bot_id) = 16),
  tool_glob        TEXT NOT NULL,
  risk_class       TEXT NOT NULL,
  origin_matcher   TEXT,
  taint_condition  TEXT NOT NULL CHECK (taint_condition IN ('any','tainted','untainted')),
  effect           TEXT NOT NULL CHECK (effect IN ('allow','ask','deny')),
  taint_safe       INTEGER NOT NULL DEFAULT 0 CHECK (taint_safe IN (0,1)),
  scope            TEXT NOT NULL CHECK (scope IN ('always','run')),
  expires_at       TEXT,
  created_by       BLOB NOT NULL CHECK (length(created_by) = 16),
  version          INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX policy_rules_org_idx ON policy_rules (org_id, bot_id);

CREATE TABLE approvals (
  id              BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id          BLOB NOT NULL REFERENCES organizations(id),
  run_id          BLOB NOT NULL REFERENCES runs(id),
  step_no         INTEGER NOT NULL,
  request_hash    BLOB NOT NULL CHECK (length(request_hash) = 32),
  summary         TEXT NOT NULL,
  risk_class      TEXT NOT NULL,
  origin          TEXT,
  tainted         INTEGER NOT NULL CHECK (tainted IN (0,1)),
  state           TEXT NOT NULL CHECK (state IN ('pending','approved','denied','expired')),
  expires_at      TEXT NOT NULL,
  decided_by      BLOB CHECK (decided_by IS NULL OR length(decided_by) = 16),
  decided_at      TEXT,
  decision_scope  TEXT CHECK (decision_scope IN ('once','run','always')),
  decision_sig    BLOB,
  created_at      TEXT NOT NULL
);
CREATE INDEX approvals_pending ON approvals (org_id, state, expires_at);

CREATE TABLE token_maps (
  run_id      BLOB PRIMARY KEY REFERENCES runs(id),
  org_id      BLOB NOT NULL REFERENCES organizations(id),
  map_enc     BLOB NOT NULL,
  key_id      BLOB NOT NULL REFERENCES dek_envelopes(key_id),
  expires_at  TEXT NOT NULL
);
CREATE INDEX token_maps_expiry_idx ON token_maps (org_id, expires_at);

CREATE TABLE budgets (
  id                  BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id              BLOB NOT NULL REFERENCES organizations(id),
  scope               TEXT NOT NULL,
  scope_id            BLOB CHECK (scope_id IS NULL OR length(scope_id) = 16),
  period              TEXT NOT NULL,
  cap_micro_eur       INTEGER NOT NULL CHECK (cap_micro_eur >= 0),
  spent_micro_eur     INTEGER NOT NULL DEFAULT 0,
  reserved_micro_eur  INTEGER NOT NULL DEFAULT 0,
  on_cap              TEXT NOT NULL CHECK (on_cap IN ('stop','ask','degrade')),
  CHECK (spent_micro_eur + reserved_micro_eur >= 0)
);
CREATE INDEX budgets_org_scope_idx ON budgets (org_id, scope, scope_id);

CREATE TABLE budget_reservations (
  id                BLOB PRIMARY KEY CHECK (length(id) = 16),
  budget_id         BLOB NOT NULL REFERENCES budgets(id),
  run_id            BLOB NOT NULL REFERENCES runs(id),
  amount_micro_eur  INTEGER NOT NULL CHECK (amount_micro_eur >= 0),
  state             TEXT NOT NULL CHECK (state IN ('held','settled','released')),
  created_at        TEXT NOT NULL
);
CREATE INDEX budget_res_run_idx ON budget_reservations (budget_id, run_id);

CREATE TABLE erasure_requests (
  id             BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id         BLOB NOT NULL REFERENCES organizations(id),
  subject_id     BLOB NOT NULL CHECK (length(subject_id) = 16),
  requested_by   BLOB NOT NULL CHECK (length(requested_by) = 16),
  state          TEXT NOT NULL CHECK (state IN ('tombstoned','shredded','compacting','done')),
  tombstone_key  TEXT,
  created_at     TEXT NOT NULL,
  completed_at   TEXT
);
CREATE INDEX erasure_org_subject_idx ON erasure_requests (org_id, subject_id);

CREATE TABLE media_artifacts (
  id             BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id         BLOB NOT NULL REFERENCES organizations(id),
  subject_id     BLOB NOT NULL CHECK (length(subject_id) = 16),
  session_id     BLOB REFERENCES sessions(id),
  s3_key         TEXT NOT NULL,
  resource_kind  TEXT NOT NULL DEFAULT 'media',
  created_at     TEXT NOT NULL,
  tombstoned     INTEGER NOT NULL DEFAULT 0 CHECK (tombstoned IN (0,1))
);
CREATE INDEX media_artifacts_ttl_idx ON media_artifacts (org_id, resource_kind, created_at);

ALTER TABLE messages ADD COLUMN tombstoned INTEGER NOT NULL DEFAULT 0 CHECK (tombstoned IN (0,1));
ALTER TABLE sessions ADD COLUMN tombstoned INTEGER NOT NULL DEFAULT 0 CHECK (tombstoned IN (0,1));
