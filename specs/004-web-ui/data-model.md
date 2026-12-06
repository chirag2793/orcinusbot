# Data Model: Web UI

No new relational tables. The UI consumes entities defined in 002 (bots, sessions, messages, runs, leases, usage), 003 (approvals, secret handles, budgets), 005 (connectors, grants), 006 (routines, receipts) and 007 (policy lock state).

Client-side state only:
- **Session**: HttpOnly cookie (never readable by JS); non-sensitive profile (name, org, role) in memory.
- **Preferences** (theme, density, locale): `localStorage` — non-sensitive only (test asserts no tokens/secrets/PII in storage).
- **Event cursor**: last `event_seq` per subscription, in memory (replay on reconnect).
- **Drafts**: unsent chat input kept in memory; optionally `sessionStorage` (cleared on sign-out); never contains secret values by design.
