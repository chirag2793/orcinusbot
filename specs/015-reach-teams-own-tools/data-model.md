# Data Model: Reach

Migration number is the next free one when implemented, not the feature number. RLS and grants per 001; SQLite uses the same tables with type mappings. Tokens live only in the vault.

```sql
CREATE TABLE channel_installs (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), kind TEXT NOT NULL CHECK (kind IN ('slack','teams')),
  external_workspace TEXT NOT NULL, secret_ref UUID NOT NULL, state TEXT NOT NULL CHECK (state IN ('active','revoked')),
  UNIQUE (kind, external_workspace));

CREATE TABLE channel_identities (
  install_id UUID NOT NULL REFERENCES channel_installs(id), org_id UUID NOT NULL REFERENCES organizations(id),
  external_user TEXT NOT NULL, user_id UUID NOT NULL, linked_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (install_id, external_user));

CREATE TABLE channel_events (
  install_id UUID NOT NULL REFERENCES channel_installs(id), org_id UUID NOT NULL REFERENCES organizations(id),
  event_id TEXT NOT NULL, received_at TIMESTAMPTZ NOT NULL DEFAULT now(), PRIMARY KEY (install_id, event_id));

CREATE TABLE custom_mcp_servers (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), name TEXT NOT NULL,
  transport TEXT NOT NULL CHECK (transport IN ('http','stdio_sandboxed')), target TEXT NOT NULL, secret_ref UUID,
  verified BOOLEAN NOT NULL DEFAULT false, added_by UUID NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT now());

CREATE TABLE tool_pins (
  server_id UUID NOT NULL REFERENCES custom_mcp_servers(id), org_id UUID NOT NULL REFERENCES organizations(id),
  tool TEXT NOT NULL, digest BYTEA NOT NULL, state TEXT NOT NULL CHECK (state IN ('accepted','changed')),
  PRIMARY KEY (server_id, tool));

CREATE TABLE session_participants (
  session_id UUID NOT NULL REFERENCES sessions(id), org_id UUID NOT NULL REFERENCES organizations(id),
  bot_id UUID NOT NULL REFERENCES bots(id), PRIMARY KEY (session_id, bot_id));

CREATE TABLE bot_shares (
  bot_id UUID NOT NULL REFERENCES bots(id), org_id UUID NOT NULL REFERENCES organizations(id), user_id UUID NOT NULL,
  role TEXT NOT NULL CHECK (role IN ('user','manager')), granted_by UUID NOT NULL, PRIMARY KEY (bot_id, user_id));
```
