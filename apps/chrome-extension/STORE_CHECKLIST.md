# Chrome Web Store Submission & Reproducible Build Checklist (T010)

- **Manifest**: MV3 (`manifest_version: 3`), permissions strictly `["activeTab", "scripting", "nativeMessaging"]`.
- **Host permissions**: `optional_host_permissions` only; requested per-origin at runtime.
- **Privacy declarations**: No cookie reads (`cookies` absent), no `webRequest` interception, no signed-in profile export, zero remote telemetry.
- **Native host**: `com.uggla.extdriver` pins the store-issued Chrome extension ID and requires explicit pairing code + Ed25519 key binding.
- **Reproducible build**: `node apps/chrome-extension/scripts/build-extension.mjs` normalizes line endings and emits `dist/reproducible-manifest.json` with deterministic SHA-256 hashes (signed at release via `scripts/codesign-*` / Sigstore).
- **Deferred review track**: External Chrome Web Store review tracked separately from build exit (`tasks.md` Phase Z).
