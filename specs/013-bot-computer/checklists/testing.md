# Testing Requirements Checklist: Bot Computer (Browser, Live Screen, Take-Control)

**Purpose**: check that test requirements are complete and unambiguous (Constitution X). **Strategy**: [../test-strategy.md](../test-strategy.md)

- [x] CHK001 Does every FR and SC appear in traceability.md? [traceability.md]
- [x] CHK002 Are test layers, tools, schedule and pass criteria defined? [test-strategy.md]
- [x] CHK003 Is every untrusted-input parser covered by a fuzz target? [Phase Z]
- [x] CHK004 Are failure modes listed with expected outcomes? [Phase Z]
- [x] CHK005 Are performance thresholds quantified? [spec.md success criteria; Phase Z]
- [x] CHK006 Are coverage and mutation thresholds specific? [Phase Z]
- [x] CHK007 Are test environments and data rules stated? [test-strategy.md]
- [x] CHK008 Is test-first sequencing stated per phase? [tasks.md]
- [x] CHK009 Are nightly job owners and failure-notification routes named? [.github/workflows/nightly.yml: @chirag2793, notify-on-failure]
- [x] CHK010 Are flaky-test quarantine mechanics implemented in CI (not just policy)? [.github/workflows/ci.yml + scripts/check-quarantine.sh]
- [x] CHK011 Are deferred test tracks listed? [tasks.md Phase Z footer]
