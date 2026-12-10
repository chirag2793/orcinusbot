-- 017 long-running work: what a long conversation carries forward, and runs the user paused.
CREATE TABLE session_notes (
  org_id      BLOB NOT NULL REFERENCES organizations(id),
  session_id  BLOB NOT NULL,
  kind        TEXT NOT NULL CHECK (kind IN ('summary','notes')),
  body_enc    BLOB NOT NULL,
  covers_seq  INTEGER NOT NULL DEFAULT 0,
  tainted     INTEGER NOT NULL DEFAULT 0 CHECK (tainted IN (0,1)),
  updated_at  TEXT NOT NULL,
  PRIMARY KEY (org_id, session_id, kind)
);

CREATE TABLE run_pauses (
  org_id       BLOB NOT NULL REFERENCES organizations(id),
  run_id       BLOB NOT NULL,
  requested_at TEXT NOT NULL,
  PRIMARY KEY (org_id, run_id)
);
