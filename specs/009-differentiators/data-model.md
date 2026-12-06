# Data Model: Differentiators (migration 009)

```sql
CREATE TABLE checkpoints (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), sandbox_id UUID NOT NULL REFERENCES sandboxes(id),
  run_id UUID REFERENCES runs(id), step_no INT, kind TEXT NOT NULL CHECK (kind IN ('files','files_profile','memory')),
  object_ref TEXT NOT NULL, key_id UUID NOT NULL REFERENCES dek_envelopes(key_id), size_bytes BIGINT NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(), expires_at TIMESTAMPTZ);

ALTER TABLE runs ADD COLUMN mode TEXT NOT NULL DEFAULT 'live' CHECK (mode IN ('live','dry_run'));

CREATE TABLE intents (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), run_id UUID NOT NULL REFERENCES runs(id), step_no INT NOT NULL,
  tool TEXT NOT NULL, risk_class TEXT NOT NULL, args_enc BYTEA NOT NULL, args_hash BYTEA NOT NULL, target TEXT,
  state TEXT NOT NULL CHECK (state IN ('captured','promoted','discarded')), created_at TIMESTAMPTZ NOT NULL DEFAULT now());

CREATE TABLE receipt_anchors (
  receipt_id UUID PRIMARY KEY REFERENCES receipts(id), org_id UUID NOT NULL REFERENCES organizations(id),
  method TEXT NOT NULL CHECK (method IN ('rfc3161','transparency_log')), proof BYTEA, state TEXT NOT NULL CHECK (state IN ('pending','anchored','failed')),
  attempts INT NOT NULL DEFAULT 0, anchored_at TIMESTAMPTZ);

CREATE TABLE contracts (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), caller_bot UUID NOT NULL REFERENCES bots(id),
  callee_bot UUID NOT NULL REFERENCES bots(id), parent_contract UUID REFERENCES contracts(id), depth INT NOT NULL CHECK (depth BETWEEN 0 AND 4),
  scope JSONB NOT NULL, budget_reservation UUID REFERENCES budget_reservations(id), deadline TIMESTAMPTZ NOT NULL,
  secret_grants UUID[] NOT NULL DEFAULT '{}', deliverable_schema JSONB NOT NULL, effective_policy_digest BYTEA NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('proposed','accepted','running','delivered','failed','expired','cancelled')),
  accepted_by UUID, created_at TIMESTAMPTZ NOT NULL DEFAULT now(), CHECK (caller_bot <> callee_bot));

CREATE TABLE mailbox_messages (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), contract_id UUID REFERENCES contracts(id),
  from_bot UUID NOT NULL REFERENCES bots(id), to_bot UUID NOT NULL REFERENCES bots(id), body_enc BYTEA NOT NULL, key_id UUID NOT NULL REFERENCES dek_envelopes(key_id),
  tainted BOOLEAN NOT NULL DEFAULT true, state TEXT NOT NULL CHECK (state IN ('queued','delivered','read')), created_at TIMESTAMPTZ NOT NULL DEFAULT now());

CREATE TABLE teach_recordings (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), bot_id UUID NOT NULL REFERENCES bots(id), recorded_by UUID NOT NULL,
  events_enc BYTEA NOT NULL, key_id UUID NOT NULL REFERENCES dek_envelopes(key_id), proposal_id UUID REFERENCES proposals(id),
  expires_at TIMESTAMPTZ NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT now());

CREATE TABLE trust_suggestions (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), bot_id UUID NOT NULL REFERENCES bots(id),
  action_class TEXT NOT NULL, rule_draft JSONB NOT NULL, evidence JSONB NOT NULL, proposal_id UUID REFERENCES proposals(id),
  state TEXT NOT NULL CHECK (state IN ('open','accepted','dismissed')), created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CHECK (action_class NOT IN ('destructive','send','post','spend','credential_change','new_origin_secret_use')));
```

Notes: the CHECK on `trust_suggestions.action_class` is defence in depth for the code ceiling. Cross-tenant hiring is blocked structurally: contracts/messages carry one `org_id` and FKs force both bots into the same org (add a trigger asserting `bots.org_id` equality). Recordings and checkpoints are subject/org-keyed for erasure and have TTLs reaped by 003.
