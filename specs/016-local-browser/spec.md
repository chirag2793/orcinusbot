# 016 Local browser

A bot can drive a real, visible browser on the user's own computer, with its own profile that the
user signs in to. It exists because a container browser has no sign-ins and meets bot checks that
a person's browser does not. It is built on 013 (the Bot Computer) and keeps the constitution's
rule for local-PC mode: off by default, always asks, instantly revocable.

## Requirements

- **FR-001**: The local browser MUST be off for every bot. It turns on only through an explicit user action, for a limited time (default 60 minutes, at most 480), and ends by itself.
- **FR-002**: The user MUST be able to revoke it at any moment, which MUST close the browser window immediately. Enabling and revoking MUST be audited.
- **FR-003**: Each bot MUST use its own dedicated profile directory, never the user's everyday browser profile. The browser's process sandbox MUST stay on (`--no-sandbox` is forbidden) and its DevTools port MUST listen on loopback only.
- **FR-004**: Only `http` and `https` addresses MAY be opened. Private, loopback, link-local and cloud-metadata destinations MUST never be opened, including `localhost`-style names, names that resolve to such addresses, and URLs whose credentials try to disguise the host.
- **FR-005**: The bot's own site rules (block list, allow list) MUST apply to every navigation.
- **FR-006**: After every navigation and click the page it ended on MUST be checked against FR-004 and FR-005. If it is not allowed the window MUST be closed.
- **FR-007**: Saved secrets MUST NOT be typed into the local browser. The user signs in themselves in its window.
- **FR-008**: Page content MUST reach the model as readable text first and site chrome last, within a bounded size, with a count of what was left out.

## Success criteria

- **SC-001**: A real Chromium, driven through the bot's tool path, opens a public page, reads it, follows a link, refuses every private destination, and stops at once on revoke.
- **SC-002**: The navigation guard refuses every private-destination case in its suite (loopback, private ranges, metadata, `.local`/`.internal` names, DNS that resolves private, credential disguise, non-http schemes).

## Known limits

- It runs on the machine that runs the server, which is the user's own computer in the local edition. It is not offered in the hosted edition.
- Navigation limits are applied by this process, not by the network, so a page that makes the browser fetch a private address from a script is not stopped. Only the page the browser ends up on is checked.
- Secrets are not filled for the bot (FR-007).
- One tab; the window size is fixed.
