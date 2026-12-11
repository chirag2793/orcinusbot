# 017 Long-running work

Jobs that run for hours, and conversations that run for weeks, need more than a chat turn does. A
job must survive restarts, temporary model outages and a person who walks away. A conversation must
stay within the model's context without losing what was decided. This spec adds both, Linux first:
everything here is portable Rust and SQL. Only the bot computer (013) stays Linux-only, as before.

## Requirements: jobs

- **FR-001**: Undo for file writes MUST survive a server restart. Undo entries MUST be stored outside every bot's workspace, readable only by the server's own user, and kept to the most recent 20 per bot. Handoffs waiting for a slot MUST start after a restart without waiting for their 24-hour hold to expire.
- **FR-002**: A temporary model error (rate limit, overload, 5xx, timeout) that happens before any output MUST be retried up to 3 times. The waits MUST be 2, 4 and 8 seconds, or the provider's `Retry-After` value, capped at 60 seconds. Each retry MUST be shown on the run. Permanent errors (authentication, bad request) MUST NOT be retried.
- **FR-003**: A running job with no recorded step for `UGGLA_STALL_MINUTES` (default 10) MUST be flagged as stalled, with how long it has been quiet. The person MUST be able to restart it from its last checkpoint; completed steps MUST NOT run again.
- **FR-004**: When the person has turned on notifications in Settings, the browser MUST notify them when a job finishes, fails or needs an approval, but only while the tab is in the background. Notifications MUST stay off until turned on.
- **FR-005**: A job waiting on approvals that have all passed their deadline MUST be stopped and marked failed with a plain reason. It MUST NOT keep waiting.
- **FR-006**: Before a job starts, a bot MUST show what a job typically costs and how long it takes, from its last 20 completed jobs. While a job runs, its cost so far MUST be shown. A warning MUST appear once 80% of the budget is spent or reserved.
- **FR-007**: The person MUST be able to pause a job and resume it later. A pause MUST take effect at the job's next step and MUST hold across restarts. Stopping a job MUST clear its pause.
- **FR-008**: A job's results (files written, pages published, links in its reply) MUST be listed together in one place.

## Requirements: conversations

- **FR-009**: Once a conversation passes 60 messages, older messages MUST be summarised, and the summary MUST stand in for them in the model's context. The latest 20 messages MUST stay word for word. The summariser MUST meet the same data-residency and secret-tokenizing rules as a run, and its cost MUST be recorded against that run. The person MUST be able to read and edit the summary.
- **FR-010**: A bot MUST be able to keep short notes for a conversation (at most 4,000 characters) with a read-risk tool, and the person MUST be able to edit them. The notes MUST be marked tainted when a tainted run wrote them.
- **FR-011**: Summary and notes MUST reach the model as clearly marked context messages, never as part of the system prompt.
- **FR-012**: The person MUST be able to branch a conversation, either a full copy or from before a chosen job, without changing the original.
- **FR-013**: The state of a bot's computer MUST be kept between sessions. The existing sealed profile store and persistent workspaces (013) meet this; nothing new is added.
- **FR-014**: The person MUST be able to search their conversations and see a timeline of each conversation's jobs, with state, cost, approvals and pauses.
- **FR-015**: The person MUST be able to hand a conversation over to another bot, which starts a new conversation with the history and notes, and export a conversation as Markdown.
- **FR-016**: Erasing a conversation MUST also erase its summary and notes.

## Success criteria

- **SC-001**: A job that meets a 503 completes after a retry. A job that meets a 401 fails at once.
- **SC-002**: A paused job stops at its next step, is not picked up again while paused, and finishes after it is resumed.
- **SC-003**: In a 70-message conversation, the model receives the summary and the latest messages, not the messages the summary covers.
- **SC-004**: Undo entries written before a restart can still be undone after it.
- **SC-005**: Schema 017 is the same on SQLite and Postgres, and the shared store contract passes on both.

## Known limits

- Summarising is not reserved against a budget in advance. Its cost is recorded after the call.
- A pause takes effect at the next step, not in the middle of a model call or tool call. Once a paused task has stopped, it gives up its slot among the three that can run at once; on resume it starts again if a slot is free, otherwise it waits in the queue.
- Restart works only in the server process that is running the job. After a crash, the existing lease recovery (`recovery_loop`) picks the job up again.
- Search covers the latest 200 conversations per bot and returns at most 50 hits. It does not search tool output or task conversations.
- Notifications use the browser's own API. They need the tab to stay open.
- The Postgres store contract has not yet been run on a developer machine for this change; CI runs it.
