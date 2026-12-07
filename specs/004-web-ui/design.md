# Design: Orca and ocean

Orcinus is the orca's genus. The palette comes from the animal and its water: near-black back, white eye patch, grey saddle, deep sea and surface foam. Values live in `apps/web/src/tokens/tokens.css`; components use tokens only.

## Palette

| Role | Name | Light | Dark |
| --- | --- | --- | --- |
| Canvas | foam / abyss | `#f7fafb` | `#06121d` |
| Surface | eye patch / deep | `#ffffff` | `#0b1c2b` |
| Text | orca ink | `#0a1826` | `#eef6f9` |
| Accent | ocean / current | `#0a6784` | `#4cc4dc` |
| Sidebar | foam / abyss | `#edf4f7` | `#030c14` |
| Borders and muted | saddle grey | `#c3d3dc` | `#1f3a4f` |

Status colours (success, warning, danger, taint) keep their own hues so they never read as brand colour. High contrast stays black and white.

## Layout

```text
+---------------+------------------------------------------+----------------+
| OrcinusBot    | [bot  model]                 [settings][computer]         |
| New chat      |                                          | computer panel |
| Create bot    |                        (your message)    | (optional)     |
| Search        |  > tool.name  completed                  |                |
| conversations |  Reply as plain text                     |                |
|  ...          |  [approval card when waiting]            |                |
| Chat          |  +------------------------------------+  |                |
| Approvals     |  | composer                   (send)  |  |                |
| Live View     |  +------------------------------------+  |                |
| Routines      |                                          |                |
| Manage >      |                                          |                |
| status, bell  |                                          |                |
+---------------+------------------------------------------+----------------+
```

- Empty chat: "Start a conversation", the composer in the middle, bot cards below.
- Light theme: pale foam sidebar, white conversation. Dark theme: abyss. Orca ink for the send button.
- Timestamps appear on hover and stay readable by screen readers (FR-006).
- Below 48rem the sidebar is closed behind a menu button; the conversation comes first.
- The computer panel sits beside the chat from 70rem, under it otherwise.
- Without a saved preference the theme follows the system setting.

## Not in this redesign

Memory and skills screens (specs 006, 009), voice call UI (007), multi-agent rooms.
