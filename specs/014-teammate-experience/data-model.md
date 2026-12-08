# Data Model: Teammate Experience

No new relational tables beyond those in 013 (help requests, files) and 003 (approvals). Client state follows the 004 data model: HttpOnly session cookie; preferences (theme, panel auto-open, notification opt-in) in `localStorage`; nothing sensitive in browser storage.

The cross-bot "needs you" list is a query over pending approvals and waiting help requests, not a new table.
