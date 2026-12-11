-- 018 loops: goals, routine goals, policy suggestion state, rule usage and experiments.
-- One encrypted document per (kind, id) so each loop keeps its own small state without new
-- columns on runs, routines or policy rules.
CREATE TABLE loop_docs (
  org_id     BLOB NOT NULL REFERENCES organizations(id),
  kind       TEXT NOT NULL CHECK (length(kind) BETWEEN 1 AND 40),
  id         BLOB NOT NULL,
  body_enc   BLOB NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (org_id, kind, id)
);
CREATE INDEX loop_docs_kind_updated ON loop_docs (org_id, kind, updated_at);
