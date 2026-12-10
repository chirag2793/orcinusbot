-- 011 extra surfaces: GPU pools/devices, native guest metadata, Local-PC grants,
-- Chrome extension pairings, and policy-locked surface enablement.

CREATE TABLE IF NOT EXISTS sandbox_hosts (
  id             UUID PRIMARY KEY,
  az             TEXT NOT NULL,
  isolation      TEXT NOT NULL CHECK (isolation IN ('microvm','kata','gvisor','container')),
  pool           TEXT NOT NULL,
  capacity_vms   INT NOT NULL,
  state          TEXT NOT NULL CHECK (state IN ('ready','draining','down')),
  image_version  TEXT NOT NULL,
  last_heartbeat TIMESTAMPTZ NOT NULL
);

CREATE TABLE gpu_pools (
  id             UUID PRIMARY KEY,
  org_id         UUID NOT NULL REFERENCES organizations(id),
  name           TEXT NOT NULL UNIQUE,
  isolation_kind TEXT NOT NULL CHECK (isolation_kind IN ('container_nvidia','kata_vfio')),
  gpu_class      TEXT NOT NULL,
  multi_tenant   BOOLEAN NOT NULL DEFAULT false,
  CHECK (multi_tenant = false)
);

CREATE TABLE gpu_devices (
  id      UUID PRIMARY KEY,
  org_id  UUID NOT NULL REFERENCES organizations(id),
  pool_id UUID NOT NULL REFERENCES gpu_pools(id),
  host_id UUID NOT NULL REFERENCES sandbox_hosts(id),
  vendor  TEXT NOT NULL,
  model   TEXT NOT NULL,
  mem_mb  INT NOT NULL CHECK (mem_mb > 0),
  state   TEXT NOT NULL CHECK (state IN ('free','assigned','faulty'))
);

CREATE TABLE sandbox_devices (
  sandbox_id  UUID NOT NULL REFERENCES sandboxes(id),
  org_id      UUID NOT NULL REFERENCES organizations(id),
  device_id   UUID NOT NULL REFERENCES gpu_devices(id),
  assigned_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  released_at TIMESTAMPTZ,
  PRIMARY KEY (sandbox_id, device_id)
);

ALTER TABLE guest_images ADD COLUMN license_note TEXT;
ALTER TABLE guest_images ADD COLUMN requires_hardware TEXT;

CREATE TABLE local_pc_grants (
  id             UUID PRIMARY KEY,
  org_id         UUID NOT NULL REFERENCES organizations(id),
  bot_id         UUID NOT NULL REFERENCES bots(id),
  root_path      TEXT NOT NULL,
  canonical_root TEXT NOT NULL,
  mode           TEXT NOT NULL CHECK (mode IN ('read','read_write')),
  granted_by     UUID NOT NULL,
  revoked_at     TIMESTAMPTZ,
  created_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX local_pc_grants_bot_idx ON local_pc_grants (org_id, bot_id, created_at);

CREATE TABLE extension_pairings (
  id                 UUID PRIMARY KEY,
  org_id             UUID NOT NULL REFERENCES organizations(id),
  bot_id             UUID NOT NULL REFERENCES bots(id),
  extension_id       TEXT NOT NULL,
  browser            TEXT NOT NULL,
  pairing_public_key BYTEA NOT NULL,
  paired_by          UUID NOT NULL,
  paired_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
  last_seen          TIMESTAMPTZ,
  revoked_at         TIMESTAMPTZ
);
CREATE INDEX extension_pairings_bot_idx ON extension_pairings (org_id, bot_id, paired_at);

CREATE TABLE surface_enablement (
  org_id           UUID NOT NULL REFERENCES organizations(id),
  bot_id           UUID NOT NULL,
  surface          TEXT NOT NULL CHECK (surface IN ('local_pc','chrome_ext','windows_guest','macos_guest','guest_gpu')),
  enabled          BOOLEAN NOT NULL DEFAULT false,
  enabled_by       UUID,
  enabled_at       TIMESTAMPTZ,
  locked_by_policy BOOLEAN NOT NULL DEFAULT false,
  PRIMARY KEY (org_id, bot_id, surface)
);

CREATE FUNCTION surface_enablement_lock_guard() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF NEW.enabled AND NEW.locked_by_policy THEN
    RAISE EXCEPTION 'surface % is locked by enterprise policy', NEW.surface
      USING ERRCODE = '23514';
  END IF;
  RETURN NEW;
END
$$;

CREATE TRIGGER surface_enablement_no_locked_enable
  BEFORE INSERT OR UPDATE ON surface_enablement
  FOR EACH ROW EXECUTE FUNCTION surface_enablement_lock_guard();

-- Row-level security on all tenant-scoped 011 tables (fail-closed when app.org_id unset)
DO $$
DECLARE t TEXT;
BEGIN
  FOREACH t IN ARRAY ARRAY[
    'gpu_pools','gpu_devices','sandbox_devices',
    'local_pc_grants','extension_pairings','surface_enablement'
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
  sandbox_hosts, gpu_pools, gpu_devices, sandbox_devices,
  local_pc_grants, extension_pairings, surface_enablement
  TO uggla_app;
