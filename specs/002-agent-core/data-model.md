# Data Model: Agent Core (migration 002)

Conventions as 001: Postgres DDL below with RLS identical to 001 (`org_id = nullif(current_setting('app.org_id', true),'')::uuid`, ENABLE+FORCE, grants to `orcinus_app`); SQLite uses the same type mappings, no RLS.

```sql
CREATE TABLE bots (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id),
  name TEXT NOT NULL, owner_subject UUID NOT NULL, config JSONB NOT NULL DEFAULT '{}',
  state TEXT NOT NULL CHECK (state IN ('active','archived','deleting')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(), updated_at TIMESTAMPTZ NOT NULL DEFAULT now());

CREATE TABLE sandboxes (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), bot_id UUID NOT NULL REFERENCES bots(id),
  driver TEXT NOT NULL, state TEXT NOT NULL, host_ref TEXT, created_at TIMESTAMPTZ NOT NULL DEFAULT now());

CREATE TABLE sessions (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), bot_id UUID NOT NULL REFERENCES bots(id),
  subject_id UUID NOT NULL, title TEXT, created_at TIMESTAMPTZ NOT NULL DEFAULT now());

-- content encrypted under the subject DEK from 003; until then under the org interim key (content_key_ref says which)
CREATE TABLE messages (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), session_id UUID NOT NULL REFERENCES sessions(id),
  subject_id UUID NOT NULL, seq BIGINT NOT NULL, role TEXT NOT NULL CHECK (role IN ('user','assistant','tool','system')),
  content_enc BYTEA NOT NULL, content_key_ref TEXT NOT NULL, tainted BOOLEAN NOT NULL DEFAULT false,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(), UNIQUE (session_id, seq));

CREATE TABLE runs (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), session_id UUID NOT NULL REFERENCES sessions(id),
  bot_id UUID NOT NULL REFERENCES bots(id), state TEXT NOT NULL CHECK (state IN
    ('queued','running','paused_lease','needs_attention','completed','failed','cancelled')),
  claimed_by TEXT, claim_expires_at TIMESTAMPTZ, tainted BOOLEAN NOT NULL DEFAULT false,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(), finished_at TIMESTAMPTZ);
CREATE INDEX runs_claim_idx ON runs (state, claim_expires_at);

CREATE TABLE run_steps (
  run_id UUID NOT NULL REFERENCES runs(id), org_id UUID NOT NULL REFERENCES organizations(id), step_no INT NOT NULL,
  kind TEXT NOT NULL, idempotency_key TEXT NOT NULL, idempotent BOOLEAN NOT NULL,
  intent_enc BYTEA NOT NULL, result_enc BYTEA, started_at TIMESTAMPTZ NOT NULL, finished_at TIMESTAMPTZ,
  PRIMARY KEY (run_id, step_no), UNIQUE (run_id, idempotency_key));

CREATE TABLE provider_connections (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), provider TEXT NOT NULL,
  base_url TEXT, key_enc BYTEA, key_ref TEXT NOT NULL, label TEXT, created_at TIMESTAMPTZ NOT NULL DEFAULT now());

CREATE TABLE usage_records (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), run_id UUID REFERENCES runs(id),
  provider TEXT NOT NULL, model TEXT NOT NULL, input_tokens BIGINT, output_tokens BIGINT,
  figure_kind TEXT NOT NULL CHECK (figure_kind IN ('provider_reported','computed','estimated')),
  cost_micro_eur BIGINT, price_table_version TEXT, created_at TIMESTAMPTZ NOT NULL DEFAULT now());

CREATE TABLE control_leases (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), sandbox_id UUID NOT NULL REFERENCES sandboxes(id),
  holder_subject UUID NOT NULL, acquired_at TIMESTAMPTZ NOT NULL, heartbeat_at TIMESTAMPTZ NOT NULL,
  expires_at TIMESTAMPTZ NOT NULL, released_at TIMESTAMPTZ, release_reason TEXT);
CREATE UNIQUE INDEX one_active_lease ON control_leases (sandbox_id) WHERE released_at IS NULL;
```

Notes: `messages`/`run_steps` content is encrypted so subject-DEK shredding (003) makes it unreadable; run claims reuse the 001 claim pattern (`SKIP LOCKED` / transactional). Audit rows for lease and run lifecycle go to the 001 chain. Cascading bot delete is a soft state (`deleting`) handled by the reaper (003).
