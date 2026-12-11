#!/usr/bin/env node
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const EXT_ROOT = resolve(HERE, "..");
const MANIFEST_PATH = join(EXT_ROOT, "manifest.json");
const DIST_DIR = join(EXT_ROOT, "dist");

const ALLOWED_PERMISSIONS = new Set(["activeTab", "scripting", "nativeMessaging"]);
const FORBIDDEN_PERMISSIONS = new Set([
  "cookies",
  "webRequest",
  "webRequestBlocking",
  "declarativeNetRequest",
  "history",
  "bookmarks",
  "downloads",
  "debugger",
  "management",
  "privacy",
  "proxy",
  "tabs",
  "<all_urls>",
]);

function lintManifest() {
  const raw = readFileSync(MANIFEST_PATH, "utf8");
  const manifest = JSON.parse(raw);
  if (manifest.manifest_version !== 3) {
    throw new Error(`manifest_version must be 3, got ${manifest.manifest_version}`);
  }
  const perms = manifest.permissions;
  if (!Array.isArray(perms)) {
    throw new Error("manifest.permissions must be an array");
  }
  for (const perm of perms) {
    if (FORBIDDEN_PERMISSIONS.has(perm) || !ALLOWED_PERMISSIONS.has(perm)) {
      throw new Error(`Disallowed permission in manifest.json: ${perm}`);
    }
  }
  if (Array.isArray(manifest.host_permissions) && manifest.host_permissions.length > 0) {
    throw new Error("Static host_permissions forbidden; use optional_host_permissions");
  }
  if (Array.isArray(manifest.content_scripts) && manifest.content_scripts.length > 0) {
    throw new Error("Static content_scripts forbidden; inject via activeTab + scripting");
  }
  return raw;
}

const manifestRaw = lintManifest();
if (process.argv.includes("--lint-only")) {
  console.log("OK: MV3 manifest permission lint passed.");
  process.exit(0);
}

// Reproducible deterministic manifest + source bundle digest (no timestamps/non-determinism).
mkdirSync(DIST_DIR, { recursive: true });
const files = ["manifest.json", "popup.html", "src/background.ts", "src/content.ts", "src/popup.ts"];
const hash = createHash("sha256");
for (const rel of files) {
  const content = readFileSync(join(EXT_ROOT, rel), "utf8").replace(/\r\n/g, "\n");
  hash.update(`${rel}\n${content.length}\n${content}\n`);
}
const digest = hash.digest("hex");
writeFileSync(
  join(DIST_DIR, "reproducible-manifest.json"),
  JSON.stringify(
    {
      manifest_sha256: createHash("sha256").update(manifestRaw).digest("hex"),
      bundle_sha256: digest,
      files,
    },
    null,
    2,
  ) + "\n",
);
console.log(`OK: Reproducible extension bundle built (sha256=${digest}).`);
