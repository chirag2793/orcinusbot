# Testing Requirements Checklist: Core Platform Foundation

**Purpose**: Check that test requirements are complete and unambiguous (Constitution Principle X). **Created**: 2026-12-06 | **Strategy**: [../test-strategy.md](../test-strategy.md)

- [x] CHK001 Does every FR and SC appear in the traceability matrix? [traceability.md]
- [x] CHK002 Are test layers, tools, schedule and pass criteria defined per layer? [test-strategy.md]
- [x] CHK003 Is every untrusted-input parser covered by a fuzz target? [T054]
- [x] CHK004 Are failure modes (network, disk, keychain, guest) listed with expected outcomes? [T059, T060]
- [x] CHK005 Are performance thresholds quantified? [SC-007, T057: ≤20% regression]
- [x] CHK006 Are coverage and mutation thresholds specific? [T070]
- [x] CHK007 Are test environments and data rules (synthetic, no prod data, throwaway account) stated? [test-strategy.md]
- [x] CHK008 Is test-first sequencing stated per phase? [tasks.md: tests precede implementation]
- [ ] CHK009 Is a flaky-test SLA enforced mechanically (not just policy)? [T070 policy; add CI quarantine tooling]
- [ ] CHK010 Are required nightly job owners and failure-notification routes named? [Gap]
- [x] CHK011 Are deferred test tracks listed with their stage? [tasks.md Phase 9, T072–T083]
- [ ] CHK012 Are test-data fixtures for historic schemas versioned and immutable? [T056; verify when first migration beyond 001 exists]
- [x] CHK013 Is the S1 exit test gate unambiguous (3 consecutive clean nights)? [tasks.md]
