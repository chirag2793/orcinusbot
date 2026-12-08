# Data Model: Bot Computer

Migration number is the next free one when implemented, not the feature number: the build order differs from feature numbering. RLS and grants per 001; SQLite uses the same tables with type mappings.

```sql
CREATE TABLE browser_profiles (
  bot_id UUID PRIMARY KEY REFERENCES bots(id), org_id UUID NOT NULL REFERENCES organizations(id),
  object_ref TEXT NOT NULL, key_id UUID NOT NULL REFERENCES dek_envelopes(key_id), size_bytes BIGINT NOT NULL DEFAULT 0,
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now());

CREATE TABLE help_requests (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), run_id UUID NOT NULL REFERENCES runs(id),
  reason TEXT NOT NULL CHECK (reason IN ('sign_in','one_time_code','captcha','other')),
  state TEXT NOT NULL CHECK (state IN ('waiting','done','declined','expired')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(), expires_at TIMESTAMPTZ NOT NULL);

CREATE TABLE bot_files (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), bot_id UUID NOT NULL REFERENCES bots(id),
  run_id UUID REFERENCES runs(id), name TEXT NOT NULL, size_bytes BIGINT NOT NULL, digest BYTEA NOT NULL,
  direction TEXT NOT NULL CHECK (direction IN ('from_user','from_bot')), created_at TIMESTAMPTZ NOT NULL DEFAULT now());

CREATE TABLE bot_egress_rules (
  bot_id UUID NOT NULL REFERENCES bots(id), org_id UUID NOT NULL REFERENCES organizations(id),
  suffix TEXT NOT NULL, effect TEXT NOT NULL CHECK (effect IN ('allow','block')), PRIMARY KEY (bot_id, suffix));
```

Screen frames are not tables: they are streamed and dropped.
