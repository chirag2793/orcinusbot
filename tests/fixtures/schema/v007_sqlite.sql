CREATE TABLE guest_images (
  id           BLOB PRIMARY KEY CHECK (length(id) = 16),
  os           TEXT NOT NULL CHECK (os IN ('linux','windows','macos')),
  version      TEXT NOT NULL,
  format       TEXT NOT NULL CHECK (format IN ('oci','wsl2_rootfs','kernel_disk')),
  digest       BLOB NOT NULL CHECK (length(digest) = 32),
  signature    BLOB NOT NULL,
  capabilities TEXT NOT NULL DEFAULT '{}',
  local_path   TEXT,
  verified_at  TEXT,
  UNIQUE (os, version, format)
);

CREATE TABLE app_settings (
  org_id BLOB NOT NULL REFERENCES organizations(id),
  key    TEXT NOT NULL,
  value  TEXT NOT NULL,
  PRIMARY KEY (org_id, key)
);

CREATE TABLE policy_lock_state (
  org_id      BLOB PRIMARY KEY REFERENCES organizations(id),
  lock        TEXT NOT NULL,
  signature   BLOB NOT NULL,
  fetched_at  TEXT NOT NULL,
  valid_until TEXT NOT NULL
);

CREATE TABLE stt_models (
  id          TEXT PRIMARY KEY,
  size_bytes  INTEGER NOT NULL CHECK (size_bytes >= 0),
  sha256      BLOB NOT NULL CHECK (length(sha256) = 32),
  local_path  TEXT,
  verified_at TEXT
);

CREATE TABLE import_sessions (
  id         BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id     BLOB NOT NULL REFERENCES organizations(id),
  source     TEXT NOT NULL CHECK (source IN ('1password','bitwarden')),
  mode       TEXT NOT NULL CHECK (mode IN ('reference','copy')),
  item_count INTEGER NOT NULL CHECK (item_count >= 0),
  created_at TEXT NOT NULL
);
CREATE INDEX import_sessions_org_idx ON import_sessions (org_id, created_at);

CREATE TABLE update_state (
  id                     INTEGER PRIMARY KEY CHECK (id = 1),
  channel                TEXT NOT NULL CHECK (channel IN ('stable','beta')),
  last_manifest_version  TEXT NOT NULL,
  last_manifest_pub_date TEXT NOT NULL,
  previous_bundle_path   TEXT
);
