.PHONY: test-fast test lint traceability check

test-fast:
	./scripts/check-no-edition-cfg.sh
	./scripts/check-traceability.sh
	cargo test -p orcinus-core -p orcinus-store -p orcinus-sandbox -p orcinus-guest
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
	gitleaks detect --source . --no-git -c .gitleaks.toml

traceability:
	./scripts/check-traceability.sh

check:
	./scripts/build-editions.sh
