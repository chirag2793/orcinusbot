# Threat Model: Desktop App, Installers & Voice (`007-desktop-installers-voice`)

**Scope**: Builds on [001 Threat Model](../threat-model.md), [002 Threat Model](002-agent-core.md), [003 Threat Model](003-vault-policy-approvals.md), [004 Threat Model](004-web-ui.md), [005 Threat Model](005-connector-framework.md), and [006 Threat Model](006-routines-memory-skills.md). Covers the Tauri 2 desktop shell (`apps/desktop/src-tauri/`), local UDS / Named Pipe / tokenized loopback IPC, signed updater & rollback, independently versioned guest image verification, per-OS isolation drivers (`VzDriver`, `Wsl2Driver`, `HyperVDriver`, `WhpxQemuDriver`), offline voice dictation (`orcinus-stt`), password-manager CLI importer (`orcinus-import`), pre-LLM redactor & local model switcher (`orcinus-redactor`), and `EnterprisePolicyLock` enforcement.

## 1. Trust Boundaries & Data Flows

1. **WebView UI <-> Embedded Local Runtime IPC (`apps/desktop/src-tauri/src/ipc.rs`)**:
   - Unix (Linux/macOS): binds a per-user Unix Domain Socket (`0600` file permissions inside user data dir).
   - Windows: binds a user-SID-restricted Named Pipe (`\\\\.\\pipe\\orcinus-<uid>-ipc`).
   - Loopback fallback (when OS sockets unavailable): binds `127.0.0.1` ONLY with a cryptographically random per-launch bearer token and strict `Origin`/`Host` header equality validation (`FR-001`).
   - Tauri IPC commands never expose raw vault secrets, DEKs, or OAuth tokens.
2. **Release CI & CDN <-> Desktop Updater / Guest Image Downloader**:
   - Installers (`.exe`, `.dmg`, `.deb`, `.tar.gz`) require platform code signing (Authenticode via cloud HSM / Azure Trusted Signing on Windows, Developer ID + `notarytool` + stapling on macOS, detached GPG/Ed25519 + signed checksums on Linux); `release.yml` blocks unsigned artifacts from the `stable` channel (`FR-002`).
   - Updater manifests carry Ed25519 signatures, explicit channel (`stable`/`beta`), strictly monotonic semantic `version`, and monotonic `pub_date`; client persists `update_state` to reject downgrades and manifest replays (`FR-003`), retaining the previous bundle path for automatic rollback on failed startup health checks.
   - Guest image catalogs (`oci`, `wsl2_rootfs`, `kernel_disk`) are signed and hash-pinned (`sha256` 32-byte digest) independently of app releases; corrupted or untrusted images fail closed, and offline side-load verifies signature + digest identically (`FR-004`).
3. **Host OS <-> Bundled Linux Guest Drivers (`crates/orcinus-sandbox/src/drivers/`)**:
   - macOS uses `VzDriver` (`Virtualization.framework` Swift helper signed with `com.apple.security.virtualization`) speaking the host-agent protocol with zero host filesystem automounts or inbound listening ports (`FR-005`).
   - Windows uses a dedicated hardened WSL2 distro (`wsl.conf`: `automount.enabled = false`, `interop.enabled = false`, `systemd` disabled) honestly labeled in UI/metadata as weaker OS-shared kernel isolation than VM drivers, with `HyperVDriver` / `WhpxQemuDriver` optional upgrades.
   - Existing Docker Desktop / OrbStack / Colima are detected only (`detect_docker.rs`), never bundled.
4. **Microphone Audio & Models <-> `orcinus-stt` (`crates/orcinus-stt/`)**:
   - PCM audio samples live strictly in `ZeroizeOnDrop` memory buffers (`capture.rs`) and are NEVER persisted to disk (`US4`).
   - `whisper-rs` model files are verified by pinned SHA-256 hash (`stt_models`) prior to loading (`FR-006`).
   - Cloud STT is off by default, requires visible UI indicator, and is forcibly blocked when `EnterprisePolicyLock.disable_cloud_stt == true`.
   - Dictation writes transcripts only into the draft composer (`TranscriptReady` UI event), NEVER auto-sending.
5. **External CLIs (`op` / `bw`) <-> `orcinus-import` (`crates/orcinus-import/`)**:
   - `op` and `bw` are executed as isolated subprocesses (`env_clear()` with minimal required `PATH`/`HOME`/`OP_*`/`BW_*`), avoiding any GPL code linking (`FR-007`).
   - Default import mode is `reference` (`secrets` rows of `kind = 'external_ref'` storing provider + item ID only, zero secret values). Subprocess stderr and errors are scrubbed so secret values or session tokens never reach logs, `Debug` output, or UI state.
6. **Local Agent Prompts <-> Hosted LLM (`orcinus-redactor`) & `EnterprisePolicyLock`**:
   - Configured sensitive classes (`Names`, `Emails`, `Phones`, `Ids`, `Secrets`, `Paths`, reusing `orcinus_tools::tokenize` detectors) are redacted before hosted LLM egress (`FR-008`), or routed to a local OpenAI-compatible model via `local_switch.rs`.
   - Signed `EnterprisePolicyLock` documents are cached with `valid_until` grace timestamps in `policy_lock_state` and enforced across desktop UI state, IPC/API, and sandbox/STT drivers (`FR-009`, `SC-004`).

---

## 2. STRIDE Analysis

| Threat | Attack Vector | Mitigation | Verification |
| --- | --- | --- | --- |
| **Spoofing** | Cross-origin webpage hitting localhost IPC, rogue same-host local user accessing pipe/UDS, forged update/catalog/lock document | UDS `0600` / Windows ACL pipe, constant-time launch token + exact `Origin`/`Host` check (`T005`), Ed25519 signatures on update manifests, image catalogs, and `EnterprisePolicyLock` (`T007`, `T009`, `T014`) | IPC auth negative tests (`T005`), signature tamper fuzz & unit tests (`T014`, `T038`, `SC-002`) |
| **Tampering** | Downgrade/replay update manifest, corrupted or trojaned guest image / Whisper model, modified `policy_lock_state` | Monotonic version + `pub_date` check against `update_state`, pinned SHA-256 digests (`guest_images`, `stt_models`), Ed25519 signature verification before load/apply, failed-boot auto-rollback (`T009`, `T014`, `T016`) | Tamper/downgrade/replay tests (`T009`, `T014`, `T016`), fuzz targets (`T038`), `migrations_007` (`T039`) |
| **Repudiation** | Unrecorded policy lock updates, image verification failures, or credential import runs | Zero-PII audit events & `import_sessions` count-only ledger (`data-model.md`), zero secret values/item names stored (`T020`, `T044`) | Import audit & DB leak canary tests (`T020`, `T044`) |
| **Information Disclosure** | Imported passwords/passphrases in `bw`/`op` stderr/logs/DB, voice PCM dumped to disk, local secrets/paths sent to hosted LLM | Process `env_clear()`, stderr/error secret scrubber (`T019`, `T020`), `reference` mode default, in-memory `ZeroizeOnDrop` audio buffer (`T016`), `orcinus-redactor` egress blocker (`T021`) | Leak canaries (`T044`), audio-no-disk test (`T016`), redactor payload scan (`T021`) |
| **Denial of Service** | Disk full during guest image download, corrupted bundle bricking desktop app, VM/WSL2 missing or disabled | Partial download cleanup without corrupting cache (`T023`), automatic previous-bundle rollback (`T014`), explicit diagnostics + fallback detection on missing VT-x/WSL2 (`T023`) | Failure injection suite (`T023`, `T041`) |
| **Elevation of Privilege** | WSL2 host filesystem automount/interop breakout, locked Local-PC/Chrome-ext/Cloud-STT re-enabled by local config, auto-sending dictated commands | Hardened `wsl.conf` (`automount=false`, `interop=false`) + UI isolation label, `EnterprisePolicyLock` overriding local toggles in UI/IPC/drivers (`T022`, `SC-004`), STT draft-only output (`T016`) | Driver conformance suite (`T011`), policy lock enforcement (`T022`, `SC-004`) |

---

## 3. Residual Risks & Review Schedule

| ID | Residual Risk | Mitigation / Rationale | Owner | Review Date |
| --- | --- | --- | --- | --- |
| RR-007-01 | Windows WSL2 shares a host kernel across distros compared to Hyper-V/VZ hardware VMs | Documented and surfaced in driver metadata/UI (`weaker_isolation = true`); `automount` and `interop` disabled in hardened `wsl.conf`; Hyper-V/WHPX drivers offered as stronger options (`R6`) | `@chirag2793` | 2027-03-01 |
| RR-007-02 | macOS notarization and Windows Authenticode EV/cloud-HSM signing require live vendor credentials unavailable in local dev CI | Abstract `CodesignProvider` / workflow secrets in `release.yml` failing closed on `stable` channel; dry-run test-cert signing verified locally and tracked in deferred tracks (`T048`) | `@chirag2793` | 2027-03-01 |
| RR-007-03 | Wayland compositors lacking `org.freedesktop.portal.GlobalShortcuts` cannot capture push-to-talk keys while unfocused | Explicit `WaylandManualInstructions` fallback returned cleanly (`R8`) guiding user to compositor shortcut config | `@chirag2793` | 2027-03-01 |
| RR-007-04 | Upstream `op` / `bw` CLI JSON schemas may change across major vendor releases | Strict bounded parser with version/schema validation, stderr scrubbing, and fake CLI regression tests (`T019`, `T038`) | `@chirag2793` | 2027-03-01 |
| RR-007-05 | Regex/heuristic redaction of arbitrary custom free-form secret names has non-zero false-negative surface on hosted LLMs | Multi-class detectors (`Names`, `Emails`, `Phones`, `Ids`, `Secrets`, `Paths`) combined with 003 tokenization and one-click `local_switch` offline LLM bypass (`R10`) | `@chirag2793` | 2027-03-01 |
