# Testing Requirements Checklist: Routines, Memory, Skills & Receipts

**Purpose**: check that test requirements are complete and unambiguous (Constitution X). **Strategy**: [../test-strategy.md](../test-strategy.md)

- [x] CHK001 Does every FR and SC appear in traceability.md? [traceability.md]
- [x] CHK002 Are test layers, tools, schedule and pass criteria defined? [test-strategy.md]
- [x] CHK003 Is every untrusted-input parser covered by a fuzz target? [Phase Z T022]
- [x] CHK004 Are failure modes listed with expected outcomes? [Phase Z T025]
- [x] CHK005 Are performance thresholds quantified? [Phase Z T024]
- [x] CHK006 Are coverage and mutation thresholds specific? [Phase Z T030]
- [x] CHK007 Are test environments and data rules stated? [test-strategy.md]
- [x] CHK008 Is test-first sequencing stated per phase? [tasks.md]
- [X] CHK009 Are nightly job owners and failure-notification routes named? [Assigned in .github/workflows/nightly.yml: @chirag2793 + notify-on-failure issue route]
- [X] CHK010 Are flaky-test quarantine mechanics implemented in CI (not just policy)? [Wired in .github/workflows/ci.yml via .config/quarantine.txt + scripts/check-quarantine.sh]
- [x] CHK011 Are deferred test tracks listed? [tasks.md Phase Z footer]
- [x] CHK012 Are migration fixtures versioned and immutable? [Phase Z T023]
