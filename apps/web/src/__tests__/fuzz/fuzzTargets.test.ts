import * as React from "react";
import { createMemoryHistory } from "@tanstack/react-router";
import { render } from "@testing-library/react";
import * as fc from "fast-check";
import { describe, expect, it } from "vitest";
import routesCorpusJson from "../../../fuzz/corpus/routes/params.json" with { type: "json" };
import wsCorpusJson from "../../../fuzz/corpus/ws/frames.json" with { type: "json" };
import xssCorpusJson from "../../../fuzz/corpus/xss/payloads.json" with { type: "json" };
import { ApiError, createApiClient } from "../../api/client";
import { createInitialAgentEventState, reduceAgentEvent } from "../../api/eventReducer";
import { parseWsServerFrame } from "../../api/wsClient";
import { SafeMarkdown, sanitizeMarkdownToHtml } from "../../components/SafeMarkdown";
import { createAppRouter } from "../../routes/router";
import { validateUrlHasNoTokens } from "../../security/csp";

interface XssCorpusEntry {
  readonly label: string;
  readonly payload: string;
  readonly secretToken?: string;
}

interface WsCorpusEntry {
  readonly label: string;
  readonly expectValid: boolean;
  readonly raw: string;
}

interface RouteCorpusEntry {
  readonly label: string;
  readonly input: string;
  readonly expectValidUrl: boolean;
}

const xssCorpus: readonly XssCorpusEntry[] = xssCorpusJson;
const wsCorpus: readonly WsCorpusEntry[] = wsCorpusJson;
const routesCorpus: readonly RouteCorpusEntry[] = routesCorpusJson;

function stripControlAndWhitespace(value: string): string {
  let result = "";
  for (let i = 0; i < value.length; i += 1) {
    const code = value.charCodeAt(i);
    if (code > 32 && code !== 127) {
      result += value.charAt(i);
    }
  }
  return result.toLowerCase();
}

function requestInfoToString(input: RequestInfo | URL): string {
  if (typeof input === "string") {
    return input;
  }
  return input instanceof URL ? input.toString() : input.url;
}

function assertNoXssSinks(html: string): void {
  const doc = new DOMParser().parseFromString(html, "text/html");
  expect(
    doc.querySelector("script, iframe, object, embed, svg, math, style, form, input"),
  ).toBeNull();

  for (const el of Array.from(doc.body.querySelectorAll("*"))) {
    for (const attr of Array.from(el.attributes)) {
      const name = attr.name.toLowerCase();
      expect(name.startsWith("on")).toBe(false);
      expect(name).not.toBe("style");
    }
    if (el.tagName === "A") {
      const href = el.getAttribute("href");
      if (href !== null) {
        const normalized = stripControlAndWhitespace(href);
        expect(normalized.startsWith("javascript:")).toBe(false);
        expect(normalized.startsWith("data:")).toBe(false);
        expect(normalized.startsWith("vbscript:")).toBe(false);
      }
    }
  }
}

describe("Fuzz targets with checked-in corpora and fast-check mutations", () => {
  it("neutralizes all checked-in XSS corpus payloads and 250 randomized mutations without throwing", () => {
    expect(xssCorpus.length).toBeGreaterThanOrEqual(25);

    for (const entry of xssCorpus) {
      const html = sanitizeMarkdownToHtml(entry.payload);
      assertNoXssSinks(html);
      if (entry.secretToken !== undefined) {
        expect(html).not.toContain(entry.secretToken);
      }
    }

    // Render all corpus payloads inside SafeMarkdown as an end-to-end check.
    const { container, unmount } = render(
      React.createElement(SafeMarkdown, {
        content: xssCorpus.map((entry) => entry.payload).join("\n\n"),
      }),
    );
    assertNoXssSinks(container.innerHTML);
    unmount();

    const corpusPayloads = xssCorpus.map((entry) => entry.payload);
    fc.assert(
      fc.property(
        fc.constantFrom(...corpusPayloads),
        fc.string({ maxLength: 80 }),
        fc.integer({ min: 0, max: 100 }),
        (basePayload, noise, splitSeed) => {
          const idx = basePayload.length === 0 ? 0 : splitSeed % (basePayload.length + 1);
          const mutated = `${basePayload.slice(0, idx)}${noise}${basePayload.slice(idx)}`;
          const html = sanitizeMarkdownToHtml(mutated);
          assertNoXssSinks(html);
        },
      ),
      { numRuns: 250 },
    );
  });

  it("validates all checked-in WS frame corpus entries and rejects 250 mutated/arbitrary frames safely", () => {
    expect(wsCorpus.length).toBeGreaterThanOrEqual(20);

    let reducerState = createInitialAgentEventState();
    for (const entry of wsCorpus) {
      const parsed = parseWsServerFrame(entry.raw);
      if (entry.expectValid) {
        expect(parsed, `Expected valid frame for ${entry.label}`).not.toBeNull();
        if (parsed !== null) {
          reducerState = reduceAgentEvent(reducerState, parsed);
        }
      } else {
        expect(parsed, `Expected null for malformed frame ${entry.label}`).toBeNull();
      }
    }

    const corpusStrings = wsCorpus.map((entry) => entry.raw);
    fc.assert(
      fc.property(
        fc.oneof(
          fc.string({ maxLength: 300 }),
          fc
            .tuple(
              fc.constantFrom(...corpusStrings),
              fc.integer({ min: 0, max: 100 }),
              fc.string({ maxLength: 32 }),
            )
            .map(([raw, cutSeed, insert]) => {
              const cut = raw.length === 0 ? 0 : cutSeed % (raw.length + 1);
              return `${raw.slice(0, cut)}${insert}${raw.slice(cut)}`;
            }),
          fc
            .record({
              event_seq: fc.oneof(
                fc.integer({ min: -100, max: -1 }),
                fc.double(),
                fc.constant(null),
                fc.string(),
              ),
              session_id: fc.oneof(fc.string(), fc.constant(123)),
              unknown: fc.anything(),
            })
            .map((obj) => JSON.stringify(obj)),
        ),
        (candidate) => {
          const parsed = parseWsServerFrame(candidate);
          if (parsed !== null) {
            expect(Number.isSafeInteger(parsed.event_seq)).toBe(true);
            expect(parsed.event_seq).toBeGreaterThanOrEqual(0);
            expect(parsed.session_id.length).toBeGreaterThan(0);
            expect(() => reduceAgentEvent(createInitialAgentEventState(), parsed)).not.toThrow();
          }
        },
      ),
      { numRuns: 250 },
    );
  });

  it("fuzzes route/URL validators and encodeSegment against checked-in route corpus and 250 mutations", async () => {
    expect(routesCorpus.length).toBeGreaterThanOrEqual(20);

    for (const entry of routesCorpus) {
      expect(validateUrlHasNoTokens(entry.input), entry.label).toBe(entry.expectValidUrl);

      const captured: { url: string | null } = { url: null };
      const api = createApiClient({
        fetchImpl: (input) => {
          captured.url = requestInfoToString(input);
          return Promise.resolve(
            new Response(
              JSON.stringify({
                id: "bot-1",
                org_id: "org-1",
                name: "Bot",
                owner_subject: "sub-1",
                config: {},
                state: "active",
                created_at: "2026-12-07T00:00:00Z",
                updated_at: "2026-12-07T00:00:00Z",
              }),
              { status: 200 },
            ),
          );
        },
      });

      if (entry.input.trim().length === 0) {
        await expect(api.getBot(entry.input)).rejects.toBeInstanceOf(ApiError);
      } else {
        await api.getBot(entry.input);
        expect(captured.url).not.toBeNull();
        if (captured.url !== null) {
          expect(captured.url.startsWith("/v1/bots/")).toBe(true);
          const segment = captured.url.slice("/v1/bots/".length);
          expect(segment).not.toContain("/");
          expect(segment).not.toContain("?");
          expect(segment).not.toContain("#");
        }
      }
    }

    const corpusInputs = routesCorpus.map((entry) => entry.input);
    await fc.assert(
      fc.asyncProperty(
        fc.oneof(fc.string({ maxLength: 120 }), fc.constantFrom(...corpusInputs)),
        async (rawParam) => {
          // validateUrlHasNoTokens never throws.
          const isTokenFree = validateUrlHasNoTokens(rawParam);
          expect(typeof isTokenFree).toBe("boolean");

          // URL parsing never throws uncaught exceptions when wrapped cleanly.
          expect(() => {
            try {
              return new URL(rawParam, "https://orcinus.invalid").pathname;
            } catch {
              return null;
            }
          }).not.toThrow();

          // Router history initialization with arbitrary path never throws.
          const sanitizedPath = rawParam.startsWith("/") ? rawParam : `/${rawParam}`;
          expect(() =>
            createAppRouter(createMemoryHistory({ initialEntries: [sanitizedPath] })),
          ).not.toThrow();

          // encodeSegment inside OrcinusApiClient fails closed on blank input or escapes segment delimiters.
          const captured: { url: string | null } = { url: null };
          const api = createApiClient({
            fetchImpl: (input) => {
              captured.url = requestInfoToString(input);
              return Promise.resolve(new Response("{}", { status: 200 }));
            },
          });

          if (rawParam.trim().length === 0) {
            await expect(api.getBot(rawParam)).rejects.toBeInstanceOf(ApiError);
          } else {
            await api.getBot(rawParam);
            expect(captured.url).not.toBeNull();
            if (captured.url !== null) {
              const segment = captured.url.slice("/v1/bots/".length);
              expect(segment).not.toContain("/");
              expect(segment).not.toContain("?");
              expect(segment).not.toContain("#");
            }
          }
        },
      ),
      { numRuns: 250 },
    );
  });
});
