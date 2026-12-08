# Data Model: Routines, Memory, Skills, Receipts (migration 006)

RLS/grants per 001. SQLite: same tables with type mappings; vectors via `sqlite-vec` virtual tables.

```sql
CREATE TABLE routines (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), bot_id UUID NOT NULL REFERENCES bots(id),
  name TEXT NOT NULL, trigger JSONB NOT NULL, tz TEXT NOT NULL, prompt TEXT NOT NULL, skill_ids UUID[] NOT NULL DEFAULT '{}',
  autonomy TEXT NOT NULL DEFAULT 'supervised' CHECK (autonomy IN ('supervised','autonomous')),
  catchup TEXT NOT NULL DEFAULT 'run_once' CHECK (catchup IN ('skip','run_once','run_all')), catchup_max INT NOT NULL DEFAULT 1,
  max_concurrent INT NOT NULL DEFAULT 1, retry JSONB NOT NULL DEFAULT '{"max":3,"backoff_s":[30,120,600]}',
  budget_id UUID REFERENCES budgets(id), enabled BOOLEAN NOT NULL DEFAULT true, version INT NOT NULL DEFAULT 1,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now());

CREATE TABLE routine_fires (
  routine_id UUID NOT NULL REFERENCES routines(id), org_id UUID NOT NULL REFERENCES organizations(id),
  due_at TIMESTAMPTZ NOT NULL, run_id UUID REFERENCES runs(id), state TEXT NOT NULL CHECK (state IN ('pending','started','skipped','failed')),
  attempt INT NOT NULL DEFAULT 0, PRIMARY KEY (routine_id, due_at));

CREATE TABLE webhook_deliveries (
  routine_id UUID NOT NULL REFERENCES routines(id), org_id UUID NOT NULL REFERENCES organizations(id),
  idempotency_key TEXT NOT NULL, received_at TIMESTAMPTZ NOT NULL DEFAULT now(), PRIMARY KEY (routine_id, idempotency_key));

CREATE TABLE memories (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), bot_id UUID NOT NULL REFERENCES bots(id),
  subject_id UUID, content_enc BYTEA NOT NULL, key_id UUID NOT NULL REFERENCES dek_envelopes(key_id),
  embedding vector(1024), status TEXT NOT NULL CHECK (status IN ('active','pending','superseded','deleted')),
  source_run UUID REFERENCES runs(id), tainted_source BOOLEAN NOT NULL DEFAULT false, version INT NOT NULL DEFAULT 1,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(), tombstoned BOOLEAN NOT NULL DEFAULT false);
CREATE INDEX memories_vec ON memories USING hnsw (embedding vector_cosine_ops);

CREATE TABLE skills (id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), name TEXT NOT NULL, UNIQUE (org_id, name));
CREATE TABLE skill_versions (
  id UUID PRIMARY KEY, skill_id UUID NOT NULL REFERENCES skills(id), org_id UUID NOT NULL REFERENCES organizations(id),
  version INT NOT NULL, digest BYTEA NOT NULL CHECK (octet_length(digest)=32), content_ref TEXT NOT NULL,
  permissions_declared JSONB NOT NULL DEFAULT '{}', created_by UUID NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (skill_id, version));
CREATE TABLE bot_skill_allow (bot_id UUID NOT NULL REFERENCES bots(id), org_id UUID NOT NULL REFERENCES organizations(id),
  skill_id UUID NOT NULL REFERENCES skills(id), pinned_version_id UUID NOT NULL REFERENCES skill_versions(id), PRIMARY KEY (bot_id, skill_id));

CREATE TABLE receipts (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), run_id UUID NOT NULL UNIQUE REFERENCES runs(id),
  entries_hash BYTEA NOT NULL CHECK (octet_length(entries_hash)=32), final_hash BYTEA NOT NULL CHECK (octet_length(final_hash)=32),
  signature BYTEA NOT NULL, key_id TEXT NOT NULL, algo TEXT NOT NULL DEFAULT 'ed25519', body JSONB NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now());

CREATE TABLE event_subscriptions (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), routine_id UUID NOT NULL REFERENCES routines(id),
  connector TEXT NOT NULL, event_kind TEXT NOT NULL, filter JSONB NOT NULL DEFAULT '{}', cursor TEXT,
  max_per_hour INT NOT NULL DEFAULT 20, enabled BOOLEAN NOT NULL DEFAULT true);
CREATE TABLE event_deliveries (
  subscription_id UUID NOT NULL REFERENCES event_subscriptions(id), org_id UUID NOT NULL REFERENCES organizations(id),
  event_id TEXT NOT NULL, run_id UUID REFERENCES runs(id), state TEXT NOT NULL CHECK (state IN ('started','batched','dropped')),
  received_at TIMESTAMPTZ NOT NULL DEFAULT now(), PRIMARY KEY (subscription_id, event_id));

-- Shared with 009 and 010.
CREATE TABLE proposals (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), kind TEXT NOT NULL CHECK (kind IN ('wiki_edit','skill_update','teach_skill','trust_rule')),
  target_id UUID NOT NULL, diff_enc BYTEA NOT NULL, evidence JSONB NOT NULL DEFAULT '{}', tainted BOOLEAN NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('open','approved','rejected','superseded')), decided_by UUID, decided_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now());
CREATE TABLE teach_recordings (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), bot_id UUID NOT NULL REFERENCES bots(id), recorded_by UUID NOT NULL,
  events_enc BYTEA NOT NULL, key_id UUID NOT NULL REFERENCES dek_envelopes(key_id), proposal_id UUID REFERENCES proposals(id),
  expires_at TIMESTAMPTZ NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT now());
```

Notes: `memories.embedding` rebuild/purge on erasure is the 003 reaper's job; `receipts.body` contains hashes and opaque ids only (zero PII); a receipt is immutable (trigger like `audit`). `routine_fires` PK is the exactly-once guard (R1).
