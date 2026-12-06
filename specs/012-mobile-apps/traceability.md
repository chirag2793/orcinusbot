# Traceability Matrix: Mobile Apps

Read by `scripts/check-traceability.sh` (001 T069 pattern). Every FR/SC must list at least one task and, once written, a concrete test file. Update in the same PR as the test. Rows with "see tasks.md" need their task IDs filled in during planning review.

## Functional requirements

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| FR-001 | Every session MUST be bound to a registered device key; stolen cookie alone MUST NOT work. | T007–T010 | `tests/011/…` (name when written) |
| FR-002 | Push payloads MUST contain only category, approval/run id and a non-sensitive title; zero PII, secret names or | T011, T012 | `tests/011/…` (name when written) |
| FR-003 | Relay MUST not decrypt payloads; metadata retention minimal with TTL; relay hosted in `eu-central-1`. | T018, T019 | `tests/011/…` (name when written) |
| FR-004 | TLS 1.3 minimum; backup SPKI pins with emergency unpin plan and enterprise inspection override; third-party en | T017 | `tests/011/…` (name when written) |
| FR-005 | Device keys hardware-backed where available; software keys flagged. | T009 | `tests/011/…` (name when written) |
| FR-006 | Apps MUST NOT download executable code that changes features (Apple 2.5.2). | T021 | `tests/011/…` (name when written) |
| FR-007 | Offline queue MUST reject expired approvals on sync. | T004, T016 | `tests/011/…` (name when written) |
| FR-008 | Constitution X: device-farm tests, replay/forgery tests on signed requests, push-payload PII audit, relay cryp | T004, T011, T018, T025 | `tests/011/…` (name when written) |

## Success criteria

| Req | Summary | Tasks | Planned test location |
| --- | --- | --- | --- |
| SC-001 | Approve-from-lock-screen works only after biometrics in 100% of tests; forged/replayed requests rejected 100%. | T011, T013 | `tests/011/…` (name when written) |
| SC-002 | Push payload audit finds 0 PII/secrets. | T011, T012 | `tests/011/…` (name when written) |
| SC-003 | Revoke blocks the device ≤ 5 s across API, stream and relay. | T010 | `tests/011/…` (name when written) |
| SC-004 | Self-host pairing and chat via relay with 0 inbound ports opened. | T018–T020 | `tests/011/…` (name when written) |
| SC-005 | TestFlight and Play internal builds pass the pre-review checklist; store approval tracked as launch gate. | T021, T022 | `tests/011/…` (name when written) |

## Added by Phase Z (test hardening)
Tasks T026–T036 apply cross-cutting to all rows: fuzz/property (T026), migrations (T027), performance (T028), failure injection (T029), nightly (T030), cross-platform (T031), leak canaries (T032), supply chain (T033), quality gates (T034), traceability (T035), deferred tracks (T036).
