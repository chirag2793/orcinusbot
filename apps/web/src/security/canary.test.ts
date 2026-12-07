import { afterEach, describe, expect, it } from "vitest";
import { assertStorageClean, checkStorageClean, scanForCanary } from "./canary.ts";

describe("scanForCanary", () => {
  afterEach(() => {
    window.localStorage.clear();
    window.sessionStorage.clear();
    document.body.innerHTML = "";
  });

  it("passes cleanly when no sink contains the canary", () => {
    document.body.innerHTML = "<main><p>Safe UI content</p></main>";
    window.localStorage.setItem("orcinus.theme", "dark");
    window.sessionStorage.setItem("orcinus.draft.bot-1", "Hello bot");

    const result = scanForCanary("CANARY_SECRET_9911", {
      networkResponses: [JSON.stringify({ handle: "vault:prod-db", value: undefined })],
      consoleLines: ["[info] WebSocket connected", "[info] Stream complete"],
    });

    expect(result.clean).toBe(true);
    expect(result.findings).toEqual([]);
  });

  it("detects canary injected into DOM innerHTML and textContent", () => {
    const canary = "CANARY_DOM_LEAK_77";
    const div = document.createElement("div");
    div.textContent = `Oops ${canary}`;
    document.body.appendChild(div);

    const result = scanForCanary(canary, {
      localStorage: null,
      sessionStorage: null,
    });

    expect(result.clean).toBe(false);
    expect(result.findings.map((f) => f.sink)).toEqual(["dom.innerHTML", "dom.textContent"]);
  });

  it("detects canary injected into localStorage and sessionStorage", () => {
    const canary = "CANARY_STORAGE_LEAK_42";
    window.localStorage.setItem("orcinus.draft.b1", `prefix ${canary}`);
    window.sessionStorage.setItem("debug", canary);

    const result = scanForCanary(canary, {
      domRoots: [],
    });

    expect(result.clean).toBe(false);
    expect(result.findings).toEqual([
      { sink: "localStorage", location: "localStorage[orcinus.draft.b1]" },
      { sink: "sessionStorage", location: "sessionStorage[debug]" },
    ]);
  });

  it("detects canary injected into network responses and console lines", () => {
    const canary = "CANARY_NET_LOG+88";
    const result = scanForCanary(canary, {
      domRoots: [],
      localStorage: null,
      sessionStorage: null,
      networkResponses: [`{"error":"leaked ${encodeURIComponent(canary)}"}`],
      consoleLines: [`debug dump: ${canary}`],
    });

    expect(result.clean).toBe(false);
    expect(result.findings).toEqual([
      { sink: "network", location: "networkResponses[0]" },
      { sink: "console", location: "consoleLines[0]" },
    ]);
  });

  it("rejects empty canary strings", () => {
    expect(() => scanForCanary("")).toThrow("Canary string must be non-empty");
  });
});

describe("assertStorageClean", () => {
  afterEach(() => {
    window.localStorage.clear();
    window.sessionStorage.clear();
  });

  it("passes when only allowed preference and draft keys exist with clean values", () => {
    window.localStorage.setItem("orcinus.theme", "high-contrast");
    window.localStorage.setItem("orcinus.locale", "en");
    window.localStorage.setItem("orcinus.density", "compact");
    window.localStorage.setItem("orcinus.timezone", "America/New_York");
    window.sessionStorage.setItem("orcinus.draft.chat-1", "Summarize weekly logs");

    expect(() => {
      assertStorageClean();
    }).not.toThrow();
    expect(checkStorageClean().clean).toBe(true);
  });

  it("throws when disallowed keys like auth tokens exist in storage", () => {
    window.localStorage.setItem("auth_token", "some-session-val");

    expect(() => {
      assertStorageClean();
    }).toThrow(/localStorage\[auth_token\]: disallowed-key/);
  });

  it("throws on empty draft prefix key without draft id", () => {
    window.sessionStorage.setItem("orcinus.draft.", "stray");

    expect(() => {
      assertStorageClean();
    }).toThrow(/sessionStorage\[orcinus\.draft\.\]: disallowed-key/);
  });

  it("throws when secret/token patterns appear even inside an allowed draft key", () => {
    const fakeJwt =
      "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.signatureVal123";
    window.sessionStorage.setItem("orcinus.draft.bot-2", `Use Bearer ${fakeJwt}`);

    const check = checkStorageClean();
    expect(check.clean).toBe(false);
    expect(check.violations).toEqual([
      {
        storage: "sessionStorage",
        key: "orcinus.draft.bot-2",
        reason: "secret-pattern-in-value",
      },
    ]);
    expect(() => {
      assertStorageClean();
    }).toThrow(/secret-pattern-in-value/);
  });

  it("throws when JSON-encoded token fields appear in storage values", () => {
    window.localStorage.setItem("orcinus.theme", '{"access_token":"xyz123"}');

    expect(() => {
      assertStorageClean();
    }).toThrow(/secret-pattern-in-value/);
  });

  it("handles custom StorageLike implementations with null keys or null values and omitted sinks", () => {
    const customStorage = {
      length: 3,
      key: (index: number) =>
        index === 0 ? null : index === 1 ? "orcinus.locale" : "orcinus.density",
      getItem: (key: string) => (key === "orcinus.locale" ? null : "compact"),
    };

    const cleanResult = checkStorageClean({
      localStorage: customStorage,
      sessionStorage: null,
    });
    expect(cleanResult).toEqual({ clean: true, violations: [] });

    const canaryResult = scanForCanary("CANARY_VAL", {
      domRoots: [{ innerHTML: "", textContent: "" }],
      localStorage: customStorage,
      sessionStorage: null,
    });
    expect(canaryResult).toEqual({ clean: true, findings: [] });
  });
});
