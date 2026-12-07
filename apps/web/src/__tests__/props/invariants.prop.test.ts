import * as React from "react";
import { render } from "@testing-library/react";
import * as fc from "fast-check";
import { describe, expect, it } from "vitest";
import { createInitialAgentEventState, reduceAgentEvent } from "../../api/eventReducer";
import type { ProviderKind, RunState, WsServerFrame } from "../../api/types";
import { SafeMarkdown, sanitizeMarkdownToHtml } from "../../components/SafeMarkdown";
import { deliverVoiceTranscript } from "../../platform";
import { validateUrlHasNoTokens } from "../../security/csp";

const RUN_STATES: readonly RunState[] = [
  "queued",
  "running",
  "paused_lease",
  "suspended_approval",
  "needs_attention",
  "completed",
  "failed",
  "cancelled",
];

const PROVIDERS: readonly ProviderKind[] = [
  "anthropic",
  "openai",
  "gemini",
  "deepseek",
  "openai_compat",
  "fake",
];

const arbNonEmptyId = fc.constantFrom("run-1", "run-2", "run-3");
const arbSessionId = fc.constantFrom("sess-1", "sess-2");
const arbCallId = fc.constantFrom("call-1", "call-2", "call-3");
const arbSeq = fc.integer({ min: 1, max: 100_000 });

const arbWsServerFrame: fc.Arbitrary<WsServerFrame> = fc.oneof(
  fc.record({
    event_seq: arbSeq,
    session_id: arbSessionId,
    delta: fc.record({
      run_id: arbNonEmptyId,
      text: fc.string({ maxLength: 64 }),
    }),
  }),
  fc.record({
    event_seq: arbSeq,
    session_id: arbSessionId,
    tool_call: fc.record({
      run_id: arbNonEmptyId,
      call_id: arbCallId,
      tool: fc.constantFrom("web_fetch", "browser_click", "shell_exec"),
      args_redacted: fc.string({ maxLength: 48 }),
    }),
  }),
  fc.record({
    event_seq: arbSeq,
    session_id: arbSessionId,
    tool_result: fc.record({
      run_id: arbNonEmptyId,
      call_id: arbCallId,
      tool: fc.constantFrom("web_fetch", "browser_click", "shell_exec"),
      summary_redacted: fc.string({ maxLength: 48 }),
      tainted: fc.boolean(),
    }),
  }),
  fc.record({
    event_seq: arbSeq,
    session_id: arbSessionId,
    run_state: fc.record({
      run_id: arbNonEmptyId,
      state: fc.constantFrom(...RUN_STATES),
      reason: fc.option(fc.string({ maxLength: 40 }), { nil: null }),
    }),
  }),
  fc.record({
    event_seq: arbSeq,
    session_id: arbSessionId,
    lease_state: fc.record({
      sandbox_id: fc.constantFrom("sbx-1", "sbx-2"),
      lease_id: fc.option(fc.constantFrom("lease-1", "lease-2"), { nil: null }),
      holder_subject: fc.option(fc.constantFrom("user-1", "user-2"), { nil: null }),
      expires_at: fc.option(fc.constant("2026-12-08T00:00:00Z"), { nil: null }),
    }),
  }),
  fc.record({
    event_seq: arbSeq,
    session_id: arbSessionId,
    usage: fc.record({
      run_id: arbNonEmptyId,
      summary: fc.record({
        provider: fc.constantFrom(...PROVIDERS),
        model: fc.constantFrom("claude-3-7-sonnet", "gpt-4o"),
        usage: fc.record({
          input_tokens: fc.nat({ max: 10_000 }),
          output_tokens: fc.nat({ max: 10_000 }),
          cached_tokens: fc.option(fc.nat({ max: 10_000 }), { nil: null }),
        }),
        cost_micro_eur: fc.option(fc.nat({ max: 100_000 }), { nil: null }),
        price_table_version: fc.option(fc.constant("v1"), { nil: null }),
        figures: fc.constant([]),
      }),
    }),
  }),
  fc.record({
    event_seq: arbSeq,
    session_id: arbSessionId,
    error: fc.record({
      run_id: arbNonEmptyId,
      message: fc.string({ maxLength: 64 }),
    }),
  }),
);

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

function assertSanitizedHtmlHasNoXssSinks(html: string): void {
  const doc = new DOMParser().parseFromString(html, "text/html");
  expect(
    doc.querySelector("script, iframe, object, embed, svg, math, style, form, input"),
  ).toBeNull();

  const elements = Array.from(doc.body.querySelectorAll("*"));
  for (const el of elements) {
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

describe("Property tests: Web UI security and state invariants", () => {
  it("reduceAgentEvent is idempotent on duplicate frames, monotonic in lastSeq, and ignores stale frames", () => {
    fc.assert(
      fc.property(
        fc.array(arbWsServerFrame, { minLength: 1, maxLength: 40 }),
        arbWsServerFrame,
        (prefixFrames, staleCandidate) => {
          let state = createInitialAgentEventState();
          for (const frame of prefixFrames) {
            const prevSeq = state.sessions[frame.session_id]?.lastSeq ?? 0;
            const nextState = reduceAgentEvent(state, frame);
            const nextSeq = nextState.sessions[frame.session_id]?.lastSeq ?? 0;
            expect(nextSeq).toBeGreaterThanOrEqual(prevSeq);

            // Replaying exact same frame twice yields identical state.
            const replayed = reduceAgentEvent(nextState, frame);
            expect(replayed).toEqual(nextState);
            expect(replayed).toBe(nextState);

            if (frame.event_seq <= prevSeq) {
              expect(nextState).toBe(state);
            }
            state = nextState;
          }

          // Out-of-order frame with event_seq <= lastSeq never mutates deltas or toolCalls.
          const sessionState = state.sessions[staleCandidate.session_id];
          if (sessionState !== undefined && sessionState.lastSeq > 0) {
            const staleSeq = Math.max(0, sessionState.lastSeq - 1);
            const outOfOrderFrame: WsServerFrame = {
              ...staleCandidate,
              event_seq: staleSeq,
            };
            const afterStale = reduceAgentEvent(state, outOfOrderFrame);
            expect(afterStale).toBe(state);
            expect(afterStale.sessions[staleCandidate.session_id]?.runs).toEqual(sessionState.runs);
            expect(afterStale.sessions[staleCandidate.session_id]?.lastSeq).toBe(
              sessionState.lastSeq,
            );
          }
        },
      ),
      { numRuns: 150 },
    );
  });

  it("sanitizeMarkdownToHtml and SafeMarkdown strip all XSS sinks from arbitrary text + injected fragments", () => {
    const xssFragmentArb = fc.constantFrom(
      "<script>alert(1)</script>",
      "<img src=x onerror=alert(1)>",
      "<svg onload=alert(1)>",
      '<iframe srcdoc="<script>alert(1)</script>"></iframe>',
      '<a href="javascript:alert(1)">js</a>',
      '<a href="data:text/html,<script>alert(1)</script>">data</a>',
      '<a href="&#x6a;avascript:alert(1)">hex</a>',
      "<scr<script>ipt>alert(1)</scr</script>ipt>",
      "<style>body{background:url(javascript:alert(1))}</style>",
      '<math><mi xlink:href="javascript:alert(1)">m</mi></math>',
      '<p onclick="alert(1)" style="color:red">hi</p>',
    );

    fc.assert(
      fc.property(
        fc.string({ maxLength: 120 }),
        xssFragmentArb,
        fc.string({ maxLength: 120 }),
        (prefix, fragment, suffix) => {
          const payload = `${prefix}\n${fragment}\n${suffix}`;
          const html = sanitizeMarkdownToHtml(payload);
          assertSanitizedHtmlHasNoXssSinks(html);
        },
      ),
      { numRuns: 200 },
    );

    // Also verify React SafeMarkdown component rendering on sampled inputs.
    fc.assert(
      fc.property(fc.string({ maxLength: 80 }), xssFragmentArb, (text, fragment) => {
        const { container, unmount } = render(
          React.createElement(SafeMarkdown, { content: `${text}\n\n${fragment}` }),
        );
        assertSanitizedHtmlHasNoXssSinks(container.innerHTML);
        unmount();
      }),
      { numRuns: 25 },
    );
  });

  it("deliverVoiceTranscript always sets autoSubmit === false and preserves draft content", () => {
    const arbTranscript = fc.oneof(
      fc.string({ maxLength: 80 }),
      fc.record({ text: fc.string({ maxLength: 80 }) }),
    );

    fc.assert(
      fc.property(
        fc.string({ maxLength: 80 }),
        arbTranscript,
        fc.option(fc.integer({ min: -5, max: 100 }), { nil: undefined }),
        (draft, transcript, cursor) => {
          const delivery = deliverVoiceTranscript(draft, transcript, cursor);
          expect(delivery.autoSubmit).toBe(false);

          const rawText = typeof transcript === "string" ? transcript : transcript.text;
          const cleaned = rawText.trim();

          if (cleaned.length === 0) {
            expect(delivery.nextDraft).toBe(draft);
            expect(delivery.insertedText).toBe("");
            return;
          }

          expect(delivery.insertedText).toBe(cleaned);
          expect(delivery.nextDraft).toContain(cleaned);

          const validCursor =
            cursor !== undefined &&
            Number.isInteger(cursor) &&
            cursor >= 0 &&
            cursor <= draft.length;

          if (validCursor) {
            expect(delivery.nextDraft.startsWith(draft.slice(0, cursor))).toBe(true);
            expect(delivery.nextDraft.endsWith(draft.slice(cursor))).toBe(true);
          } else {
            expect(delivery.nextDraft.startsWith(draft)).toBe(true);
          }
        },
      ),
      { numRuns: 200 },
    );
  });

  it("validateUrlHasNoTokens always rejects URLs with token query or fragment parameters", () => {
    const arbSensitiveKey = fc.constantFrom(
      "token",
      "access_token",
      "id_token",
      "session_token",
      "TOKEN",
      "Access_Token",
    );
    const arbPath = fc
      .array(fc.stringMatching(/^[a-z0-9_-]{1,12}$/), { minLength: 1, maxLength: 4 })
      .map((parts) => `/${parts.join("/")}`);
    const arbSecretVal = fc.stringMatching(/^[A-Za-z0-9._~-]{1,24}$/);

    fc.assert(
      fc.property(
        arbPath,
        arbSensitiveKey,
        arbSecretVal,
        fc.boolean(),
        (path, key, secretVal, inHash) => {
          const url = inHash
            ? `https://app.orcinus.dev${path}#${key}=${secretVal}`
            : `https://app.orcinus.dev${path}?${key}=${secretVal}`;
          expect(validateUrlHasNoTokens(url)).toBe(false);

          // Explicit #access_token= check
          const hashAccess = `${path}#access_token=${secretVal}`;
          expect(validateUrlHasNoTokens(hashAccess)).toBe(false);
        },
      ),
      { numRuns: 200 },
    );

    fc.assert(
      fc.property(
        arbPath,
        fc.constantFrom("view", "tab", "limit", "filter"),
        fc.stringMatching(/^[a-z0-9_-]{1,16}$/),
        (path, safeKey, safeVal) => {
          const safeUrl = `https://app.orcinus.dev${path}?${safeKey}=${safeVal}#section`;
          expect(validateUrlHasNoTokens(safeUrl)).toBe(true);
        },
      ),
      { numRuns: 100 },
    );
  });
});
