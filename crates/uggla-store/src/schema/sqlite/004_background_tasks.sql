-- 004 background tasks: work a bot does outside the conversation that asked for it.
CREATE TABLE background_tasks (
  run_id            BLOB PRIMARY KEY,
  org_id            BLOB NOT NULL REFERENCES organizations(id),
  parent_session_id BLOB NOT NULL,
  parent_run_id     BLOB NOT NULL,
  task_session_id   BLOB NOT NULL UNIQUE,
  title_enc         BLOB NOT NULL,
  created_at        TEXT NOT NULL,
  reported_at       TEXT
);
CREATE INDEX background_tasks_parent_idx ON background_tasks (org_id, parent_session_id, created_at);
