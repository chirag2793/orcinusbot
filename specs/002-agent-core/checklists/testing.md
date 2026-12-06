# Testing Requirements Checklist: Agent Core

**Purpose**: check that test requirements are complete and unambiguous (Constitution X). **Strategy**: [../test-strategy.md](../test-strategy.md)

- [x] CHK001 Does every FR and SC appear in traceability.md? [traceability.md]
- [x] CHK002 Are test layers, tools, schedule and pass criteria defined? [test-strategy.md]
- [x] CHK003 Is every untrusted-input parser covered by a fuzz target? [Phase Z T071]
- [x] CHK004 Are failure modes listed with expected outcomes? [Phase Z T074]
- [x] CHK005 Are performance thresholds quantified? [Phase Z T073]
- [x] CHK006 Are coverage and mutation thresholds specific? [Phase Z T079]
- [x] CHK007 Are test environments and data rules stated? [test-strategy.md]
- [x] CHK008 Is test-first sequencing stated per phase? [tasks.md]
- [x] CHK009 Are nightly job owners and failure-notification routes named? [.github/workflows/nightly.yml owner @chirag2793 + nightly-failure/security issue route; test-strategy.md]
- [x] CHK010 Are flaky-test quarantine mechanics implemented in CI (not just policy)? [.config/nextest.toml, .config/quarantine.txt, scripts/check-quarantine.sh, .github/workflows/ci.yml flaky-quarantine + 3-day SLA check]
- [x] CHK011 Are deferred test tracks listed? [tasks.md Phase Z footer]
- [x] CHK012 Are migration fixtures versioned and immutable? [Phase Z T072]
