-- 004 background tasks: work a bot does outside the conversation that asked for it.
CREATE TABLE background_tasks (
  run_id            UUID PRIMARY KEY,
  org_id            UUID NOT NULL REFERENCES organizations(id),
  parent_session_id UUID NOT NULL,
  parent_run_id     UUID NOT NULL,
  task_session_id   UUID NOT NULL UNIQUE,
  title_enc         BYTEA NOT NULL,
  created_at        TIMESTAMPTZ NOT NULL,
  reported_at       TIMESTAMPTZ
);
CREATE INDEX background_tasks_parent_idx ON background_tasks (org_id, parent_session_id, created_at);

ALTER TABLE background_tasks ENABLE ROW LEVEL SECURITY;
ALTER TABLE background_tasks FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON background_tasks
  USING (org_id = nullif(current_setting('app.org_id', true), '')::uuid)
  WITH CHECK (org_id = nullif(current_setting('app.org_id', true), '')::uuid);

GRANT SELECT, INSERT, UPDATE, DELETE ON background_tasks TO orcinus_app;
