# Plan: 017 Long-running work

Schema 017 adds two tables. Most of the work happens in `uggla-agent`.

- `session_notes` (org, session, kind `summary` | `notes`): encrypted body, `covers_seq`, tainted flag. Postgres adds row-level security.
- `run_pauses` (org, run): `claim_next` skips paused runs.

Why a table for pauses and not a new run state: the `runs.state` CHECK constraint cannot be altered on SQLite without rebuilding the table. A paused run goes back to `queued`. The pause row keeps it there and records who asked for the pause and when.

- `undo_journal`: one file per write under `workspaces/.undo/<bot>/`, owner-only (`private_fs::restrict_to_owner`, 0600/0700 on Linux), pruned to 20 per bot.
- `agent_loop`:
  - `open_model_stream` peeks at the first delta and retries a temporary error before any output.
  - `check_cancel_or_lease` returns a run to `queued` when it is paused.
- `long_running`:
  - Stall detection.
  - Budget use.
  - Progress.
  - Restart from checkpoint: an abandon token per execution drops the running future; the restart then re-claims the lease and spawns the run again.
  - Forecast, from `uggla_forecast`.
  - Results: outputs and links.
  - Stopping jobs whose approvals ran out of time.
- `session_memory`:
  - Context preamble (summary and notes as marked user-role messages).
  - `update_notes` tool.
  - Summariser, run after a completed run, through the same residency guard and tokenizer as a run.
  - Branch, hand-over, export, search, timeline.
- `api` `recovery_loop`: every tick it recovers leases and stops jobs with expired approvals. Every 30 ticks it starts waiting handoffs.
- API:
  - `POST /v1/runs/{id}/pause`, `POST /v1/runs/{id}/resume`, `POST /v1/runs/{id}/restart`, `GET /v1/runs/{id}/progress`.
  - `GET /v1/bots/{id}/forecast`.
  - `GET /v1/sessions/{id}/memory`, `PUT /v1/sessions/{id}/summary`, `PUT /v1/sessions/{id}/notes`.
  - `POST /v1/sessions/{id}/branch`, `POST /v1/sessions/{id}/handover`.
  - `GET /v1/sessions/{id}/export`, `GET /v1/sessions/{id}/timeline`.
  - `GET /v1/search`.
- Web:
  - Task panel: pause, resume, restart, a stalled notice, cost, and results.
  - A conversation panel opened from the chat header: forecast, summary and notes, timeline with branch points, export, hand-over, search.
  - A Settings switch for notifications.

Linux first: nothing here depends on the platform beyond file permissions, which have a Linux implementation and a Windows one. The new tests run on Linux CI and on the `windows-core` job.
