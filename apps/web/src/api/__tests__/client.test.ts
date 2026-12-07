import { describe, expect, it, vi } from "vitest";
import { ApiError, OrcinusApiClient, createApiClient, type FetchLike } from "../client";
import type { SecretMetadataRecord } from "../types";

interface RecordedCall {
  url: string;
  init: RequestInit | undefined;
}

function makeMockFetch(
  responder: (url: string, init?: RequestInit) => Response | Promise<Response>,
): { fetchImpl: FetchLike; calls: RecordedCall[] } {
  const calls: RecordedCall[] = [];
  const fetchImpl: FetchLike = async (input, init) => {
    const url =
      typeof input === "string" ? input : input instanceof URL ? input.toString() : input.url;
    calls.push({ url, init });
    return responder(url, init);
  };
  return { fetchImpl, calls };
}

describe("OrcinusApiClient", () => {
  it("sends credentials: include and X-CSRF-Token on mutations only, never putting tokens in URLs", async () => {
    const { fetchImpl, calls } = makeMockFetch((url) => {
      if (url.endsWith("/auth/session")) {
        return new Response(
          JSON.stringify({
            authenticated: true,
            edition: "hosted",
            subject_id: "11111111-1111-1111-1111-111111111111",
            org_id: "22222222-2222-2222-2222-222222222222",
            display_name: "Alice",
            roles: ["admin"],
            device_id: "dev-1",
            device_bound: true,
            csrf_token: "csrf-secret-xyz",
            expires_at: "2026-12-08T00:00:00Z",
          }),
          { status: 200 },
        );
      }
      if (url.endsWith("/v1/bots")) {
        return new Response(
          JSON.stringify({
            id: "33333333-3333-3333-3333-333333333333",
            org_id: "22222222-2222-2222-2222-222222222222",
            name: "ResearchBot",
            owner_subject: "11111111-1111-1111-1111-111111111111",
            config: {},
            state: "active",
            created_at: "2026-12-07T00:00:00Z",
            updated_at: "2026-12-07T00:00:00Z",
          }),
          { status: 201 },
        );
      }
      return new Response(null, { status: 204 });
    });

    const client = new OrcinusApiClient({ fetchImpl });

    // GET /auth/session -> no X-CSRF-Token, sets credentials: include
    await client.getSession();
    expect(calls[0]?.init?.credentials).toBe("include");
    expect((calls[0]?.init?.headers as Record<string, string>)["X-CSRF-Token"]).toBeUndefined();

    // POST /v1/bots -> includes X-CSRF-Token and Content-Type
    await client.createBot({ name: "ResearchBot" });
    const postHeaders = calls[1]?.init?.headers as Record<string, string>;
    expect(calls[1]?.init?.credentials).toBe("include");
    expect(postHeaders["X-CSRF-Token"]).toBe("csrf-secret-xyz");
    expect(postHeaders["Content-Type"]).toBe("application/json");
    expect(calls[1]?.url).not.toContain("csrf");
    expect(calls[1]?.url).not.toContain("token");

    // DELETE /v1/secrets/{id}/grants/{grant_id} -> includes X-CSRF-Token
    await client.revokeSecretGrant("sec-1", "grant-1");
    const delHeaders = calls[2]?.init?.headers as Record<string, string>;
    expect(delHeaders["X-CSRF-Token"]).toBe("csrf-secret-xyz");
    expect(calls[2]?.url).toBe("/v1/secrets/sec-1/grants/grant-1");
  });

  it("fails closed with typed ApiError on HTTP errors and malformed JSON", async () => {
    const { fetchImpl } = makeMockFetch((url) => {
      if (url === "/v1/approvals/a1/decide") {
        return new Response(
          JSON.stringify({
            error: "approval already decided",
            code: "CONFLICT",
          }),
          { status: 409, statusText: "Conflict" },
        );
      }
      if (url === "/v1/bots") {
        return new Response("{broken-json", { status: 200 });
      }
      return new Response("gateway error", {
        status: 502,
        statusText: "Bad Gateway",
      });
    });

    const client = new OrcinusApiClient({ fetchImpl, csrfToken: "csrf-1" });

    await expect(client.decideApproval("a1", { approve: true })).rejects.toMatchObject({
      name: "ApiError",
      status: 409,
      message: "approval already decided",
      code: "CONFLICT",
    });

    await expect(client.listBots()).rejects.toBeInstanceOf(ApiError);
    await expect(client.listBots()).rejects.toMatchObject({
      status: 200,
      code: "INVALID_JSON",
    });

    await expect(client.getHealth()).rejects.toMatchObject({
      status: 502,
      message: "Bad Gateway",
    });
  });

  it("never exposes value or value_enc fields on SecretMetadataRecord types or responses", async () => {
    // Compile-time assertion: SecretMetadataRecord has no 'value' or 'value_enc' keys.
    type HasValueField = "value" extends keyof SecretMetadataRecord ? true : false;
    type HasValueEncField = "value_enc" extends keyof SecretMetadataRecord ? true : false;
    const noValue: HasValueField = false;
    const noValueEnc: HasValueEncField = false;
    expect(noValue).toBe(false);
    expect(noValueEnc).toBe(false);

    const metadata: SecretMetadataRecord = {
      id: "44444444-4444-4444-4444-444444444444",
      org_id: "22222222-2222-2222-2222-222222222222",
      handle: "github_pat",
      kind: "token",
      key_id: "55555555-5555-5555-5555-555555555555",
      origin_pattern: "https://api.github.com/*",
      created_at: "2026-12-07T00:00:00Z",
    };

    const { fetchImpl } = makeMockFetch(() => {
      return new Response(JSON.stringify([metadata]), { status: 200 });
    });

    const client = new OrcinusApiClient({ fetchImpl });
    const secrets = await client.listSecrets();
    expect(secrets).toHaveLength(1);
    expect(secrets[0]).not.toHaveProperty("value");
    expect(secrets[0]).not.toHaveProperty("value_enc");
  });

  it("handles auth, CSRF token helpers, and onUnauthorized callback on 401", async () => {
    const onUnauthorized = vi.fn();
    let mode: "unauth-session" | "login-401" | "session-401" | "bots-401" | "ok" = "ok";

    const { fetchImpl, calls } = makeMockFetch((url) => {
      if (mode === "login-401" && url.endsWith("/auth/local/login")) {
        return new Response(JSON.stringify({ error: "Invalid token" }), { status: 401 });
      }
      if (mode === "session-401" && url.endsWith("/auth/session")) {
        return new Response(JSON.stringify({ error: "No session" }), { status: 401 });
      }
      if (mode === "bots-401" && url.endsWith("/v1/bots")) {
        return new Response(JSON.stringify({ error: "Expired" }), { status: 401 });
      }
      if (url.endsWith("/auth/oidc/start")) {
        return new Response(
          JSON.stringify({
            authorization_url: "https://idp.example.test/auth",
            state: "st-1",
            code_challenge_method: "S256",
          }),
          { status: 200 },
        );
      }
      if (url.endsWith("/auth/local/login")) {
        return new Response(
          JSON.stringify({
            authenticated: true,
            edition: "local",
            subject_id: "sub-1",
            org_id: "org-1",
            display_name: "Owner",
            roles: ["owner"],
            device_id: "dev-1",
            device_bound: true,
            csrf_token: "csrf-from-login",
            expires_at: "2026-12-08T00:00:00Z",
          }),
          { status: 200 },
        );
      }
      if (url.endsWith("/auth/session") && mode === "unauth-session") {
        return new Response(
          JSON.stringify({
            authenticated: false,
            edition: "local",
            subject_id: null,
            org_id: null,
            display_name: null,
            roles: [],
            device_id: null,
            device_bound: false,
            csrf_token: null,
            expires_at: null,
          }),
          { status: 200 },
        );
      }
      if (url.endsWith("/auth/logout")) {
        return new Response(JSON.stringify({ revoked: true }), { status: 200 });
      }
      return new Response(JSON.stringify({ ok: true }), { status: 200 });
    });

    const client = createApiClient({
      baseUrl: "https://api.orcinus.test///",
      fetchImpl,
      onUnauthorized,
    });

    expect(client.hasOnUnauthorized()).toBe(true);
    client.setOnUnauthorized(undefined);
    expect(client.hasOnUnauthorized()).toBe(false);
    client.setOnUnauthorized(onUnauthorized);
    expect(client.hasOnUnauthorized()).toBe(true);

    const oidc = await client.startOidc();
    expect(oidc.state).toBe("st-1");
    expect(calls[0]?.url).toBe("https://api.orcinus.test/auth/oidc/start");

    const session = await client.localLogin({ token: "install-tok" });
    expect(session.authenticated).toBe(true);
    expect(client.getCsrfToken()).toBe("csrf-from-login");

    client.setCsrfToken("manual-csrf");
    expect(client.getCsrfToken()).toBe("manual-csrf");

    await client.logout();
    expect(client.getCsrfToken()).toBeNull();

    // Unauthenticated getSession clears csrfToken
    client.setCsrfToken("stale-csrf");
    mode = "unauth-session";
    await client.getSession();
    expect(client.getCsrfToken()).toBeNull();

    // 401 on /auth/local/login or /auth/session does NOT trigger onUnauthorized
    mode = "login-401";
    await expect(client.localLogin({ token: "bad" })).rejects.toMatchObject({ status: 401 });
    mode = "session-401";
    await expect(client.getSession()).rejects.toMatchObject({ status: 401 });
    expect(onUnauthorized).not.toHaveBeenCalled();

    // 401 on protected endpoint DOES trigger onUnauthorized
    mode = "bots-401";
    await expect(client.listBots()).rejects.toMatchObject({ status: 401 });
    expect(onUnauthorized).toHaveBeenCalledTimes(1);

    // External getCsrfToken takes precedence when non-empty
    const extClient = new OrcinusApiClient({
      fetchImpl,
      csrfToken: "fallback",
      getCsrfToken: () => "external-csrf",
    });
    expect(extClient.getCsrfToken()).toBe("external-csrf");
  });

  it("handles network failures, 204/empty JSON bodies, text read errors, and invalid path segments", async () => {
    let scenario: "network-err" | "network-str" | "empty-200" | "no-content-204" | "text-fail" =
      "network-err";

    const fetchImpl: FetchLike = () => {
      if (scenario === "network-err") {
        return Promise.reject(new Error("socket hang up"));
      }
      if (scenario === "network-str") {
        // eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors
        return Promise.reject("raw-failure");
      }
      if (scenario === "empty-200") {
        return Promise.resolve(new Response("   ", { status: 200 }));
      }
      if (scenario === "no-content-204") {
        return Promise.resolve(new Response(null, { status: 204 }));
      }
      return Promise.resolve({
        ok: true,
        status: 200,
        statusText: "OK",
        text: () => Promise.reject(new Error("stream aborted")),
      } as unknown as Response);
    };

    const client = new OrcinusApiClient({ fetchImpl });

    await expect(client.getHealth()).rejects.toMatchObject({
      status: 0,
      message: "socket hang up",
      code: "NETWORK_ERROR",
    });

    scenario = "network-str";
    await expect(client.getHealth()).rejects.toMatchObject({
      status: 0,
      message: "Network request failed",
      code: "NETWORK_ERROR",
    });

    scenario = "empty-200";
    await expect(client.getHealth()).rejects.toMatchObject({
      status: 200,
      code: "INVALID_JSON",
    });

    scenario = "no-content-204";
    await expect(client.getHealth()).rejects.toMatchObject({
      status: 204,
      code: "INVALID_JSON",
    });

    scenario = "text-fail";
    await expect(client.getHealth()).rejects.toMatchObject({
      status: 200,
      code: "INVALID_BODY",
    });

    await expect(client.getBot("   ")).rejects.toMatchObject({
      status: 400,
      code: "INVALID_PARAM",
    });
  });

  it("covers all remaining REST endpoints with expected methods, paths, and payloads", async () => {
    const { fetchImpl, calls } = makeMockFetch((url, init) => {
      if (init?.method === "DELETE") {
        return new Response(null, { status: 204 });
      }
      if (url.includes("/v1/messages") || url.endsWith("/messages")) {
        return new Response(JSON.stringify([]), { status: 200 });
      }
      return new Response(JSON.stringify({ ok: true }), { status: 200 });
    });

    const client = new OrcinusApiClient({ fetchImpl, csrfToken: "csrf-all" });

    // Bots & Sessions
    await client.getBot("bot 1");
    await client.updateBot("bot-1", { name: "Renamed", state: "archived" });
    await client.deleteBot("bot-1");
    await client.listBotSessions("bot-1");
    await client.createBotSession("bot-1");

    // Messages & Runs
    await client.listMessages("sess-1");
    await client.listMessages("sess-1", { after_seq: 10, limit: 25 });
    await client.postMessage("sess-1", { content: "hi", model: "claude-sonnet-4-5" });
    await client.getRun("run-1");
    await client.cancelRun("run-1");

    // Approvals
    await client.listApprovals();
    await client.getApproval("app-1");

    // Usage & Budgets
    await client.listUsage();
    await client.listBudgets();
    await client.upsertBudget({
      scope: "org",
      period: "monthly",
      cap_micro_eur: 100_000,
      on_cap: "ask",
    });
    await client.getUsageLimits();
    await client.setUsageFallback({
      user_approved: true,
      chain: [{ provider: "anthropic", model: "claude-sonnet-4-5" }],
    });

    // Vault & Erasure
    await client.putSecret({
      handle: "gh_pat",
      kind: "token",
      value: "secret-val",
      origin_pattern: "https://api.github.com/*",
      scope: "read:user",
    });
    await client.grantSecret("sec-1", { bot_id: "bot-1" });
    await client.requestErasure();

    // Sandbox Leases
    await client.acquireLease("sbx-1", { ttl_secs: 300 });
    await client.releaseLease("sbx-1");
    await client.releaseLease("sbx-1", "lease-9");

    // Routines
    await client.listRoutines();
    await client.toggleRoutine("rtn-1", { enabled: false });
    await client.triggerRoutine("rtn-1");
    await client.stopRoutineRun("rtn-1", "run-9");
    await client.listRoutineRuns("rtn-1");
    await client.getRoutineReceipt("run-9");

    // Connectors & Policy Lock
    await client.listConnectors();
    await client.grantConnector("conn-1", { bot_id: "bot-1", tools_allowed: ["issues.read"] });
    await client.revokeConnectorGrant("conn-1", "grant-7");
    await client.getPolicyLock();

    const summary = calls.map((c) => `${c.init?.method ?? "GET"} ${c.url}`);
    expect(summary).toEqual([
      "GET /v1/bots/bot%201",
      "PATCH /v1/bots/bot-1",
      "DELETE /v1/bots/bot-1",
      "GET /v1/bots/bot-1/sessions",
      "POST /v1/bots/bot-1/sessions",
      "GET /v1/sessions/sess-1/messages",
      "GET /v1/sessions/sess-1/messages?after_seq=10&limit=25",
      "POST /v1/sessions/sess-1/messages",
      "GET /v1/runs/run-1",
      "POST /v1/runs/run-1/cancel",
      "GET /v1/approvals",
      "GET /v1/approvals/app-1",
      "GET /v1/usage",
      "GET /v1/budgets",
      "POST /v1/budgets",
      "GET /v1/usage/limits",
      "PUT /v1/usage/limits/fallback",
      "POST /v1/secrets",
      "POST /v1/secrets/sec-1/grants",
      "POST /v1/erasure",
      "POST /v1/sandboxes/sbx-1/lease",
      "DELETE /v1/sandboxes/sbx-1/lease",
      "DELETE /v1/sandboxes/sbx-1/lease?lease_id=lease-9",
      "GET /v1/routines",
      "POST /v1/routines/rtn-1/toggle",
      "POST /v1/routines/rtn-1/trigger",
      "POST /v1/routines/rtn-1/runs/run-9/stop",
      "GET /v1/routines/rtn-1/runs",
      "GET /v1/routines/runs/run-9/receipt",
      "GET /v1/connectors",
      "POST /v1/connectors/conn-1/grants",
      "DELETE /v1/connectors/conn-1/grants/grant-7",
      "GET /v1/policy/lock",
    ]);
  });
});
