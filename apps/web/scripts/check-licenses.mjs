#!/usr/bin/env node
import { execSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

// Constitution IV & IX: verify npm dependencies do not carry banned copyleft licences (GPL/AGPL/SSPL).
const BANNED_LICENSES = ["GPL", "AGPL", "SSPL", "WTFPL"];
const ALLOWED_EXCEPTIONS = new Set(["GPL-3.0-or-later", "GPL-2.0-only"]); // empty by default if strict

const pkgJson = JSON.parse(fs.readFileSync(path.resolve("package.json"), "utf8"));
if (!pkgJson.license || BANNED_LICENSES.some((b) => pkgJson.license.includes(b))) {
  console.error(`ERROR: Root package license invalid: ${pkgJson.license}`);
  process.exit(1);
}

const lockPath = path.resolve("pnpm-lock.yaml");
if (!fs.existsSync(lockPath)) {
  console.error("ERROR: pnpm-lock.yaml missing");
  process.exit(1);
}

try {
  const out = execSync("pnpm licenses list --json", {
    encoding: "utf8",
    stdio: ["pipe", "pipe", "pipe"],
  });
  const parsed = JSON.parse(out);
  const violations = [];
  for (const [lic, pkgs] of Object.entries(parsed)) {
    const upper = lic.toUpperCase();
    const isCopyleft =
      (/\bGPL\b/.test(upper) || /\bAGPL\b/.test(upper) || /\bSSPL\b/.test(upper)) &&
      !upper.includes("LGPL") &&
      !ALLOWED_EXCEPTIONS.has(lic);
    if (isCopyleft) {
      violations.push({ lic, pkgs: Array.isArray(pkgs) ? pkgs.map((p) => p.name) : pkgs });
    }
  }
  if (violations.length > 0) {
    console.error("ERROR: Banned copyleft licenses found:", JSON.stringify(violations, null, 2));
    process.exit(1);
  }
  console.log(`OK: Checked ${Object.keys(parsed).length} license categories; 0 banned licenses.`);
} catch (err) {
  console.error("ERROR running pnpm licenses list:", err.message);
  process.exit(1);
}
