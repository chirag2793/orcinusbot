# 005-connector-framework — Feature Status & Open Items

## Wiring update 2026-12-07

- **Item 1 partly fixed.** The server has connector dispatch, and a bot is offered the tools it has been granted on active installs. No call to a real connector service was made and connecting an account was not exercised. `RmcpConnector` is unused: there is no way yet to add your own MCP server.
- **Items 2 to 6 fixed.** All six tests pass and the CI command is valid. The causes were in the tests: a missing crypto provider, a wrong column name, a wrong visibility value in the corpus, and a doubled `/search` path.
- **Items 7 to 9 open.**
- **Item 7 fixed 2026-12-10.** `tasks.md` is ticked where a test or file shows the work: 25 done, 10 open, each open one with its reason. Items 8 and 9 stay open (T016, T020, T029).

The validation table below describes commit `9b7e685`, before this work. Setup: [docs/running-the-server.md](../../docs/running-the-server.md).

## Validation 2026-12-07 (commit `9b7e685`)

**Partly built; not validated.** Listing, install and connect work, but no connector tool can be called from a running server, and six of its tests fail.

"Ran" means observed by running the code. "Code" means read in the source and not exercised.

| # | Severity | Missing or broken | Evidence |
| --- | --- | --- | --- |
| 1 | Blocker | **No tool call is possible.** The default server leaves `connector_dispatch` unset, and `RmcpConnector` is not used outside its crate (FR-001, FR-002, SC-005). | Code: `GovernanceHandles::new` |
| 2 | High | `connectors_api`: 3 tests panic with "No rustls crypto provider" because the test builds an HTTP client without installing one. See also 002 item 4. | Ran |
| 3 | High | `leak_canaries_005` queries a `ciphertext` column that does not exist, so **the "no tokens outside the vault" check (SC-002) never completes**. | Ran |
| 4 | High | `fuzz_005`: a corpus manifest uses `visibility = "org_private"`; the code accepts `org`. Decide which is correct. | Ran |
| 5 | High | `failure_injection_005`: an expected upstream 503 error is not what is returned. Cause not yet investigated. | Ran |
| 6 | High | The `connector-conformance` CI step is invalid: `cargo test` accepts one test name, and four are passed. The nightly job has the same command. | Ran: `unexpected argument 'egress_005'` |
| 7 | Medium | All 35 tasks in `tasks.md` are unticked, so progress cannot be read from it. | `tasks.md` |
| 8 | Medium | Weekly live-sandbox contract runs (SC-001) are a stub, and install-to-first-call (SC-005) has not been measured. | `nightly.yml` |
| 9 | Low | Spend budgets for `MediaGen` (FR-011) were not verified. | Not verified |
