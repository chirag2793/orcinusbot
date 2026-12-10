# Design: Night owl

Uggla is Swedish for "owl". The palette comes from the logo: feather-cream surfaces, night-navy ink, a teal focus ring, and moon amber for the owl's eyes only. Base values live in `apps/web/src/tokens/tokens.css`; the polish layer `apps/web/src/tokens/polish.css` loads after it and sets the colours people see. Components use tokens only. The contrast test reads both layers.

## Palette

| Role | Name | Light | Dark |
| --- | --- | --- | --- |
| Canvas | feather / night | `#f9f7f2` | `#0a1521` |
| Surface | paper / deep night | `#ffffff` | `#0e1b2a` |
| Text | night ink / feather | `#0f1c2c` | `#f4f1ea` |
| Accent (primary buttons) | night navy / feather | `#0b2239` | `#f4f1ea` |
| Focus ring | teal | `#0e7c86` | `#2cc9d1` |
| Sidebar | feather cream / midnight | `#f4f1ea` | `#07111b` |
| Borders and muted | parchment / dusk | `#e2ddd2` | `#1b2e44` |

Moon amber (`#f5b63d`, `#ffc857` on dark) appears only in the owl itself: the logo, the peeking owl and, later, the avatars. In the interface amber means warning, so it is never an accent. Status colours (success, warning, danger, taint) keep their own hues so they never read as brand colour. High contrast stays black and white.

## Motion

- Every animation sits behind `prefers-reduced-motion: no-preference`; the global reduced-motion rule stops anything that slips through.
- The owl blinks like the README logo: 60 ms closing, 25 ms closed, 95 ms opening, lids closing around each eye's centre. The sidebar mark blinks, then double-blinks, every 9 s, and tilts its head on hover.
- While there is a draft, an owl springs in from the right edge of the message box, takes a curious double take, blinks every 6 s, and tilts its head and glances at the text while you type. It slips away when the draft is sent or cleared.

## Layout

```text
+---------------+------------------------------------------+----------------+
| Uggla         | [bot  model]                 [settings][computer]         |
| New chat      |                                          | computer panel |
| Search        |                        (your message)    | (optional)     |
| Messages  [+] |  > tool.name  completed                  |                |
| bots          |  Reply as plain text                     |                |
|  ...          |  [approval card when waiting]            |                |
| Chat          |  +------------------------------------+  |                |
| Approvals     |  | composer                   (send)  |  |                |
| Live View     |  +------------------------------------+  |                |
| Routines      |                                          |                |
| Manage >      |                                          |                |
| status, bell  |                                          |                |
+---------------+------------------------------------------+----------------+
```

- Empty chat: "Start a conversation" and the composer in the middle.
- Sidebar: one row per bot with its latest conversation and a delete button; the selected bot lists its other conversations.
- Light theme: feather-cream sidebar, white conversation. Dark theme: night. Night navy for the send button.
- Timestamps appear on hover and stay readable by screen readers (FR-006).
- Below 48rem the sidebar is closed behind a menu button; the conversation comes first.
- The computer panel sits beside the chat from 70rem, under it otherwise.
- Without a saved preference the theme follows the system setting.

## Not in this redesign

Memory and skills screens (specs 006, 009), voice call UI (007), multi-agent rooms.

## Principles (approved 2026-12-07)

- Uggla is a coworker you talk to, watch and stop, not a pipeline you monitor.
- Result first: say what happened before showing counts or percentages.
- Colour carries status. Violet is not reserved for AI.
- Dense in tables and traces, roomy in chat.
- Monospace for IDs, timestamps, cost, origins and receipt hashes.
- Radix primitives with our own styles. Fonts are self-hosted.

## Trust elements

| Element | Must show |
| --- | --- |
| Approval card | Bot, action, site, secret name (never its value); approve once, this run, always, or deny |
| Control banner | Whether the person or the bot is driving the computer |
| Untrusted-content marker | That the run read outside content, and that approvals are stricter because of it |
| Stop | Visible for as long as a run is active |

On a phone, approvals come first.

## Bot avatars

- Twelve owls (snowy, tufts, barn, pygmy, tawny, moon, pine, shroom, nest, acorn, lantern, star) and twelve colours from one sprite, in `apps/web/src/avatars/`. The generator, metadata and standalone SVGs live in `assets/avatars/`.
- A bot stores `config.avatar = { shape, color }`. Bots without one get a look derived from their name. Unknown values are ignored. A bot saved with one of the earlier orca shapes gets the owl in the same position of the set.
- Mood is derived from the run state and never stored: queued is thinking, running is working, waiting for approval is needs-approval, failed or needs attention is error, otherwise idle. Only the open chat's header avatar shows it.
- Eyes and pupils move inside the sprite: idle blinks (single, then double, every 9 s), thinking narrows the eyes and glances up, working scans side to side with a small bob, needs-approval opens the eyes wide with a pulsing amber dot, error half-closes them with a red dot and no blinking.
- Idle owls in lists keep their eyes open; the open chat's header, the bot dialog's preview and the sign-in crew blink. Reduced motion stops every animation.
- Avatars are decorative: the bot's name is always written beside them.
- Light colours (Sand, Amber, Fog) get a thin navy outline and Abyss a light rim, drawn by the sprite, so every avatar reads on light and dark backgrounds.
- The sprite and its types are generated by the avatar pack (`assets/avatars/source/`). Regenerate them; do not edit by hand.
