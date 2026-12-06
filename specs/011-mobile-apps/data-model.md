# Data Model: Mobile (migration 011)

```sql
CREATE TABLE devices (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), owner_subject UUID NOT NULL,
  name TEXT NOT NULL, platform TEXT NOT NULL CHECK (platform IN ('ios','android')), public_key BYTEA NOT NULL,
  key_storage TEXT NOT NULL CHECK (key_storage IN ('secure_enclave','keystore_strongbox','keystore_tee','software')),
  attestation JSONB, push_token_enc BYTEA, push_provider TEXT CHECK (push_provider IN ('apns','fcm')),
  integrity_state TEXT NOT NULL DEFAULT 'unknown' CHECK (integrity_state IN ('ok','compromised','unknown')),
  last_seen TIMESTAMPTZ, created_at TIMESTAMPTZ NOT NULL DEFAULT now(), revoked_at TIMESTAMPTZ, revoked_by UUID);
CREATE INDEX devices_owner ON devices (org_id, owner_subject) WHERE revoked_at IS NULL;

CREATE TABLE pairing_sessions (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), host_id UUID NOT NULL, created_by UUID NOT NULL,
  secret_hash BYTEA NOT NULL CHECK (octet_length(secret_hash)=32), relay_hints JSONB, expires_at TIMESTAMPTZ NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('open','awaiting_confirm','confirmed','expired','cancelled')),
  device_id UUID REFERENCES devices(id), confirmed_by UUID, confirmed_at TIMESTAMPTZ);

CREATE TABLE relay_sessions (
  id UUID PRIMARY KEY, device_id UUID NOT NULL REFERENCES devices(id), host_id UUID NOT NULL, org_id UUID NOT NULL REFERENCES organizations(id),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(), expires_at TIMESTAMPTZ NOT NULL, last_frame_at TIMESTAMPTZ);

CREATE TABLE device_nonces (       -- replay protection, reaped after window
  device_id UUID NOT NULL REFERENCES devices(id), nonce BYTEA NOT NULL, seen_at TIMESTAMPTZ NOT NULL DEFAULT now(), PRIMARY KEY (device_id, nonce));

ALTER TABLE approvals ADD COLUMN app_only BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE approvals ADD COLUMN decided_via_device UUID REFERENCES devices(id);

CREATE TABLE push_outbox (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), device_id UUID NOT NULL REFERENCES devices(id),
  category TEXT NOT NULL CHECK (category IN ('approval','run_done','run_failed','security')), ref_id UUID NOT NULL,
  title_key TEXT NOT NULL, state TEXT NOT NULL CHECK (state IN ('queued','sent','failed')), created_at TIMESTAMPTZ NOT NULL DEFAULT now());
```

Notes: `push_outbox` has no free-text/PII columns by construction (`title_key` is a fixed enum-like key resolved on device). `devices.revoked_at` takes effect immediately in API, stream gateway and relay (all check it). Relay service keeps only `relay_sessions` metadata (TTL ≤ 24 h) in its own store; payloads are never stored. `pairing_sessions.secret_hash` stores a hash, not the secret.
