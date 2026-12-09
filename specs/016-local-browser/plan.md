# Plan: 016 Local browser

The guest's browser runtime (013) already drives Chromium over DevTools and keeps page, frame and
snapshot-version checks. The local browser reuses it on the host with different launch flags: a
visible window, a dedicated profile, no proxy.

- `orcinus-guest` `browser::launch`: `build_local_chromium_args` (no proxy, loopback DevTools, process sandbox on).
- `orcinus-agent` `local_browser`: grants with an expiry, the navigation guard (`check_navigation`), and the tool dispatch.
- `orcinus-agent` `sandbox`: browser tools go to the local browser while the grant is active.
- API: `GET`, `POST`, `DELETE /v1/bots/{id}/local-browser`.
- Web: a "Local browser" control beside the computer, with the consent text and a stop button.

Why a dedicated profile and not the user's own: a bot acting inside a person's everyday profile acts as that person everywhere. A dedicated profile limits it to what the user signs in to for this bot.
