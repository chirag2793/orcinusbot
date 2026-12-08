CREATE TABLE routines (
  id             UUID PRIMARY KEY,
  org_id         UUID NOT NULL REFERENCES organizations(id),
  bot_id         UUID NOT NULL REFERENCES bots(id),
  name           TEXT NOT NULL,
  trigger        JSONB NOT NULL,
  tz             TEXT NOT NULL,
  prompt         TEXT NOT NULL,
  skill_ids      UUID[] NOT NULL DEFAULT '{}',
  autonomy       TEXT NOT NULL DEFAULT 'supervised' CHECK (autonomy IN ('supervised','autonomous')),
  catchup        TEXT NOT NULL DEFAULT 'run_once' CHECK (catchup IN ('skip','run_once','run_all')),
  catchup_max    INT NOT NULL DEFAULT 1 CHECK (catchup_max >= 1),
  max_concurrent INT NOT NULL DEFAULT 1 CHECK (max_concurrent >= 1),
  retry          JSONB NOT NULL DEFAULT '{"max":3,"backoff_s":[30,120,600]}',
  budget_id      UUID REFERENCES budgets(id),
  enabled        BOOLEAN NOT NULL DEFAULT true,
  version        INT NOT NULL DEFAULT 1,
  created_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX routines_org_enabled_idx ON routines (org_id, enabled);

CREATE TABLE routine_fires (
  routine_id       UUID NOT NULL REFERENCES routines(id),
  org_id           UUID NOT NULL REFERENCES organizations(id),
  due_at           TIMESTAMPTZ NOT NULL,
  run_id           UUID REFERENCES runs(id) ON DELETE SET NULL,
  state            TEXT NOT NULL CHECK (state IN ('pending','started','skipped','failed')),
  attempt          INT NOT NULL DEFAULT 0,
  claimed_by       TEXT,
  claim_expires_at TIMESTAMPTZ,
  next_attempt_at  TIMESTAMPTZ,
  PRIMARY KEY (routine_id, due_at)
);
CREATE INDEX routine_fires_claim_idx ON routine_fires (org_id, state, due_at, claim_expires_at);

CREATE TABLE webhook_deliveries (
  routine_id      UUID NOT NULL REFERENCES routines(id),
  org_id          UUID NOT NULL REFERENCES organizations(id),
  idempotency_key TEXT NOT NULL,
  received_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (routine_id, idempotency_key)
);

-- Vectors are stored as packed little-endian IEEE-754 float32 BYTEA for portable execution
-- without requiring optional pgvector binaries; indexed vector tables may mirror it when pgvector is present.
CREATE TABLE memories (
  id             UUID PRIMARY KEY,
  org_id         UUID NOT NULL REFERENCES organizations(id),
  bot_id         UUID NOT NULL REFERENCES bots(id),
  subject_id     UUID,
  content_enc    BYTEA NOT NULL,
  key_id         UUID NOT NULL REFERENCES dek_envelopes(key_id),
  embedding      BYTEA,
  status         TEXT NOT NULL CHECK (status IN ('active','pending','superseded','deleted')),
  source_run     UUID REFERENCES runs(id) ON DELETE SET NULL,
  tainted_source BOOLEAN NOT NULL DEFAULT false,
  version        INT NOT NULL DEFAULT 1,
  created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
  tombstoned     BOOLEAN NOT NULL DEFAULT false
);
CREATE INDEX memories_lookup_idx ON memories (org_id, bot_id, status);
CREATE INDEX memories_subject_idx ON memories (org_id, subject_id);

CREATE TABLE skills (
  id     UUID PRIMARY KEY,
  org_id UUID NOT NULL REFERENCES organizations(id),
  name   TEXT NOT NULL,
  UNIQUE (org_id, name)
);

CREATE TABLE skill_versions (
  id                   UUID PRIMARY KEY,
  skill_id             UUID NOT NULL REFERENCES skills(id),
  org_id               UUID NOT NULL REFERENCES organizations(id),
  version              INT NOT NULL CHECK (version >= 1),
  digest               BYTEA NOT NULL CHECK (octet_length(digest) = 32),
  content_ref          TEXT NOT NULL,
  permissions_declared JSONB NOT NULL DEFAULT '{}',
  created_by           UUID NOT NULL,
  created_at           TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (skill_id, version)
);

CREATE FUNCTION skill_version_immutable() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  RAISE EXCEPTION 'skill_versions is immutable';
END
$$;

CREATE TRIGGER skill_versions_no_update BEFORE UPDATE OR DELETE ON skill_versions
  FOR EACH ROW EXECUTE FUNCTION skill_version_immutable();

CREATE TABLE bot_skill_allow (
  bot_id            UUID NOT NULL REFERENCES bots(id),
  org_id            UUID NOT NULL REFERENCES organizations(id),
  skill_id          UUID NOT NULL REFERENCES skills(id),
  pinned_version_id UUID NOT NULL REFERENCES skill_versions(id),
  PRIMARY KEY (bot_id, skill_id)
);

-- Receipts omit FK ON DELETE RESTRICT against runs(id) so GDPR Art. 17 erasure of subject runs
-- does not contradict immutable zero-PII receipt retention.
CREATE TABLE receipts (
  id           UUID PRIMARY KEY,
  org_id       UUID NOT NULL REFERENCES organizations(id),
  run_id       UUID NOT NULL UNIQUE,
  entries_hash BYTEA NOT NULL CHECK (octet_length(entries_hash) = 32),
  final_hash   BYTEA NOT NULL CHECK (octet_length(final_hash) = 32),
  signature    BYTEA NOT NULL,
  key_id       TEXT NOT NULL,
  algo         TEXT NOT NULL DEFAULT 'ed25519',
  body         JSONB NOT NULL,
  created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE FUNCTION receipt_immutable() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  RAISE EXCEPTION 'receipts is append-only';
END
$$;

CREATE TRIGGER receipts_no_update BEFORE UPDATE OR DELETE ON receipts
  FOR EACH ROW EXECUTE FUNCTION receipt_immutable();

CREATE TRIGGER receipts_no_truncate BEFORE TRUNCATE ON receipts
  FOR EACH STATEMENT EXECUTE FUNCTION receipt_immutable();

CREATE TABLE event_subscriptions (
  id           UUID PRIMARY KEY,
  org_id       UUID NOT NULL REFERENCES organizations(id),
  routine_id   UUID NOT NULL REFERENCES routines(id),
  connector    TEXT NOT NULL,
  event_kind   TEXT NOT NULL,
  filter       JSONB NOT NULL DEFAULT '{}',
  cursor       TEXT,
  max_per_hour INT NOT NULL DEFAULT 20 CHECK (max_per_hour >= 1),
  enabled      BOOLEAN NOT NULL DEFAULT true
);

CREATE TABLE event_deliveries (
  subscription_id UUID NOT NULL REFERENCES event_subscriptions(id),
  org_id          UUID NOT NULL REFERENCES organizations(id),
  event_id        TEXT NOT NULL,
  run_id          UUID REFERENCES runs(id) ON DELETE SET NULL,
  state           TEXT NOT NULL CHECK (state IN ('started','batched','dropped')),
  received_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (subscription_id, event_id)
);
CREATE INDEX event_deliveries_rate_idx ON event_deliveries (subscription_id, received_at);

-- Shared with 009 and 010.
CREATE TABLE proposals (
  id         UUID PRIMARY KEY,
  org_id     UUID NOT NULL REFERENCES organizations(id),
  kind       TEXT NOT NULL CHECK (kind IN ('wiki_edit','skill_update','teach_skill','trust_rule')),
  target_id  UUID NOT NULL,
  diff_enc   BYTEA NOT NULL,
  evidence   JSONB NOT NULL DEFAULT '{}',
  tainted    BOOLEAN NOT NULL,
  state      TEXT NOT NULL CHECK (state IN ('open','approved','rejected','superseded')),
  decided_by UUID,
  decided_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX proposals_state_idx ON proposals (org_id, state, kind);

CREATE TABLE teach_recordings (
  id          UUID PRIMARY KEY,
  org_id      UUID NOT NULL REFERENCES organizations(id),
  bot_id      UUID NOT NULL REFERENCES bots(id),
  recorded_by UUID NOT NULL,
  events_enc  BYTEA NOT NULL,
  key_id      UUID NOT NULL REFERENCES dek_envelopes(key_id),
  proposal_id UUID REFERENCES proposals(id),
  expires_at  TIMESTAMPTZ NOT NULL,
  created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX teach_recordings_expiry_idx ON teach_recordings (org_id, expires_at);

-- Row-level security (fail-closed when app.org_id unset)
DO $$
DECLARE t TEXT;
BEGIN
  FOREACH t IN ARRAY ARRAY[
    'routines','routine_fires','webhook_deliveries','memories',
    'skills','skill_versions','bot_skill_allow','receipts',
    'event_subscriptions','event_deliveries','proposals','teach_recordings'
  ]
  LOOP
    EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
    EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', t);
    EXECUTE format($p$CREATE POLICY tenant_isolation ON %I
      USING (org_id = nullif(current_setting('app.org_id', true), '')::uuid)
      WITH CHECK (org_id = nullif(current_setting('app.org_id', true), '')::uuid)$p$, t);
  END LOOP;
END $$;

GRANT SELECT, INSERT, UPDATE, DELETE ON
  routines, routine_fires, webhook_deliveries, memories,
  skills, bot_skill_allow, event_subscriptions, event_deliveries,
  proposals, teach_recordings
  TO orcinus_app;

GRANT SELECT, INSERT ON skill_versions, receipts TO orcinus_app;
