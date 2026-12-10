CREATE TABLE bots (
  id             BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id         BLOB NOT NULL REFERENCES organizations(id),
  name           TEXT NOT NULL,
  owner_subject  BLOB NOT NULL CHECK (length(owner_subject) = 16),
  config         TEXT NOT NULL DEFAULT '{}',
  state          TEXT NOT NULL CHECK (state IN ('active','archived','deleting')),
  created_at     TEXT NOT NULL,
  updated_at     TEXT NOT NULL
);

CREATE TABLE sandboxes (
  id          BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id      BLOB NOT NULL REFERENCES organizations(id),
  bot_id      BLOB NOT NULL REFERENCES bots(id),
  driver      TEXT NOT NULL,
  state       TEXT NOT NULL,
  host_ref    TEXT,
  created_at  TEXT NOT NULL
);

CREATE TABLE sessions (
  id          BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id      BLOB NOT NULL REFERENCES organizations(id),
  bot_id      BLOB NOT NULL REFERENCES bots(id),
  subject_id  BLOB NOT NULL CHECK (length(subject_id) = 16),
  title       TEXT,
  created_at  TEXT NOT NULL
);

CREATE TABLE messages (
  id               BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id           BLOB NOT NULL REFERENCES organizations(id),
  session_id       BLOB NOT NULL REFERENCES sessions(id),
  subject_id       BLOB NOT NULL CHECK (length(subject_id) = 16),
  seq              INTEGER NOT NULL CHECK (seq >= 1),
  role             TEXT NOT NULL CHECK (role IN ('user','assistant','tool','system')),
  content_enc      BLOB NOT NULL,
  content_key_ref  TEXT NOT NULL,
  tainted          INTEGER NOT NULL DEFAULT 0 CHECK (tainted IN (0,1)),
  created_at       TEXT NOT NULL,
  UNIQUE (session_id, seq)
);

CREATE TABLE runs (
  id                BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id            BLOB NOT NULL REFERENCES organizations(id),
  session_id        BLOB NOT NULL REFERENCES sessions(id),
  bot_id            BLOB NOT NULL REFERENCES bots(id),
  state             TEXT NOT NULL CHECK (state IN
    ('queued','running','paused_lease','needs_attention','completed','failed','cancelled')),
  claimed_by        TEXT,
  claim_expires_at  TEXT,
  tainted           INTEGER NOT NULL DEFAULT 0 CHECK (tainted IN (0,1)),
  created_at        TEXT NOT NULL,
  finished_at       TEXT
);
CREATE INDEX runs_claim_idx ON runs (state, claim_expires_at);

CREATE TABLE run_steps (
  run_id           BLOB NOT NULL REFERENCES runs(id),
  org_id           BLOB NOT NULL REFERENCES organizations(id),
  step_no          INTEGER NOT NULL CHECK (step_no >= 1),
  kind             TEXT NOT NULL,
  idempotency_key  TEXT NOT NULL,
  idempotent       INTEGER NOT NULL CHECK (idempotent IN (0,1)),
  intent_enc       BLOB NOT NULL,
  result_enc       BLOB,
  started_at       TEXT NOT NULL,
  finished_at      TEXT,
  PRIMARY KEY (run_id, step_no),
  UNIQUE (run_id, idempotency_key)
);

CREATE TABLE provider_connections (
  id          BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id      BLOB NOT NULL REFERENCES organizations(id),
  provider    TEXT NOT NULL,
  base_url    TEXT,
  key_enc     BLOB,
  key_ref     TEXT NOT NULL,
  label       TEXT,
  created_at  TEXT NOT NULL
);

CREATE TABLE usage_records (
  id                   BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id               BLOB NOT NULL REFERENCES organizations(id),
  run_id               BLOB REFERENCES runs(id),
  provider             TEXT NOT NULL,
  model                TEXT NOT NULL,
  input_tokens         INTEGER,
  output_tokens        INTEGER,
  figure_kind          TEXT NOT NULL CHECK (figure_kind IN ('provider_reported','computed','estimated')),
  cost_micro_eur       INTEGER,
  price_table_version  TEXT,
  created_at           TEXT NOT NULL
);

CREATE TABLE control_leases (
  id              BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id          BLOB NOT NULL REFERENCES organizations(id),
  sandbox_id      BLOB NOT NULL REFERENCES sandboxes(id),
  holder_subject  BLOB NOT NULL CHECK (length(holder_subject) = 16),
  acquired_at     TEXT NOT NULL,
  heartbeat_at    TEXT NOT NULL,
  expires_at      TEXT NOT NULL,
  released_at     TEXT,
  release_reason  TEXT
);
CREATE UNIQUE INDEX one_active_lease ON control_leases (sandbox_id) WHERE released_at IS NULL;
