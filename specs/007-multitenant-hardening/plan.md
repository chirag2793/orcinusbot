# Implementation Plan: Multi-Tenant Hardening

**Branch**: `007-multitenant-hardening` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md) | **Depends on**: 001, 003 (and 002 for sandboxes)
Research, contracts, quickstart, test strategy: §3–§6. **This feature is the hard launch gate for untrusted tenants.**

## Summary
Replace dogfood isolation with microVMs, make tenancy boundaries provably tight (RLS suite, pools, no shared volumes), make audit/telemetry durable and tamper-evident (WORM SIEM shipper), add edge protection and quotas/billing hooks, automate DR, and pass an external pentest.

## Technical Context
**Deps**: `firecracker` (binary, REST API over UDS), `jailer`, Kata (optional), `aws-sdk-s3`, `aws-sdk-cloudwatch`, `tokio`, `reqwest`; Terraform modules: `sandbox_fleet` (launch templates, ASG on metal/nested-virt capable instances), `waf`, `siem`. **Perf**: microVM restore-from-snapshot p95 < 1 s; shipper sustained ≥ 5k events/s.

## Constitution Check
I Pass. II Pass. III **This is the principle's implementation** — admission rule is the gate. IV Pass. V Pass (separate fleet account/VPC tier, no standing creds). VI Pass (snapshots encrypted, buffer AES-256). VII Pass (EU cell, SIEM EU). VIII Pass (WORM). IX Pass (image signing, pinned kernels). X Pass (red-team, DR, load).

## Project Structure
```text
crates/orcinus-sandbox/        # drivers/firecracker/{api.rs, jailer.rs, net.rs, storage.rs, snapshot.rs}, drivers/kata.rs, admission.rs
crates/orcinus-audit-ship/     # wal.rs (encrypted), shipper.rs, backpressure.rs, replay.rs
crates/orcinus-quota/          # limits.rs, metering.rs, hooks.rs
bins/sandbox-host-agent/       # runs on fleet hosts (outbound-only to control plane)
infra/terraform/modules/       # sandbox_fleet, waf, siem (extends siem_worm), backup, dr
tests/{rls,redteam,chaos,load}/
docs/pentest/                  # scope.md, rules-of-engagement.md, findings-tracker.md
```

## 3. Research Decisions
- **R1 Admission**: `TenantTrustClass{Trusted, Untrusted}` on org (default Untrusted); `HostIsolation{MicroVm, Kata, Gvisor, Container, Wsl2}`; admission table `Untrusted ⇒ {MicroVm, Kata}` coded as an exhaustive `match` (no wildcard) + property test; unknown ⇒ refuse.
- **R2 Firecracker host**: bare-metal or nested-virt instances; jailer per VM (chroot, cgroups v2, seccomp, uid/gid per VM); TAP device per VM in its own netns; rootfs read-only from signed image + per-bot writable ext4 volume (encrypted with per-tenant key via LUKS/dm-crypt keyed from KMS at attach); no host mounts.
- **R3 Control channel**: guest dials vsock → host-agent → outbound mTLS to control plane (host-agent is the only component with network identity); sandboxd unchanged (001 protocol).
- **R4 Snapshots**: Firecracker snapshot (mem + state) encrypted at rest with per-tenant key; restore only on same tenant pool; snapshot TTL; credentials in memory snapshots are a risk ⇒ vault fills disallowed within N seconds before snapshot and secrets re-fetched after restore (documented).
- **R5 Pools**: pool = (tenant or tenant group, AZ); noisy-neighbour control via cgroup CPU/IO weights and per-host max VMs; no cross-tenant co-scheduling for flagged high-risk orgs (option).
- **R6 Audit shipper**: WAL on encrypted local disk (AES-256-GCM, key from KMS data key refreshed daily); records ordered per org with sequence; at-least-once to S3 Object Lock (key = `org/yyyy/mm/dd/seq-batch`, content-hash dedupe on read); thresholds 70% alert, 95% ⇒ `vault` fills fail closed (signal via shared health flag consumed by 003).
- **R7 WAF/rate limits**: AWS WAF with per-IP and per-org rate rules, managed rule groups, bot control for auth endpoints; org-level token/request limits enforced in app too (defence in depth).
- **R8 Billing/quota hooks**: usage events (CPU-s, GB-h, egress bytes, LLM tokens) emitted via outbox table to a metering topic; idempotent consumer; tamper-resistant by signing events with service key; payment provider integration is out of scope (hook only).
- **R9 Backup/DR**: RDS PITR 35 d + cross-AZ; S3 versioning/replication within EU; monthly automated restore drill (Step Functions or CI job) measuring RTO/RPO, replaying tombstones (003), running smoke tests; report archived to WORM.
- **R10 Pentest**: vendor selection, scope (microVM escape, tenant isolation, crypto, GDPR flows), rules of engagement, retest window; findings gate launch.

## 4. Contracts
`SandboxDriver` (unchanged) + `admission::admit(tenant, driver)->Result<(), Refusal>`; host-agent API (create/start/stop/snapshot/restore, health, drain); shipper `Sink::append(event)->Seq`, health endpoint `/healthz/audit-buffer`; metering event schema v1.

## 5. Quickstart
`terraform -chdir=infra/terraform/envs/dev apply -target=module.sandbox_fleet`; `cargo test --test rls`; `scripts/redteam/run.sh` against dev fleet; `scripts/dr-drill.sh staging`.

## 6. Test Strategy (delta)
Full RLS suite (every relation, view, function, background job, with fuzzed queries); red-team escape/cross-tenant/metadata/DoS tests; chaos (AZ loss, SIEM outage 6 h, KMS throttling, host drain); load tests at target tenant counts; admission property tests; monthly DR drill automation; external pentest with retest.

## Complexity Tracking
New fleet host agent binary and extra Terraform modules are inherent to the launch gate; no simpler alternative satisfies Principle III.
