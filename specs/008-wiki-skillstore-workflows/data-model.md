# Data Model: Wiki, Skill Store, Workflows (migration 008)

```sql
CREATE TABLE wiki_spaces (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), bot_id UUID REFERENCES bots(id),  -- NULL = shared org space
  kind TEXT NOT NULL CHECK (kind IN ('bot','org','subject')), subject_id UUID, enabled BOOLEAN NOT NULL DEFAULT false,
  key_id UUID NOT NULL REFERENCES dek_envelopes(key_id), created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CHECK ((kind='subject') = (subject_id IS NOT NULL)));

CREATE TABLE wiki_pages (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), space_id UUID NOT NULL REFERENCES wiki_spaces(id),
  slug TEXT NOT NULL, current_revision UUID, tombstoned BOOLEAN NOT NULL DEFAULT false, UNIQUE (space_id, slug));

CREATE TABLE wiki_revisions (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), page_id UUID NOT NULL REFERENCES wiki_pages(id),
  rev_no INT NOT NULL, content_enc BYTEA NOT NULL, approved_by UUID NOT NULL, proposal_id UUID, created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (page_id, rev_no));  -- immutable (trigger blocks UPDATE/DELETE except by reaper role)

CREATE TABLE wiki_sources (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), space_id UUID NOT NULL REFERENCES wiki_spaces(id),
  origin TEXT NOT NULL, content_digest BYTEA NOT NULL, trust TEXT NOT NULL CHECK (trust IN ('trusted','untrusted')),
  state TEXT NOT NULL CHECK (state IN ('quarantined','released','rejected')), ingested_at TIMESTAMPTZ NOT NULL DEFAULT now());

CREATE TABLE proposals (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), kind TEXT NOT NULL CHECK (kind IN ('wiki_edit','skill_update','teach_skill','trust_rule')),
  target_id UUID NOT NULL, diff_enc BYTEA NOT NULL, evidence JSONB NOT NULL DEFAULT '{}', tainted BOOLEAN NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('open','approved','rejected','superseded')), decided_by UUID, decided_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now());

CREATE TABLE wiki_changelog (  -- app-written, append-only
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), space_id UUID NOT NULL REFERENCES wiki_spaces(id),
  entry TEXT NOT NULL, proposal_id UUID, created_at TIMESTAMPTZ NOT NULL DEFAULT now());

CREATE TABLE skill_listings (
  id UUID PRIMARY KEY, org_id UUID REFERENCES organizations(id), publisher TEXT NOT NULL, skill_version_id UUID NOT NULL REFERENCES skill_versions(id),
  visibility TEXT NOT NULL CHECK (visibility IN ('workspace','public')), digest BYTEA NOT NULL, signature BYTEA NOT NULL, countersignature BYTEA,
  review_status TEXT NOT NULL CHECK (review_status IN ('unreviewed','in_review','verified','rejected','revoked')),
  permissions_declared JSONB NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT now());

CREATE TABLE workflows (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), name TEXT NOT NULL, current_version INT NOT NULL DEFAULT 1,
  compiled_routine_id UUID REFERENCES routines(id), created_by UUID NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT now());
CREATE TABLE workflow_versions (
  workflow_id UUID NOT NULL REFERENCES workflows(id), org_id UUID NOT NULL REFERENCES organizations(id), version INT NOT NULL,
  graph JSONB NOT NULL, schema_version INT NOT NULL, validation JSONB NOT NULL, compiled_ir_digest BYTEA NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(), PRIMARY KEY (workflow_id, version));
```

Notes: wiki content is encrypted under the space's key (org DEK for `bot`/`org` spaces, subject DEK for `subject` spaces) per R3; FTS/vector indexes are rebuilt by the reaper on erasure. Wiki revisions and changelog are append-only. `proposals.kind` is shared with 009 (teach-once, trust rules). `skill_listings.org_id` NULL means public catalog (read-only to app role).
