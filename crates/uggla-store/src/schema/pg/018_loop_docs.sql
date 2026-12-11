-- 018 loops: goals, routine goals, policy suggestion state, rule usage and experiments.
-- One encrypted document per (kind, id) so each loop keeps its own small state without new
-- columns on runs, routines or policy rules.
CREATE TABLE loop_docs (
  org_id     UUID NOT NULL REFERENCES organizations(id),
  kind       TEXT NOT NULL CHECK (length(kind) BETWEEN 1 AND 40),
  id         UUID NOT NULL,
  body_enc   BYTEA NOT NULL,
  updated_at TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (org_id, kind, id)
);
CREATE INDEX loop_docs_kind_updated ON loop_docs (org_id, kind, updated_at);

ALTER TABLE loop_docs ENABLE ROW LEVEL SECURITY;
ALTER TABLE loop_docs FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON loop_docs
  USING (org_id = nullif(current_setting('app.org_id', true), '')::uuid)
  WITH CHECK (org_id = nullif(current_setting('app.org_id', true), '')::uuid);

GRANT SELECT, INSERT, UPDATE, DELETE ON loop_docs TO uggla_app;
