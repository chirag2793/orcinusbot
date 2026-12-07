# Contributing to OrcinusBot

OrcinusBot is under active development and currently has a single maintainer. Contributions are welcome, but please open an issue to discuss anything larger than a small fix before writing code, so the work fits the specs and the constitution.

## Licence

OrcinusBot is licensed under the [Apache License 2.0](LICENSE). By submitting a contribution you agree that it is licensed under the same terms (Apache-2.0, section 5), and that you have the right to submit it. Do not contribute code you cannot license this way, and do not copy code from GPL, AGPL or other copyleft projects.

The name "OrcinusBot" and the logo are not covered by the licence. Forks must not present themselves as the official project.

## Security issues

Do not open a public issue for a vulnerability. Follow [SECURITY.md](SECURITY.md) and use GitHub's private vulnerability reporting.

## How the project is organised

- [.specify/memory/constitution.md](.specify/memory/constitution.md) holds the binding principles (security, privacy, two editions, testing). A change that conflicts with it needs a documented exception.
- `specs/NNN-feature/` holds each feature's spec, plan, tasks, test strategy and traceability. Features are built in spec order, tests first.
- Domain crates must not use `#[cfg]` on edition features. Only the binaries select an edition.

## Getting set up

1. Install the Rust toolchain pinned in `rust-toolchain.toml`, plus `gitleaks`. `cargo-deny`, `cargo-audit` and `cargo-nextest` are recommended.
2. Enable the git hooks once per clone: `make hooks`.
3. Configure commit signing (SSH or GPG) and add the key to your GitHub account as a signing key.

## Workflow

1. Fork the repo and create a branch from `main`. Do not push to `main`: it is protected and accepts changes only through pull requests with passing checks.
2. Write the tests first, then the code. Every behaviour change needs tests. Security-critical code needs property, fuzz or failure-injection tests where the feature's test strategy calls for them.
3. Run the checks locally before pushing:
   - `cargo fmt --all` and `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo nextest run --workspace` (or `cargo test --workspace`)
   - `make secrets` (full-history and working-tree secret scan)
   - `./scripts/check-traceability.sh`
4. Sign every commit. Unsigned commits are rejected by the branch rules.
5. Use clear, conventional commit messages, for example `fix(ci): ...`, `feat(003): ...`, `docs: ...`, `test: ...`. Explain why, not only what.
6. Open a pull request against `main`. Describe the change, how you verified it, and any gate or risk it affects. Squash merge is the only merge method.

## Rules that are not negotiable

- No secrets, keys, tokens, personal data or real customer data in code, tests, fixtures, logs or commit history. Use canary values for leak tests.
- Do not weaken a CI gate, a coverage or mutation threshold, or a security check to make a build pass. Fix the cause, or propose the change in its own pull request with a justification.
- New dependencies must pass `cargo deny` (licence and advisory policy). Say why the dependency is needed.
- Pin GitHub Actions to a full commit SHA and note the version in a comment.
- Never apply Terraform to staging or production from a pull request. Infrastructure changes are plan-only in review.

## Code of conduct

Be respectful and constructive. Harassment or abuse is not tolerated, and the maintainer may remove contributions or contributors that violate this.
