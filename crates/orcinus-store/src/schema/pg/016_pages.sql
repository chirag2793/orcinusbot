-- 016 pages: a report or dashboard a bot writes and keeps up to date, readable by the organisation.
CREATE TABLE pages (
  id          UUID PRIMARY KEY,
  org_id      UUID NOT NULL REFERENCES organizations(id),
  bot_id      UUID NOT NULL,
  slug        TEXT NOT NULL,
  title_enc   BYTEA NOT NULL,
  content_enc BYTEA NOT NULL,
  tainted     BOOLEAN NOT NULL DEFAULT FALSE,
  version     INTEGER NOT NULL,
  created_at  TIMESTAMPTZ NOT NULL,
  updated_at  TIMESTAMPTZ NOT NULL,
  UNIQUE (org_id, bot_id, slug)
);
CREATE INDEX pages_updated_idx ON pages (org_id, updated_at);

ALTER TABLE pages ENABLE ROW LEVEL SECURITY;
ALTER TABLE pages FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON pages
  USING (org_id = nullif(current_setting('app.org_id', true), '')::uuid)
  WITH CHECK (org_id = nullif(current_setting('app.org_id', true), '')::uuid);

GRANT SELECT, INSERT, UPDATE, DELETE ON pages TO orcinus_app;
