# Data Model: Desktop (migration 007, local edition mainly)

```sql
CREATE TABLE guest_images (
  id UUID PRIMARY KEY, os TEXT NOT NULL CHECK (os IN ('linux','windows','macos')), version TEXT NOT NULL,
  format TEXT NOT NULL CHECK (format IN ('oci','wsl2_rootfs','kernel_disk')),
  digest BYTEA NOT NULL CHECK (octet_length(digest)=32), signature BYTEA NOT NULL, capabilities JSONB NOT NULL DEFAULT '{}',
  local_path TEXT, verified_at TIMESTAMPTZ, UNIQUE (os, version, format));

CREATE TABLE app_settings (
  org_id UUID NOT NULL REFERENCES organizations(id), key TEXT NOT NULL, value JSONB NOT NULL, PRIMARY KEY (org_id, key));

CREATE TABLE policy_lock_state (
  org_id UUID PRIMARY KEY REFERENCES organizations(id), lock JSONB NOT NULL, signature BYTEA NOT NULL,
  fetched_at TIMESTAMPTZ NOT NULL, valid_until TIMESTAMPTZ NOT NULL);

CREATE TABLE stt_models (
  id TEXT PRIMARY KEY, size_bytes BIGINT NOT NULL, sha256 BYTEA NOT NULL CHECK (octet_length(sha256)=32),
  local_path TEXT, verified_at TIMESTAMPTZ);

CREATE TABLE import_sessions (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), source TEXT NOT NULL CHECK (source IN ('1password','bitwarden')),
  mode TEXT NOT NULL CHECK (mode IN ('reference','copy')), item_count INT NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT now());

CREATE TABLE update_state (
  id INT PRIMARY KEY CHECK (id = 1), channel TEXT NOT NULL CHECK (channel IN ('stable','beta')),
  last_manifest_version TEXT NOT NULL, last_manifest_pub_date TIMESTAMPTZ NOT NULL, previous_bundle_path TEXT);
```

Notes: Hosted edition does not use `update_state`/`stt_models`. `import_sessions` stores counts only — never item names or values. Reference-mode items are `secrets` rows (003) of kind `external_ref` with provider + item id, no value. All tables SQLite-compatible; `policy_lock_state` mirrors the 001 `EnterprisePolicyLock` type.
