-- 017 long-running work: what a long conversation carries forward, and runs the user paused.
CREATE TABLE session_notes (
  org_id      UUID NOT NULL REFERENCES organizations(id),
  session_id  UUID NOT NULL,
  kind        TEXT NOT NULL CHECK (kind IN ('summary','notes')),
  body_enc    BYTEA NOT NULL,
  covers_seq  BIGINT NOT NULL DEFAULT 0,
  tainted     BOOLEAN NOT NULL DEFAULT FALSE,
  updated_at  TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (org_id, session_id, kind)
);

CREATE TABLE run_pauses (
  org_id       UUID NOT NULL REFERENCES organizations(id),
  run_id       UUID NOT NULL,
  requested_at TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (org_id, run_id)
);

ALTER TABLE session_notes ENABLE ROW LEVEL SECURITY;
ALTER TABLE session_notes FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON session_notes
  USING (org_id = nullif(current_setting('app.org_id', true), '')::uuid)
  WITH CHECK (org_id = nullif(current_setting('app.org_id', true), '')::uuid);

ALTER TABLE run_pauses ENABLE ROW LEVEL SECURITY;
ALTER TABLE run_pauses FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON run_pauses
  USING (org_id = nullif(current_setting('app.org_id', true), '')::uuid)
  WITH CHECK (org_id = nullif(current_setting('app.org_id', true), '')::uuid);

GRANT SELECT, INSERT, UPDATE, DELETE ON session_notes TO uggla_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON run_pauses TO uggla_app;
