# Implementation Plan: Bot Computer (Browser, Live Screen, Take-Control)

**Branch**: `013-bot-computer` | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md) | **Depends on**: 002, 003, 004
Research, contracts, quickstart, test strategy: §3–§6.

## Summary
Put a browser in the guest image, give it a filtered route to the network, connect the existing snapshot and egress code to the shipped servers, and stream the screen with take-control input.

## What already exists (checked 2026-12-08)
- `crates/orcinus-sandbox/src/cdp.rs`: accessibility tree parsing, element refs, ref validation, origin-checked secret fill. Not driving a browser.
- `crates/orcinus-sandbox/src/egress.rs`: filtering proxy with DNS checks. Containers run with `network_mode: none`, so nothing can reach it.
- `crates/orcinus-sandbox/src/stream.rs`: stream gateway with lease-checked input.
- `crates/orcinus-agent/src/sandbox.rs`: computer lifecycle and terminal tools.
- `infra/docker/guest/Dockerfile`: no browser.

## Technical Context
**Deps**: Chromium in the guest image (record licence and update path before adding), existing DevTools bridge. **Perf**: snapshot ≤ 500 ms p95; first screen ≤ 3 s after a warm start.

## Constitution Check
I Pass (fills only, values never in model context). II Pass (taint, writes ask). III Pass for local single owner; hosted untrusted tenants wait for 008. VII Pass (no frame storage by default). VIII Pass (audit without content). IX: guest image pinned by digest and signed. X Pass.

## Project Structure
```text
infra/docker/guest/            # browser, fonts, non-root profile dir
crates/orcinus-guest/src/      # browser/{launch,devtools,snapshot,input,screencast,files}.rs, proxy_bridge.rs
crates/orcinus-sandbox/src/    # cdp.rs, egress.rs, stream.rs (extend), protocol.rs (new frames)
crates/orcinus-agent/src/      # sandbox.rs (browser tools, help requests), api.rs (stream, files)
apps/web/src/                  # computer panel: screen canvas, take-control (UI polish in 014)
```

## 3. Research Decisions
- **R1 Screen source**: headless Chromium with DevTools screencast, sent over the existing host-guest channel. No X server or VNC. Full desktop streaming is left to 011.
- **R2 Network**: the container keeps `network_mode: none`. A small bridge in the guest listens on loopback and tunnels proxy connections over the host channel to the egress proxy, so there is no second route out.
- **R3 Browser sandbox [spike, first task]**: containers drop all capabilities and set `no-new-privileges`. Confirm Chromium's sandbox works with user namespaces under a narrow seccomp profile. If it cannot, stop and bring options to the owner; do not ship `--no-sandbox`.
- **R4 Classifying clicks**: form submits, non-GET navigations and elements with action-like roles are writes. Unknown is write.
- **R5 Help request**: a run state like the approval wait, with no model calls while waiting.
- **R6 Profile encryption**: profile directory encrypted when the computer is stopped, key from the vault; running state is plaintext inside the guest, stated as a residual risk.

## 4. Contracts
Tools `browser_open`, `browser_snapshot`, `browser_click`, `browser_type`, `browser_back`, `ask_human`; host-guest frames for screen, input, files and proxy tunnel; REST `/v1/bots/{id}/files`; stream messages `screen_frame`, `pointer`, `key`, `scroll`.

## 5. Quickstart
`./scripts/build-guest-image.sh`, then `ORCINUS_SANDBOX=docker cargo run -p server-local` and ask a bot to open a website.

## 6. Test Strategy (delta)
A local test site served inside the test network; egress escape and DNS-rebinding suite; injection pages; lease races; browser crash and restart.

## Risks
Chromium inside a container is a large attack surface and needs regular image updates. Sites may block automated browsers; the answer is to ask the person, not to disguise the bot.

## Complexity Tracking
No new service. The guest proxy bridge is needed to keep the no-network-interface rule.
