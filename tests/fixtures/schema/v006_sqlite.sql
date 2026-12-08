CREATE TABLE routines (
  id             BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id         BLOB NOT NULL REFERENCES organizations(id),
  bot_id         BLOB NOT NULL REFERENCES bots(id),
  name           TEXT NOT NULL,
  trigger        TEXT NOT NULL,
  tz             TEXT NOT NULL,
  prompt         TEXT NOT NULL,
  skill_ids      TEXT NOT NULL DEFAULT '[]',
  autonomy       TEXT NOT NULL DEFAULT 'supervised' CHECK (autonomy IN ('supervised','autonomous')),
  catchup        TEXT NOT NULL DEFAULT 'run_once' CHECK (catchup IN ('skip','run_once','run_all')),
  catchup_max    INTEGER NOT NULL DEFAULT 1 CHECK (catchup_max >= 1),
  max_concurrent INTEGER NOT NULL DEFAULT 1 CHECK (max_concurrent >= 1),
  retry          TEXT NOT NULL DEFAULT '{"max":3,"backoff_s":[30,120,600]}',
  budget_id      BLOB REFERENCES budgets(id),
  enabled        INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0,1)),
  version        INTEGER NOT NULL DEFAULT 1,
  created_at     TEXT NOT NULL
);
CREATE INDEX routines_org_enabled_idx ON routines (org_id, enabled);

CREATE TABLE routine_fires (
  routine_id       BLOB NOT NULL REFERENCES routines(id),
  org_id           BLOB NOT NULL REFERENCES organizations(id),
  due_at           TEXT NOT NULL,
  run_id           BLOB REFERENCES runs(id) ON DELETE SET NULL,
  state            TEXT NOT NULL CHECK (state IN ('pending','started','skipped','failed')),
  attempt          INTEGER NOT NULL DEFAULT 0,
  claimed_by       TEXT,
  claim_expires_at TEXT,
  next_attempt_at  TEXT,
  PRIMARY KEY (routine_id, due_at)
);
CREATE INDEX routine_fires_claim_idx ON routine_fires (org_id, state, due_at, claim_expires_at);

CREATE TABLE webhook_deliveries (
  routine_id      BLOB NOT NULL REFERENCES routines(id),
  org_id          BLOB NOT NULL REFERENCES organizations(id),
  idempotency_key TEXT NOT NULL,
  received_at     TEXT NOT NULL,
  PRIMARY KEY (routine_id, idempotency_key)
);

CREATE TABLE memories (
  id             BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id         BLOB NOT NULL REFERENCES organizations(id),
  bot_id         BLOB NOT NULL REFERENCES bots(id),
  subject_id     BLOB CHECK (subject_id IS NULL OR length(subject_id) = 16),
  content_enc    BLOB NOT NULL,
  key_id         BLOB NOT NULL REFERENCES dek_envelopes(key_id),
  embedding      BLOB,
  status         TEXT NOT NULL CHECK (status IN ('active','pending','superseded','deleted')),
  source_run     BLOB REFERENCES runs(id) ON DELETE SET NULL,
  tainted_source INTEGER NOT NULL DEFAULT 0 CHECK (tainted_source IN (0,1)),
  version        INTEGER NOT NULL DEFAULT 1,
  created_at     TEXT NOT NULL,
  tombstoned     INTEGER NOT NULL DEFAULT 0 CHECK (tombstoned IN (0,1))
);
CREATE INDEX memories_lookup_idx ON memories (org_id, bot_id, status);
CREATE INDEX memories_subject_idx ON memories (org_id, subject_id);

CREATE TABLE skills (
  id     BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id BLOB NOT NULL REFERENCES organizations(id),
  name   TEXT NOT NULL,
  UNIQUE (org_id, name)
);

CREATE TABLE skill_versions (
  id                   BLOB PRIMARY KEY CHECK (length(id) = 16),
  skill_id             BLOB NOT NULL REFERENCES skills(id),
  org_id               BLOB NOT NULL REFERENCES organizations(id),
  version              INTEGER NOT NULL CHECK (version >= 1),
  digest               BLOB NOT NULL CHECK (length(digest) = 32),
  content_ref          TEXT NOT NULL,
  permissions_declared TEXT NOT NULL DEFAULT '{}',
  created_by           BLOB NOT NULL CHECK (length(created_by) = 16),
  created_at           TEXT NOT NULL,
  UNIQUE (skill_id, version)
);

CREATE TRIGGER skill_versions_no_update BEFORE UPDATE ON skill_versions
BEGIN
  SELECT RAISE(ABORT, 'skill_versions is immutable');
END;

CREATE TRIGGER skill_versions_no_delete BEFORE DELETE ON skill_versions
BEGIN
  SELECT RAISE(ABORT, 'skill_versions is immutable');
END;

CREATE TABLE bot_skill_allow (
  bot_id            BLOB NOT NULL REFERENCES bots(id),
  org_id            BLOB NOT NULL REFERENCES organizations(id),
  skill_id          BLOB NOT NULL REFERENCES skills(id),
  pinned_version_id BLOB NOT NULL REFERENCES skill_versions(id),
  PRIMARY KEY (bot_id, skill_id)
);

CREATE TABLE receipts (
  id           BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id       BLOB NOT NULL REFERENCES organizations(id),
  run_id       BLOB NOT NULL UNIQUE CHECK (length(run_id) = 16),
  entries_hash BLOB NOT NULL CHECK (length(entries_hash) = 32),
  final_hash   BLOB NOT NULL CHECK (length(final_hash) = 32),
  signature    BLOB NOT NULL,
  key_id       TEXT NOT NULL,
  algo         TEXT NOT NULL DEFAULT 'ed25519',
  body         TEXT NOT NULL,
  created_at   TEXT NOT NULL
);

CREATE TRIGGER receipts_no_update BEFORE UPDATE ON receipts
BEGIN
  SELECT RAISE(ABORT, 'receipts is append-only');
END;

CREATE TRIGGER receipts_no_delete BEFORE DELETE ON receipts
BEGIN
  SELECT RAISE(ABORT, 'receipts is append-only');
END;

CREATE TABLE event_subscriptions (
  id           BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id       BLOB NOT NULL REFERENCES organizations(id),
  routine_id   BLOB NOT NULL REFERENCES routines(id),
  connector    TEXT NOT NULL,
  event_kind   TEXT NOT NULL,
  filter       TEXT NOT NULL DEFAULT '{}',
  cursor       TEXT,
  max_per_hour INTEGER NOT NULL DEFAULT 20 CHECK (max_per_hour >= 1),
  enabled      INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0,1))
);

CREATE TABLE event_deliveries (
  subscription_id BLOB NOT NULL REFERENCES event_subscriptions(id),
  org_id          BLOB NOT NULL REFERENCES organizations(id),
  event_id        TEXT NOT NULL,
  run_id          BLOB REFERENCES runs(id) ON DELETE SET NULL,
  state           TEXT NOT NULL CHECK (state IN ('started','batched','dropped')),
  received_at     TEXT NOT NULL,
  PRIMARY KEY (subscription_id, event_id)
);
CREATE INDEX event_deliveries_rate_idx ON event_deliveries (subscription_id, received_at);

-- Shared with 009 and 010.
CREATE TABLE proposals (
  id         BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id     BLOB NOT NULL REFERENCES organizations(id),
  kind       TEXT NOT NULL CHECK (kind IN ('wiki_edit','skill_update','teach_skill','trust_rule')),
  target_id  BLOB NOT NULL CHECK (length(target_id) = 16),
  diff_enc   BLOB NOT NULL,
  evidence   TEXT NOT NULL DEFAULT '{}',
  tainted    INTEGER NOT NULL CHECK (tainted IN (0,1)),
  state      TEXT NOT NULL CHECK (state IN ('open','approved','rejected','superseded')),
  decided_by BLOB CHECK (decided_by IS NULL OR length(decided_by) = 16),
  decided_at TEXT,
  created_at TEXT NOT NULL
);
CREATE INDEX proposals_state_idx ON proposals (org_id, state, kind);

CREATE TABLE teach_recordings (
  id          BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id      BLOB NOT NULL REFERENCES organizations(id),
  bot_id      BLOB NOT NULL REFERENCES bots(id),
  recorded_by BLOB NOT NULL CHECK (length(recorded_by) = 16),
  events_enc  BLOB NOT NULL,
  key_id      BLOB NOT NULL REFERENCES dek_envelopes(key_id),
  proposal_id BLOB REFERENCES proposals(id),
  expires_at  TEXT NOT NULL,
  created_at  TEXT NOT NULL
);
CREATE INDEX teach_recordings_expiry_idx ON teach_recordings (org_id, expires_at);
