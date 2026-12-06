# Data Model: Multi-Tenant Hardening (migration 007, hosted only)

```sql
ALTER TABLE organizations ADD COLUMN trust_class TEXT NOT NULL DEFAULT 'untrusted' CHECK (trust_class IN ('trusted','untrusted'));

CREATE TABLE sandbox_hosts (
  id UUID PRIMARY KEY, az TEXT NOT NULL, isolation TEXT NOT NULL CHECK (isolation IN ('microvm','kata','gvisor','container')),
  pool TEXT NOT NULL, capacity_vms INT NOT NULL, state TEXT NOT NULL CHECK (state IN ('ready','draining','down')),
  image_version TEXT NOT NULL, last_heartbeat TIMESTAMPTZ NOT NULL);

CREATE TABLE sandbox_pools (
  id UUID PRIMARY KEY, org_id UUID REFERENCES organizations(id), name TEXT NOT NULL, min_isolation TEXT NOT NULL,
  dedicated BOOLEAN NOT NULL DEFAULT false, UNIQUE (org_id, name));

ALTER TABLE sandboxes ADD COLUMN host_id UUID REFERENCES sandbox_hosts(id);
ALTER TABLE sandboxes ADD COLUMN pool_id UUID REFERENCES sandbox_pools(id);
ALTER TABLE sandboxes ADD COLUMN isolation TEXT;  -- recorded at admission; immutable

CREATE TABLE sandbox_snapshots (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), sandbox_id UUID NOT NULL REFERENCES sandboxes(id),
  kind TEXT NOT NULL CHECK (kind IN ('hibernate','checkpoint')), object_ref TEXT NOT NULL, key_id UUID NOT NULL REFERENCES dek_envelopes(key_id),
  size_bytes BIGINT NOT NULL, expires_at TIMESTAMPTZ NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT now());

CREATE TABLE quota_policies (
  org_id UUID NOT NULL REFERENCES organizations(id), resource TEXT NOT NULL, soft_limit BIGINT, hard_limit BIGINT NOT NULL,
  PRIMARY KEY (org_id, resource));

CREATE TABLE usage_outbox (
  id UUID PRIMARY KEY, org_id UUID NOT NULL REFERENCES organizations(id), kind TEXT NOT NULL, quantity BIGINT NOT NULL,
  unit TEXT NOT NULL, occurred_at TIMESTAMPTZ NOT NULL, signature BYTEA NOT NULL, delivered_at TIMESTAMPTZ);

CREATE TABLE audit_ship_checkpoints (
  shipper_id TEXT NOT NULL, org_id UUID NOT NULL, last_seq BIGINT NOT NULL, last_object_key TEXT NOT NULL,
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(), PRIMARY KEY (shipper_id, org_id));

CREATE TABLE dr_drill_reports (
  id UUID PRIMARY KEY, environment TEXT NOT NULL, started_at TIMESTAMPTZ NOT NULL, finished_at TIMESTAMPTZ,
  rto_seconds INT, rpo_seconds INT, tombstones_replayed INT, passed BOOLEAN, report_ref TEXT NOT NULL);

CREATE TABLE pentest_findings (
  id UUID PRIMARY KEY, vendor TEXT NOT NULL, severity TEXT NOT NULL CHECK (severity IN ('critical','high','medium','low','info')),
  title TEXT NOT NULL, state TEXT NOT NULL CHECK (state IN ('open','fixed','retest_passed','accepted_risk')),
  owner TEXT, due_at TIMESTAMPTZ, closed_at TIMESTAMPTZ);
```

Notes: `sandbox_hosts`, `dr_drill_reports`, `pentest_findings` are platform-level (no RLS; operator role only). `isolation` on sandboxes is checked by a trigger against `organizations.trust_class` as defence in depth (untrusted ⇒ microvm/kata). Usage outbox delivered at-least-once; consumer dedupes by id. Local edition ignores these tables.
