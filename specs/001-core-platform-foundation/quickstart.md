# Quickstart: Core Platform Foundation

Prerequisites: git repository initialised (currently missing — required for signed-commit CI), Rust toolchain per `rust-toolchain.toml`, Docker or rootless Podman, Terraform ≥ 1.9, `cargo-deny`, `cargo-audit`.

```bash
# Both editions, independently
cargo build --no-default-features --features edition-hosted -p server-hosted
cargo build --no-default-features --features edition-local  -p server-local
cargo check --workspace

# Edition-cfg lint
scripts/check-no-edition-cfg.sh

# Store contract suite (needs Docker for Postgres testcontainer)
cargo test -p orcinus-store-pg -p orcinus-store-sqlite
cargo test --test contract

# Security tests (egress, listeners, wrong-key, RLS)
cargo test --test security

# Supply chain
cargo deny check && cargo audit

# Infrastructure
cd infra/terraform/envs/dev && terraform init -backend=false && terraform validate
tflint --recursive && checkov -d infra/terraform
```

## Validation scenarios (map to spec)
1. US1: build both editions; seed a vulnerable crate on a branch → CI fails.
2. US2: run contract suite; open SQLite with wrong key → `WrongKey`; query pg without `app.org_id` → 0 rows.
3. US3: append 10k audit rows, verify, mutate one, verify fails at that seq.
4. US4: start a container guest, run `Exec`, scan listeners, curl `169.254.169.254` from guest → denied.
5. US5: run decision-matrix tests.
6. US6: `terraform validate` all envs; inspect plan for bucket Object Lock and RDS `storage_encrypted`.
