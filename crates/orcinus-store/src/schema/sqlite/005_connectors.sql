CREATE TABLE connector_listings (
  id                BLOB PRIMARY KEY CHECK (length(id) = 16),
  connector_id      TEXT NOT NULL,
  version           TEXT NOT NULL,
  manifest_digest   BLOB NOT NULL CHECK (length(manifest_digest) = 32),
  manifest          TEXT NOT NULL,
  publisher         TEXT NOT NULL,
  signature         BLOB,
  countersignature  BLOB,
  review_status     TEXT NOT NULL CHECK (review_status IN ('unreviewed','in_review','verified','rejected','revoked')),
  visibility        TEXT NOT NULL CHECK (visibility IN ('first_party','public','org')),
  created_at        TEXT NOT NULL,
  UNIQUE (connector_id, version)
);

CREATE TABLE connector_installs (
  id               BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id           BLOB NOT NULL REFERENCES organizations(id),
  listing_id       BLOB NOT NULL REFERENCES connector_listings(id),
  pinned_digest    BLOB NOT NULL CHECK (length(pinned_digest) = 32),
  trust            TEXT NOT NULL CHECK (trust IN ('verified','unverified')),
  state            TEXT NOT NULL CHECK (state IN ('installed','connected','needs_reauth','disabled')),
  oauth_app_ref    TEXT,
  token_secret_id  BLOB REFERENCES secrets(id),
  installed_by     BLOB NOT NULL CHECK (length(installed_by) = 16),
  created_at       TEXT NOT NULL,
  UNIQUE (org_id, listing_id)
);

CREATE TABLE connector_grants (
  id             BLOB PRIMARY KEY CHECK (length(id) = 16),
  org_id         BLOB NOT NULL REFERENCES organizations(id),
  install_id     BLOB NOT NULL REFERENCES connector_installs(id),
  bot_id         BLOB NOT NULL REFERENCES bots(id),
  tools_allowed  TEXT NOT NULL DEFAULT '[]',
  granted_by     BLOB NOT NULL CHECK (length(granted_by) = 16),
  revoked_at     TEXT,
  created_at     TEXT NOT NULL
);
CREATE INDEX connector_grants_lookup_idx ON connector_grants (org_id, install_id, bot_id);

CREATE TABLE connector_tool_risk (
  install_id  BLOB NOT NULL REFERENCES connector_installs(id),
  org_id      BLOB NOT NULL REFERENCES organizations(id),
  tool        TEXT NOT NULL,
  risk_class  TEXT NOT NULL,
  idempotent  INTEGER NOT NULL CHECK (idempotent IN (0,1)),
  PRIMARY KEY (install_id, tool)
);

CREATE TABLE connector_rate_state (
  install_id    BLOB NOT NULL REFERENCES connector_installs(id),
  org_id        BLOB NOT NULL REFERENCES organizations(id),
  tool          TEXT NOT NULL,
  window_start  TEXT NOT NULL,
  calls         INTEGER NOT NULL,
  breaker       TEXT NOT NULL DEFAULT 'closed' CHECK (breaker IN ('closed','open','half_open')),
  PRIMARY KEY (install_id, tool)
);

CREATE TABLE trust_roots (
  id          BLOB PRIMARY KEY CHECK (length(id) = 16),
  name        TEXT NOT NULL,
  public_key  BLOB NOT NULL,
  valid_from  TEXT NOT NULL,
  revoked_at  TEXT
);
