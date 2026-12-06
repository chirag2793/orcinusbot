# Contract: Sandbox Channel & Egress (`orcinus-sandbox`, `orcinus-guest`)

## Transport
- VM drivers: guest connects to vsock CID 2 port 5252.
- Container driver: host creates `<run>/sbx/<sandbox_id>/chan.sock` (0600, private bind mount); guest connects. The guest never listens on any socket reachable from a network namespace.
- Framing: `u32 BE length ‖ CBOR`; max frame 4 MiB (file transfer chunked); request ids are u64, responses echo id.

## Messages
| Direction | Message | Fields |
| --- | --- | --- |
| G→H | Hello | proto_version, sandbox_id, nonce, mac = HMAC(start_token, sandbox_id‖nonce) |
| H→G | Exec | cmd, args, env (no secrets), cwd, timeout_ms, stdin? |
| G→H | ExecResult | exit_code, stdout, stderr (size-capped), truncated |
| H→G | PutFile / GetFile | path (confined to workspace root), bytes chunk, offset, eof |
| H→G | Screenshot | → png bytes (S1: virtual display stub acceptable) |
| H→G | Health | → uptime, load, disk free |
| G→H | Telemetry | spans[]: name, start, end, attrs (allow-listed keys), ≤ 8 KiB each |

Errors: `ProtocolMismatch`, `Unauthorized`, `Timeout`, `PathEscape`, `TooLarge`, `RateLimited`. Host never retries non-idempotent `Exec` after disconnect.

## Host-boundary telemetry rules
Allow-list attribute keys; drop spans with unknown keys, oversize, future/negative durations, or forged host-only attributes (`tenant.*`, `org_id`); token bucket per sandbox (default 100 spans/s, burst 200); scrub values matching email/phone/token patterns; count and log drops.

## Egress policy
- Guest netns: default-drop; only route is host proxy `addr:port`.
- Proxy: resolves DNS itself (logged: sandbox_id, qname, result class, no response bodies); after resolution and again at `connect()`, denies: 127.0.0.0/8, 10/8, 172.16/12, 192.168/16, 169.254/16 (incl. 169.254.169.254), 100.64/10, 0.0.0.0/8, multicast, ::1, fc00::/7, fe80::/10, IPv4-mapped forms of the above, and the host's own interface addresses.
- Per-bot allowlist (domain suffix → allowed); default for S1: allow public destinations, deny the above. Rate limits: connections/s and bytes/s per sandbox.
- Where the proxy terminates TLS it requires TLS 1.3 to upstream only if upstream supports it; the proxy-to-guest hop is local-only. (Requirement FR-027 TLS clause applies to proxy-originated control traffic and any terminated sessions.)

## Guest hardening (container driver)
Non-root uid, `--cap-drop=ALL`, `no-new-privileges`, seccomp default, read-only rootfs + writable per-bot volume, pids/memory/cpu/disk quotas, no host mounts except the channel dir, no docker socket, no env containing keys.

## Acceptance tests (tests/security)
Listener scan inside guest = 0 non-loopback listeners; inbound connect from host LAN fails; egress to each denied range blocked; DNS rebinding fixture blocked at connect; forged telemetry dropped; exec round-trip works; kill sandboxd mid-Exec → host reports failure, no retry.
