import { createElement } from "react";
import { describe, expect, it } from "vitest";
import { render, screen } from "@testing-library/react";
import { createIntl, createIntlCache, FormattedMessage } from "react-intl";
import enMessages from "./en.json";
import {
  AppIntlProvider,
  DEFAULT_TIMEZONE,
  formatExplicitTimestamp,
  MESSAGES,
  resolveLocale,
  resolveTimeZone,
  SUPPORTED_LOCALES,
} from "./index.tsx";

const REQUIRED_DOMAIN_PREFIXES = [
  "nav.",
  "auth.",
  "bots.",
  "chat.",
  "liveview.",
  "approvals.",
  "routines.",
  "usage.",
  "vault.",
  "connectors.",
  "policy.",
  "error.",
] as const;

const SAMPLE_ICU_VALUES: Readonly<Record<string, string | number>> = {
  deviceId: "dev-01",
  addr: "127.0.0.1:8081",
  version: "0.1.0",
  actionLabel: "manage vault secrets",
  requiredRoles: "owner, admin",
  organization: "Acme Corp",
  role: "admin",
  count: 2,
  n: 2,
  botName: "Researcher",
  connectorId: "github",
  name: "GitHub",
  fileName: "notes.txt",
  site: "example.com",
  time: "10:30",
  input: "1,200",
  output: "450",
  sites: "example.com",
  attempt: 3,
  timestamp: "Dec 07, 2026, 10:00:00 UTC",
  controller: "alice@acme.test",
  expiresAt: "Dec 07, 2026, 10:15:00 UTC",
  actor: "bob@acme.test",
  level: "high",
  used: "12,400",
  limit: "100,000",
  amount: "$4.20",
  start: "Dec 01, 2026",
  end: "Dec 31, 2026",
  rank: 1,
  model: "claude-sonnet",
  percent: 85,
  handle: "vault:prod-db-readonly",
  scope: "read:issues",
  reason: "Disabled by workspace security baseline",
  policyId: "pol-001",
  retryAfterSeconds: 30,
  auditRef: "aud_9f8e7d",
  timeZone: "UTC",
  locale: "en",
  app: "github",
};

function hasBalancedBraces(template: string): boolean {
  let depth = 0;
  let inSingleQuote = false;
  for (let i = 0; i < template.length; i += 1) {
    const ch = template[i];
    if (ch === "'") {
      if (template[i + 1] === "'") {
        i += 1;
        continue;
      }
      inSingleQuote = !inSingleQuote;
      continue;
    }
    if (inSingleQuote) {
      continue;
    }
    if (ch === "{") {
      depth += 1;
    } else if (ch === "}") {
      depth -= 1;
      if (depth < 0) {
        return false;
      }
    }
  }
  return depth === 0;
}

describe("i18n catalog and ICU validation", () => {
  it("exposes supported locales and UTC default timezone", () => {
    expect(SUPPORTED_LOCALES).toEqual(["en"]);
    expect(DEFAULT_TIMEZONE).toBe("UTC");
    expect(resolveLocale("en-US")).toBe("en");
    expect(resolveLocale("fr")).toBe("en");
    expect(resolveTimeZone("Invalid/Zone")).toBe("UTC");
    expect(resolveTimeZone("America/New_York")).toBe("America/New_York");
  });

  it("covers all required application domains in en.json", () => {
    const keys = Object.keys(enMessages);
    for (const prefix of REQUIRED_DOMAIN_PREFIXES) {
      const matching = keys.filter((k) => k.startsWith(prefix));
      expect(matching.length, `Expected keys for domain ${prefix}`).toBeGreaterThan(0);
    }
  });

  it("has valid, non-empty ICU message strings with zero malformed or missing placeholders", () => {
    const errors: Error[] = [];
    const intl = createIntl(
      {
        locale: "en",
        defaultLocale: "en",
        messages: MESSAGES.en,
        onError: (err) => {
          errors.push(err);
        },
      },
      createIntlCache(),
    );

    for (const [id, message] of Object.entries(enMessages)) {
      expect(message.trim().length, `Empty message for key ${id}`).toBeGreaterThan(0);
      expect(message, `Empty placeholder {} in ${id}`).not.toContain("{}");
      expect(hasBalancedBraces(message), `Unbalanced braces in ${id}`).toBe(true);

      const formatted = intl.formatMessage({ id }, SAMPLE_ICU_VALUES);
      expect(formatted.length, `Formatted output empty for ${id}`).toBeGreaterThan(0);
    }

    expect(errors).toEqual([]);
  });
});

describe("formatExplicitTimestamp", () => {
  it("formats timestamps with explicit UTC timezone by default", () => {
    const formatted = formatExplicitTimestamp("2026-12-07T10:23:56Z");
    expect(formatted).toContain("UTC");
    expect(formatted).toContain("2026");
    expect(formatted).toContain("10:23:56");
  });

  it("formats timestamps with requested explicit IANA time zones", () => {
    const ny = formatExplicitTimestamp("2026-12-07T10:23:56Z", "America/New_York", "en");
    expect(ny).toMatch(/\b(EST|GMT-5)\b/);
    expect(ny).toContain("05:23:56");

    const tokyo = formatExplicitTimestamp("2026-12-07T10:23:56Z", "Asia/Tokyo", "en");
    expect(tokyo).toMatch(/\b(JST|GMT\+9)\b/);
    expect(tokyo).toContain("19:23:56");
  });

  it("falls back to UTC for invalid time zones and throws on invalid timestamps", () => {
    const fallback = formatExplicitTimestamp("2026-12-07T10:23:56Z", "Not/A_Zone", "en");
    expect(fallback).toContain("UTC");

    expect(() => formatExplicitTimestamp("not-a-date", "UTC", "en")).toThrow(RangeError);
  });
});

describe("AppIntlProvider", () => {
  it("provides ICU message formatting via react-intl", () => {
    render(
      createElement(AppIntlProvider, {
        locale: "en",
        timeZone: "UTC",
        children: createElement(FormattedMessage, {
          id: "approvals.pendingCount",
          values: { count: 1 },
        }),
      }),
    );

    expect(screen.getByText("1 pending approval")).toBeInTheDocument();
  });
});
