# Data Model: Web UI

One relational table: `background_tasks` (US11, added 2026-12-08). Everything else the UI consumes is an entity defined in 002 (bots, sessions, messages, runs, leases, usage), 003 (approvals, secret handles, budgets), 005 (connectors, grants), 006 (routines, receipts) and 007 (policy lock state).

## `background_tasks` (schema version 7, both stores)

| Column | Meaning |
| --- | --- |
| `run_id` (PK) | The run doing the work. State, taint and times come from the run. |
| `org_id` | Tenant; forced row-level security in Postgres. |
| `parent_session_id`, `parent_run_id` | The conversation and reply that asked for the work. |
| `task_session_id` (unique) | The task's own session, hidden from the conversation list. |
| `title_enc` | Title, encrypted like message content. |
| `created_at`, `reported_at` | `reported_at` is set once, by whoever posts the outcome back. |

Erasing a subject deletes the task rows of their conversations. Activity is read from `run_steps` (002); it is not stored twice.

## Client-side state
- **Session**: HttpOnly cookie (never readable by JS); non-sensitive profile (name, org, role) in memory.
- **Preferences** (theme, density, locale): `localStorage` — non-sensitive only (test asserts no tokens/secrets/PII in storage).
- **Event cursor**: last `event_seq` per subscription, in memory (replay on reconnect).
- **Drafts**: unsent chat input kept in memory; optionally `sessionStorage` (cleared on sign-out); never contains secret values by design.
