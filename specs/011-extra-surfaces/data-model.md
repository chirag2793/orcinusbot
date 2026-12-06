# Data Model: Extra Surfaces (migration 011)

```sql
CREATE TABLE gpu_pools (
  id UUID PRIMARY KEY, name TEXT NOT NULL UNIQUE, isolation_kind TEXT NOT NULL CHECK (isolation_kind IN ('container_nvidia','kata_vfio')),
  gpu_class TEXT NOT NULL, multi_tenant BOOLEAN NOT NULL DEFAULT false, org_id UUID REFERENCES organizations(id),
  CHECK (multi_tenant = false));      -- GPU pools are never multi-tenant

CREATE TABLE gpu_devices (
  id UUID PRIMARY KEY, pool_id UUID NOT NULL REFERENCES gpu_pools(id), host_id UUID NOT NULL REFERENCES sandbox_hosts(id),
  vendor TEXT NOT NULL, model TEXT NOT NULL, mem_mb INT NOT NULL, state TEXT NOT NULL CHECK (state IN ('free','assigned','faulty')));

CREATE TABLE sandbox_devices (
  sandbox_id UUID NOT NULL REFERENCES sandboxes(id), org_id UUID NOT NULL REFERENCES organizations(id),
  device_id UUID NOT NULL REFERENCES gpu_devices(id), assigned_at TIMESTAMPTZ NOT NULL DEFAULT now(), released_at TIMESTAMPTZ,
  PRIMARY KEY (sandbox_id, device_id));

-- guest_images created in 007; extend:
ALTER TABLE guest_images ADD COLUMN license_note TEXT;
ALTER TABLE guest_images ADD COLUMN requires_hardware TEXT;       -- e.g. 'apple_silicon'

CREATE TABLE local_pc_grants (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), bot_id UUID NOT NULL REFERENCES bots(id),
  root_path TEXT NOT NULL, canonical_root TEXT NOT NULL, mode TEXT NOT NULL CHECK (mode IN ('read','read_write')),
  granted_by UUID NOT NULL, revoked_at TIMESTAMPTZ, created_at TIMESTAMPTZ NOT NULL DEFAULT now());

CREATE TABLE extension_pairings (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), bot_id UUID NOT NULL REFERENCES bots(id),
  extension_id TEXT NOT NULL, browser TEXT NOT NULL, pairing_public_key BYTEA NOT NULL, paired_by UUID NOT NULL,
  paired_at TIMESTAMPTZ NOT NULL DEFAULT now(), last_seen TIMESTAMPTZ, revoked_at TIMESTAMPTZ);

CREATE TABLE surface_enablement (
  org_id UUID NOT NULL REFERENCES organizations(id), bot_id UUID, surface TEXT NOT NULL CHECK (surface IN ('local_pc','chrome_ext','windows_guest','macos_guest','guest_gpu')),
  enabled BOOLEAN NOT NULL DEFAULT false, enabled_by UUID, enabled_at TIMESTAMPTZ, locked_by_policy BOOLEAN NOT NULL DEFAULT false,
  PRIMARY KEY (org_id, bot_id, surface));
```

Notes: `enabled` defaults false; any code path setting it true must check the policy lock (trigger prevents `enabled=true` when `locked_by_policy`). `gpu_pools.multi_tenant` CHECK makes multi-tenant GPU pools unrepresentable. Local-PC and extension actions are recorded in the 001 audit chain with opaque ids; paths are hashed (HMAC) not stored.
