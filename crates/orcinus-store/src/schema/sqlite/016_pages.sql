-- 016 pages: a report or dashboard a bot writes and keeps up to date, readable by the organisation.
CREATE TABLE pages (
  id          BLOB PRIMARY KEY,
  org_id      BLOB NOT NULL REFERENCES organizations(id),
  bot_id      BLOB NOT NULL,
  slug        TEXT NOT NULL,
  title_enc   BLOB NOT NULL,
  content_enc BLOB NOT NULL,
  tainted     INTEGER NOT NULL DEFAULT 0,
  version     INTEGER NOT NULL,
  created_at  TEXT NOT NULL,
  updated_at  TEXT NOT NULL,
  UNIQUE (org_id, bot_id, slug)
);
CREATE INDEX pages_updated_idx ON pages (org_id, updated_at);
