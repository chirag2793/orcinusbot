# AWS `eu-central-1` Infrastructure Runbook

Addresses Infrastructure Checklist open items (`CHK007`–`CHK010`, `CHK012`).

## 1. RDS TLS 1.3 Parameter Fallback (`CHK007`)

- `infra/terraform/modules/rds/main.tf` configures `rds.force_ssl = 1` and `ssl_min_protocol_version = "TLSv1.3"` (`enforce_server_tls_min_version = true`).
- During the first dev-account `terraform apply` (and RDS Postgres 16 validation), verify RDS accepts `ssl_min_protocol_version = "TLSv1.3"`. If rejected by the RDS parameter family, set `enforce_server_tls_min_version = false`; client-side enforcement in `orcinus-store-pg` (`rustls` TLS 1.3 preflight + `pg_stat_ssl` assertion) plus `rds.force_ssl = 1` and data-tier SG isolation remain mandatory.

## 2. Per-Environment Cost Ceilings (`CHK008`)

- **dev / live-infra throwaway tests**: monthly ceiling USD 150 (auto-destroy ephemeral test stacks after CI/nightly run; single-AZ RDS `db.t4g.medium`).
- **staging**: monthly ceiling USD 400.
- **prod**: monthly ceiling USD 2,500 initial baseline (Multi-AZ RDS + KMS + CloudTrail + WORM S3), guarded by AWS Budgets alerts at 50% / 80% / 100%.

## 3. Break-Glass Operator Access (`CHK009`)

- Normal operations use AWS IAM Identity Center JIT permission sets (`PT1H` session duration, `aws_ssoadmin_permission_set`). No standing IAM users exist (`policy/isolation.rego`).
- If Identity Center is unavailable during a P1 incident, break-glass access uses a hardware-MFA-protected root/break-glass role sealed in offline custody, logged to CloudTrail → WORM `siem-logs` bucket, requiring post-incident review and immediate credential rotation.

## 4. Terraform State Protection (`CHK010`)

- Each environment (`dev`, `staging`, `prod`) uses a dedicated S3 state bucket and DynamoDB lock table inside its own AWS account (`111111111111`, `222222222222`, `333333333333` placeholders), encrypted (`encrypt = true`), versioned, public-access blocked, and restricted to the account's `OrcinusTerraformDeploy` role.

## 5. Tagging, Naming, and Drift Detection (`CHK012`)

- **Naming**: `orcinus-<env>-<resource>` across VPC, KMS aliases, RDS, and S3 buckets.
- **Tagging**: `providers.tf` enforces `default_tags` (`Project = "OrcinusBot"`, `Environment`, `ManagedBy = "Terraform"`).
- **Drift Detection**: Scheduled nightly `terraform plan -detailed-exitcode` against non-prod sandbox accounts alerts `@chirag2793` via `.github/workflows/nightly.yml` if out-of-band console changes occur.
