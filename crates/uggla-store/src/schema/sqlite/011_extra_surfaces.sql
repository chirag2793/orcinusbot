-- 011 extra surfaces: GPU pools/devices, native guest metadata, Local-PC grants,
-- Chrome extension pairings, and policy-locked surface enablement.

CREATE TABLE IF NOT EXISTS sandbox_hosts (
  id             BLOB PRIMARY KEY CHECK (length(id) = 16),
  az             TEXT NOT NULL,
  isolation      TEXT NOT NULL CHECK (isolation IN ('microvm','kata','gvisor','container')),
  pool           TEXT NOT NULL,
  capacity_vms   INTEGER NOT NULL,
  state          TEXT NOT NULL CHECK (state IN ('ready','draining','down')),
  image_version  TEXT NOT NULL,
  last_heartbeat TEXT NOT NULL
);

CREATE TABLE gpu_pools (
  id             BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id         BLOB NOT NULL REFERENCES organizations(id),
  name           TEXT NOT NULL UNIQUE,
  isolation_kind TEXT NOT NULL CHECK (isolation_kind IN ('container_nvidia','kata_vfio')),
  gpu_class      TEXT NOT NULL,
  multi_tenant   INTEGER NOT NULL DEFAULT 0 CHECK (multi_tenant = 0)
);

CREATE TABLE gpu_devices (
  id      BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id  BLOB NOT NULL REFERENCES organizations(id),
  pool_id BLOB NOT NULL REFERENCES gpu_pools(id),
  host_id BLOB NOT NULL REFERENCES sandbox_hosts(id),
  vendor  TEXT NOT NULL,
  model   TEXT NOT NULL,
  mem_mb  INTEGER NOT NULL CHECK (mem_mb > 0),
  state   TEXT NOT NULL CHECK (state IN ('free','assigned','faulty'))
);

CREATE TABLE sandbox_devices (
  sandbox_id  BLOB NOT NULL REFERENCES sandboxes(id),
  org_id      BLOB NOT NULL REFERENCES organizations(id),
  device_id   BLOB NOT NULL REFERENCES gpu_devices(id),
  assigned_at TEXT NOT NULL,
  released_at TEXT,
  PRIMARY KEY (sandbox_id, device_id)
);

ALTER TABLE guest_images ADD COLUMN license_note TEXT;
ALTER TABLE guest_images ADD COLUMN requires_hardware TEXT;

CREATE TABLE local_pc_grants (
  id             BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id         BLOB NOT NULL REFERENCES organizations(id),
  bot_id         BLOB NOT NULL REFERENCES bots(id),
  root_path      TEXT NOT NULL,
  canonical_root TEXT NOT NULL,
  mode           TEXT NOT NULL CHECK (mode IN ('read','read_write')),
  granted_by     BLOB NOT NULL CHECK (length(granted_by) = 16),
  revoked_at     TEXT,
  created_at     TEXT NOT NULL
);
CREATE INDEX local_pc_grants_bot_idx ON local_pc_grants (org_id, bot_id, created_at);

CREATE TABLE extension_pairings (
  id                 BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id             BLOB NOT NULL REFERENCES organizations(id),
  bot_id             BLOB NOT NULL REFERENCES bots(id),
  extension_id       TEXT NOT NULL,
  browser            TEXT NOT NULL,
  pairing_public_key BLOB NOT NULL,
  paired_by          BLOB NOT NULL CHECK (length(paired_by) = 16),
  paired_at          TEXT NOT NULL,
  last_seen          TEXT,
  revoked_at         TEXT
);
CREATE INDEX extension_pairings_bot_idx ON extension_pairings (org_id, bot_id, paired_at);

CREATE TABLE surface_enablement (
  org_id           BLOB NOT NULL REFERENCES organizations(id),
  bot_id           BLOB NOT NULL CHECK (length(bot_id) = 16),
  surface          TEXT NOT NULL CHECK (surface IN ('local_pc','chrome_ext','windows_guest','macos_guest','guest_gpu')),
  enabled          INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0,1)),
  enabled_by       BLOB,
  enabled_at       TEXT,
  locked_by_policy INTEGER NOT NULL DEFAULT 0 CHECK (locked_by_policy IN (0,1)),
  PRIMARY KEY (org_id, bot_id, surface)
);

CREATE TRIGGER surface_enablement_no_locked_enable_ins
BEFORE INSERT ON surface_enablement
FOR EACH ROW
WHEN NEW.enabled = 1 AND NEW.locked_by_policy = 1
BEGIN
  SELECT RAISE(ABORT, 'surface is locked by enterprise policy');
END;

CREATE TRIGGER surface_enablement_no_locked_enable_upd
BEFORE UPDATE ON surface_enablement
FOR EACH ROW
WHEN NEW.enabled = 1 AND NEW.locked_by_policy = 1
BEGIN
  SELECT RAISE(ABORT, 'surface is locked by enterprise policy');
END;
