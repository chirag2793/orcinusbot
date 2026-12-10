CREATE TABLE browser_profiles (
  bot_id     BLOB PRIMARY KEY CHECK (length(bot_id) = 16) REFERENCES bots(id),
  org_id     BLOB NOT NULL REFERENCES organizations(id),
  object_ref TEXT NOT NULL,
  key_id     BLOB NOT NULL CHECK (length(key_id) = 16) REFERENCES dek_envelopes(key_id),
  size_bytes INTEGER NOT NULL DEFAULT 0 CHECK (size_bytes >= 0),
  updated_at TEXT NOT NULL
);

CREATE TABLE help_requests (
  id         BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id     BLOB NOT NULL REFERENCES organizations(id),
  run_id     BLOB NOT NULL REFERENCES runs(id),
  reason     TEXT NOT NULL CHECK (reason IN ('sign_in','one_time_code','captcha','other')),
  state      TEXT NOT NULL CHECK (state IN ('waiting','done','declined','expired')),
  created_at TEXT NOT NULL,
  expires_at TEXT NOT NULL
);
CREATE INDEX help_requests_run_idx ON help_requests (org_id, run_id, state);

CREATE TABLE bot_files (
  id         BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id     BLOB NOT NULL REFERENCES organizations(id),
  bot_id     BLOB NOT NULL REFERENCES bots(id),
  run_id     BLOB REFERENCES runs(id),
  name       TEXT NOT NULL,
  size_bytes INTEGER NOT NULL CHECK (size_bytes >= 0),
  digest     BLOB NOT NULL CHECK (length(digest) = 32),
  direction  TEXT NOT NULL CHECK (direction IN ('from_user','from_bot')),
  created_at TEXT NOT NULL
);
CREATE INDEX bot_files_bot_idx ON bot_files (org_id, bot_id, created_at);

CREATE TABLE bot_egress_rules (
  bot_id BLOB NOT NULL CHECK (length(bot_id) = 16) REFERENCES bots(id),
  org_id BLOB NOT NULL REFERENCES organizations(id),
  suffix TEXT NOT NULL,
  effect TEXT NOT NULL CHECK (effect IN ('allow','block')),
  PRIMARY KEY (bot_id, suffix)
);
