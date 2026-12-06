# Data Model: Vault, Policy & Approvals (migration 003)

RLS and grants as in 001. 001's `subject_keys`, `provider_zdr_policies`, `retention_policies`, `audit` are reused.

```sql
ALTER TABLE audit ADD COLUMN chain_key_version INT NOT NULL DEFAULT 1;
ALTER TABLE org_audit_keys ADD COLUMN version INT NOT NULL DEFAULT 1;
ALTER TABLE org_audit_keys DROP CONSTRAINT org_audit_keys_pkey, ADD PRIMARY KEY (org_id, version);

CREATE TABLE dek_envelopes (
  key_id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id),
  scope TEXT NOT NULL CHECK (scope IN ('org','subject')), subject_id UUID,
  wrapped_dek BYTEA NOT NULL, kek_ref TEXT NOT NULL, state TEXT NOT NULL CHECK (state IN ('active','shredded')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(), shredded_at TIMESTAMPTZ,
  CHECK ((scope='subject') = (subject_id IS NOT NULL)));

CREATE TABLE secrets (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), handle TEXT NOT NULL,
  kind TEXT NOT NULL, value_enc BYTEA NOT NULL, key_id UUID NOT NULL REFERENCES dek_envelopes(key_id),
  origin_pattern TEXT NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT now(), UNIQUE (org_id, handle));

CREATE TABLE secret_grants (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), secret_id UUID NOT NULL REFERENCES secrets(id),
  bot_id UUID NOT NULL REFERENCES bots(id), granted_by UUID NOT NULL, revoked_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now());

CREATE TABLE policy_rules (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), bot_id UUID,
  tool_glob TEXT NOT NULL, risk_class TEXT NOT NULL, origin_matcher TEXT,
  taint_condition TEXT NOT NULL CHECK (taint_condition IN ('any','tainted','untainted')),
  effect TEXT NOT NULL CHECK (effect IN ('allow','ask','deny')), taint_safe BOOLEAN NOT NULL DEFAULT false,
  scope TEXT NOT NULL CHECK (scope IN ('always','run')), expires_at TIMESTAMPTZ,
  created_by UUID NOT NULL, version INT NOT NULL DEFAULT 1);

CREATE TABLE approvals (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), run_id UUID NOT NULL REFERENCES runs(id),
  step_no INT NOT NULL, request_hash BYTEA NOT NULL CHECK (octet_length(request_hash)=32),
  summary TEXT NOT NULL, risk_class TEXT NOT NULL, origin TEXT, tainted BOOLEAN NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('pending','approved','denied','expired')),
  expires_at TIMESTAMPTZ NOT NULL, decided_by UUID, decided_at TIMESTAMPTZ,
  decision_scope TEXT CHECK (decision_scope IN ('once','run','always')), decision_sig BYTEA,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now());
CREATE INDEX approvals_pending ON approvals (org_id, state, expires_at);

CREATE TABLE token_maps (  -- ephemeral; reaped at run end + 24h
  run_id UUID PRIMARY KEY REFERENCES runs(id), org_id UUID NOT NULL REFERENCES organizations(id),
  map_enc BYTEA NOT NULL, key_id UUID NOT NULL REFERENCES dek_envelopes(key_id), expires_at TIMESTAMPTZ NOT NULL);

CREATE TABLE budgets (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), scope TEXT NOT NULL, scope_id UUID,
  period TEXT NOT NULL, cap_micro_eur BIGINT NOT NULL, spent_micro_eur BIGINT NOT NULL DEFAULT 0,
  reserved_micro_eur BIGINT NOT NULL DEFAULT 0, on_cap TEXT NOT NULL CHECK (on_cap IN ('stop','ask','degrade')),
  CHECK (spent_micro_eur + reserved_micro_eur >= 0));

CREATE TABLE budget_reservations (
  id UUID PRIMARY KEY, budget_id UUID NOT NULL REFERENCES budgets(id), run_id UUID NOT NULL REFERENCES runs(id),
  amount_micro_eur BIGINT NOT NULL, state TEXT NOT NULL CHECK (state IN ('held','settled','released')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now());

CREATE TABLE erasure_requests (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), subject_id UUID NOT NULL,
  requested_by UUID NOT NULL, state TEXT NOT NULL CHECK (state IN ('tombstoned','shredded','compacting','done')),
  tombstone_key TEXT, created_at TIMESTAMPTZ NOT NULL DEFAULT now(), completed_at TIMESTAMPTZ);

ALTER TABLE messages ADD COLUMN tombstoned BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE sessions ADD COLUMN tombstoned BOOLEAN NOT NULL DEFAULT false;
```

Rules: RLS on every table (`org_id`); `secrets.value_enc` never returned by any repo method except `release_for_fill`; `dek_envelopes` rows for shredded keys keep only metadata (`wrapped_dek` zeroed) so references stay valid but undecryptable. Tombstones themselves live in S3 (`shredded-key-tombstones/{key_id}`), not in this DB. SQLite mapping as 001 (no RLS; `dek_envelopes.wrapped_dek` protected by SQLCipher + keychain KEK).
