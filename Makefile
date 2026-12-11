.PHONY: test-fast test lint traceability check secrets hooks

test-fast:
	./scripts/check-no-edition-cfg.sh
	./scripts/check-version.sh
	./scripts/check-traceability.sh
	cargo test -p uggla-core -p uggla-store -p uggla-sandbox -p uggla-guest
	cargo test --test contract sqlite
	cargo test --test supplychain

test:
	./scripts/check-no-edition-cfg.sh
	./scripts/check-traceability.sh
	cargo test --workspace
	./tests/infra/check_isolation.sh

lint:
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets -- -D warnings
	$(MAKE) secrets

traceability:
	./scripts/check-traceability.sh

check:
	./scripts/build-editions.sh

# Mandatory: scans full git history and the working tree; any finding fails.
secrets:
	gitleaks git --redact -c .gitleaks.toml --no-banner .
	gitleaks dir --redact -c .gitleaks.toml --no-banner .

# One-time per clone: enable the mandatory pre-push secret scan.
hooks:
	git config core.hooksPath .githooks
