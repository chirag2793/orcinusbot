CREATE TABLE connector_listings (
  id                UUID PRIMARY KEY,
  connector_id      TEXT NOT NULL,
  version           TEXT NOT NULL,
  manifest_digest   BYTEA NOT NULL CHECK (octet_length(manifest_digest) = 32),
  manifest          JSONB NOT NULL,
  publisher         TEXT NOT NULL,
  signature         BYTEA,
  countersignature  BYTEA,
  review_status     TEXT NOT NULL CHECK (review_status IN ('unreviewed','in_review','verified','rejected','revoked')),
  visibility        TEXT NOT NULL CHECK (visibility IN ('first_party','public','org')),
  created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (connector_id, version)
);

CREATE TABLE connector_installs (
  id               UUID PRIMARY KEY,
  org_id           UUID NOT NULL REFERENCES organizations(id),
  listing_id       UUID NOT NULL REFERENCES connector_listings(id),
  pinned_digest    BYTEA NOT NULL CHECK (octet_length(pinned_digest) = 32),
  trust            TEXT NOT NULL CHECK (trust IN ('verified','unverified')),
  state            TEXT NOT NULL CHECK (state IN ('installed','connected','needs_reauth','disabled')),
  oauth_app_ref    TEXT,
  token_secret_id  UUID REFERENCES secrets(id),
  installed_by     UUID NOT NULL,
  created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (org_id, listing_id)
);

CREATE TABLE connector_grants (
  id             UUID PRIMARY KEY,
  org_id         UUID NOT NULL REFERENCES organizations(id),
  install_id     UUID NOT NULL REFERENCES connector_installs(id),
  bot_id         UUID NOT NULL REFERENCES bots(id),
  tools_allowed  TEXT[] NOT NULL DEFAULT '{}',
  granted_by     UUID NOT NULL,
  revoked_at     TIMESTAMPTZ,
  created_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX connector_grants_lookup_idx ON connector_grants (org_id, install_id, bot_id);

CREATE TABLE connector_tool_risk (
  install_id  UUID NOT NULL REFERENCES connector_installs(id),
  org_id      UUID NOT NULL REFERENCES organizations(id),
  tool        TEXT NOT NULL,
  risk_class  TEXT NOT NULL,
  idempotent  BOOLEAN NOT NULL,
  PRIMARY KEY (install_id, tool)
);

CREATE TABLE connector_rate_state (
  install_id    UUID NOT NULL REFERENCES connector_installs(id),
  org_id        UUID NOT NULL REFERENCES organizations(id),
  tool          TEXT NOT NULL,
  window_start  TIMESTAMPTZ NOT NULL,
  calls         INT NOT NULL,
  breaker       TEXT NOT NULL DEFAULT 'closed' CHECK (breaker IN ('closed','open','half_open')),
  PRIMARY KEY (install_id, tool)
);

CREATE TABLE trust_roots (
  id          UUID PRIMARY KEY,
  name        TEXT NOT NULL,
  public_key  BYTEA NOT NULL,
  valid_from  TIMESTAMPTZ NOT NULL,
  revoked_at  TIMESTAMPTZ
);

-- Row-level security (fail-closed when app.org_id unset)
DO $$
DECLARE t TEXT;
BEGIN
  FOREACH t IN ARRAY ARRAY[
    'connector_installs','connector_grants','connector_tool_risk','connector_rate_state'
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
  connector_installs, connector_grants, connector_tool_risk, connector_rate_state
  TO orcinus_app;
GRANT SELECT, INSERT, UPDATE ON connector_listings, trust_roots TO orcinus_app;
