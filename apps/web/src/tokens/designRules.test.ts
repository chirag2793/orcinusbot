/* eslint-disable security/detect-non-literal-fs-filename -- Walks the repo's own source tree; no user input. */
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

/**
 * Design rules that are cheap to check by reading the source:
 * - Colours come from tokens (`tokens.css`), never from hex or rgb literals in components.
 *   Third-party brand marks are the one exception.
 * - Icons come from lucide-react; no emoji used as icons.
 */
const ROOT = join(process.cwd(), "src");
const BRAND_MARKS = new Set(["features/connectors/catalog.tsx"]);

function sourceFiles(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) {
      return name === "generated" || name === "__tests__" || name === "avatars"
        ? []
        : sourceFiles(full);
    }
    const isSource = /\.(tsx|ts)$/.test(name) && !/\.(test|stories)\./.test(name);
    return isSource ? [full] : [];
  });
}

const files = [...sourceFiles(join(ROOT, "features")), ...sourceFiles(join(ROOT, "components"))]
  .map((full) => ({
    rel: full.slice(ROOT.length + 1).replace(/\\/g, "/"),
    text: readFileSync(full, "utf8"),
  }))
  .filter((f) => !BRAND_MARKS.has(f.rel));

describe("design rules", () => {
  it("uses colour tokens, not hex or rgb literals", () => {
    const offenders = files
      .filter((f) =>
        /(^|[^&\w])#[0-9a-fA-F]{3,8}\b|\brgba?\(/.test(f.text.replace(/\/\/.*$/gm, "")),
      )
      .map((f) => f.rel);
    expect(offenders).toEqual([]);
  });

  it("uses lucide icons, not emoji", () => {
    const offenders = files
      .filter((f) => /\p{Extended_Pictographic}/u.test(f.text))
      .map((f) => f.rel);
    expect(offenders).toEqual([]);
  });
});
