import type * as React from "react";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createApiClient, type FetchLike } from "../../api/client";
import type { PolicyLockState, UiSession } from "../../api/types";
import { UgglaWsClient, type WebSocketFactory, type WebSocketLike } from "../../api/wsClient";
import { formatExplicitTimestamp } from "../../i18n";
import { UgglaAppProvider, useUgglaApp } from "../../state/sessionStore";
import { AuthView, RoleGate } from "./AuthView";

const UNAUTHENTICATED_SESSION: UiSession = {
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
  // A server that signs in with the install token only.
  password_sign_in: false,
};

const AUTHENTICATED_ADMIN_SESSION: UiSession = {
  authenticated: true,
  edition: "hosted",
  subject_id: "00000000-0000-0000-0000-000000000101",
  org_id: "00000000-0000-0000-0000-000000000202",
  display_name: "Ada Lovelace",
  roles: ["admin", "operator"],
  device_id: "dev-macbook-01",
  device_bound: true,
  csrf_token: "csrf-token-123",
  expires_at: "2026-12-07T18:30:00Z",
};

const AUTHENTICATED_VIEWER_SESSION: UiSession = {
  authenticated: true,
  edition: "hosted",
  subject_id: "00000000-0000-0000-0000-000000000102",
  org_id: "00000000-0000-0000-0000-000000000202",
  display_name: "Grace Viewer",
  roles: ["viewer"],
  device_id: "dev-linux-02",
  device_bound: true,
  csrf_token: "csrf-token-456",
  expires_at: "2026-12-07T18:30:00Z",
};

const DEFAULT_POLICY_LOCK: PolicyLockState = {
  lock: {
    disable_local_pc: false,
    disable_chrome_ext: false,
    require_verified_marketplace: false,
    disable_cloud_stt: false,
  },
  settings: {
    local_pc_enabled: true,
    chrome_ext_enabled: true,
    cloud_stt_enabled: false,
  },
};

function createStubWsClient(): UgglaWsClient {
  const socket: WebSocketLike = {
    readyState: 3,
    send: vi.fn(),
    close: vi.fn(),
    onopen: null,
    onclose: null,
    onerror: null,
    onmessage: null,
  };
  const webSocketFactory: WebSocketFactory = () => socket;
  return new UgglaWsClient({ url: "ws://localhost/ws", webSocketFactory });
}

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

function getRequestUrl(input: RequestInfo | URL): string {
  if (typeof input === "string") {
    return input;
  }
  if (input instanceof URL) {
    return input.toString();
  }
  return input.url;
}

describe("AuthView & RoleGate (T006)", () => {
  beforeEach(() => {
    window.localStorage.clear();
    window.sessionStorage.clear();
    window.history.replaceState({}, "", "/auth");
  });

  it("offers only local owner login while SSO is disabled", () => {
    render(
      <UgglaAppProvider
        apiClient={createApiClient({ fetchImpl: vi.fn<FetchLike>() })}
        wsClient={createStubWsClient()}
        initialSession={UNAUTHENTICATED_SESSION}
        initialPolicyLock={DEFAULT_POLICY_LOCK}
      >
        <AuthView />
      </UgglaAppProvider>,
    );

    expect(screen.getByLabelText("Install token")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /sso/i })).not.toBeInTheDocument();
  });

  it("starts hosted OIDC SSO via POST /auth/oidc/start and redirects safely", async () => {
    const user = userEvent.setup();
    const onOidcRedirect = vi.fn();
    const fetchMock = vi.fn<FetchLike>((input, init) => {
      const url = getRequestUrl(input);
      if (url.endsWith("/auth/oidc/start") && init?.method === "POST") {
        return Promise.resolve(
          jsonResponse({
            authorization_url: "https://idp.example.test/authorize?state=xyz",
            state: "xyz",
            code_challenge_method: "S256",
          }),
        );
      }
      return Promise.resolve(jsonResponse({ error: "Not found" }, 404));
    });

    const api = createApiClient({ fetchImpl: fetchMock });
    render(
      <UgglaAppProvider
        apiClient={api}
        wsClient={createStubWsClient()}
        initialSession={UNAUTHENTICATED_SESSION}
        initialPolicyLock={DEFAULT_POLICY_LOCK}
      >
        <AuthView ssoEnabled onOidcRedirect={onOidcRedirect} />
      </UgglaAppProvider>,
    );

    const ssoBtn = screen.getByRole("button", { name: /continue with organization sso/i });
    await user.click(ssoBtn);

    await waitFor(() => {
      expect(onOidcRedirect).toHaveBeenCalledWith("https://idp.example.test/authorize?state=xyz");
    });
    expect(fetchMock).toHaveBeenCalledWith(
      "/auth/oidc/start",
      expect.objectContaining({ method: "POST" }),
    );
  });

  it("rejects unsafe non-http(s) OIDC redirect URLs", async () => {
    const user = userEvent.setup();
    const onOidcRedirect = vi.fn();
    const fetchMock = vi.fn<FetchLike>(() =>
      Promise.resolve(
        jsonResponse({
          authorization_url: "javascript:alert(1)",
          state: "bad",
          code_challenge_method: "S256",
        }),
      ),
    );

    const api = createApiClient({ fetchImpl: fetchMock });
    render(
      <UgglaAppProvider
        apiClient={api}
        wsClient={createStubWsClient()}
        initialSession={UNAUTHENTICATED_SESSION}
        initialPolicyLock={DEFAULT_POLICY_LOCK}
      >
        <AuthView ssoEnabled onOidcRedirect={onOidcRedirect} />
      </UgglaAppProvider>,
    );

    await user.click(screen.getByRole("button", { name: /continue with organization sso/i }));

    await waitFor(() => {
      expect(screen.getByRole("alert")).toBeInTheDocument();
    });
    expect(onOidcRedirect).not.toHaveBeenCalled();
  });

  it("submits local owner login via POST /auth/local/login without persisting token in storage or URL", async () => {
    const user = userEvent.setup();
    const installToken = "uggla-local-secret-canary-98765";

    const fetchMock = vi.fn<FetchLike>((input, init) => {
      const url = getRequestUrl(input);
      if (url.endsWith("/auth/local/login") && init?.method === "POST") {
        expect(init.body).toBe(JSON.stringify({ token: installToken }));
        return Promise.resolve(
          jsonResponse({
            ...AUTHENTICATED_ADMIN_SESSION,
            edition: "local",
            roles: ["owner"],
          }),
        );
      }
      if (url.endsWith("/v1/policy/lock")) {
        return Promise.resolve(jsonResponse(DEFAULT_POLICY_LOCK));
      }
      return Promise.resolve(jsonResponse({ error: "Not found" }, 404));
    });

    const api = createApiClient({ fetchImpl: fetchMock });
    render(
      <UgglaAppProvider
        apiClient={api}
        wsClient={createStubWsClient()}
        initialSession={UNAUTHENTICATED_SESSION}
        initialPolicyLock={DEFAULT_POLICY_LOCK}
      >
        <AuthView />
      </UgglaAppProvider>,
    );

    const tokenInput = screen.getByLabelText("Install token");
    expect(tokenInput).toHaveAttribute("type", "password");

    // Submitting empty token displays validation error and avoids network request
    await user.click(screen.getByRole("button", { name: /^sign in$/i }));
    expect(screen.getByRole("alert")).toBeInTheDocument();
    // Only the server-status check may have gone out; no sign-in request.
    const calls = fetchMock.mock.calls.map(([input]) => getRequestUrl(input));
    expect(calls.every((url) => url.endsWith("/healthz"))).toBe(true);

    await user.type(tokenInput, installToken);
    await user.click(screen.getByRole("button", { name: /^sign in$/i }));

    await waitFor(() => {
      expect(screen.getByText(/device-bound session active/i)).toBeInTheDocument();
    });

    // Security invariant: token must never be persisted in localStorage, sessionStorage, or URL
    for (let i = 0; i < window.localStorage.length; i += 1) {
      const key = window.localStorage.key(i);
      if (key !== null) {
        expect(window.localStorage.getItem(key)).not.toContain(installToken);
      }
    }
    for (let i = 0; i < window.sessionStorage.length; i += 1) {
      const key = window.sessionStorage.key(i);
      if (key !== null) {
        expect(window.sessionStorage.getItem(key)).not.toContain(installToken);
      }
    }
    expect(window.location.href).not.toContain(installToken);
  });

  it("displays device-bound session indicator, org ID, roles, explicit expiry timestamp, and sign out", async () => {
    const user = userEvent.setup();
    const fetchMock = vi.fn<FetchLike>((input, init) => {
      const url = getRequestUrl(input);
      if (url.endsWith("/auth/logout") && init?.method === "POST") {
        return Promise.resolve(jsonResponse({ revoked: true }));
      }
      return Promise.resolve(jsonResponse({ error: "Not found" }, 404));
    });

    const api = createApiClient({ fetchImpl: fetchMock });
    render(
      <UgglaAppProvider
        apiClient={api}
        wsClient={createStubWsClient()}
        initialSession={AUTHENTICATED_ADMIN_SESSION}
        initialPolicyLock={DEFAULT_POLICY_LOCK}
      >
        <AuthView />
      </UgglaAppProvider>,
    );

    expect(screen.getByText(/device-bound session active/i)).toBeInTheDocument();
    expect(screen.getByText(/dev-macbook-01/)).toBeInTheDocument();
    expect(screen.getByText(/00000000-0000-0000-0000-000000000202/)).toBeInTheDocument();
    expect(screen.getByText(/role: admin/i)).toBeInTheDocument();
    expect(screen.getByText(/role: operator/i)).toBeInTheDocument();

    const expectedExpiry = formatExplicitTimestamp(
      AUTHENTICATED_ADMIN_SESSION.expires_at ?? "",
      "UTC",
    );
    expect(screen.getByTestId("session-expiry")).toHaveTextContent(expectedExpiry);

    const signOutBtn = screen.getByTestId("sign-out-button");
    await user.click(signOutBtn);

    await waitFor(() => {
      expect(screen.getByRole("heading", { level: 1, name: /^sign in/i })).toBeInTheDocument();
    });
    expect(fetchMock).toHaveBeenCalledWith(
      "/auth/logout",
      expect.objectContaining({ method: "POST" }),
    );
  });

  it("renders session-expired alert banner when session expires mid-use", async () => {
    const user = userEvent.setup();
    const api401 = createApiClient({
      fetchImpl: vi.fn<FetchLike>(() => Promise.resolve(jsonResponse(UNAUTHENTICATED_SESSION))),
    });

    const { container } = render(
      <UgglaAppProvider
        apiClient={api401}
        wsClient={createStubWsClient()}
        initialSession={AUTHENTICATED_ADMIN_SESSION}
        initialPolicyLock={DEFAULT_POLICY_LOCK}
        loginEnabled
      >
        <AuthViewWithRefreshTest />
      </UgglaAppProvider>,
    );

    expect(screen.queryByTestId("session-expired-banner")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /refresh session state/i }));

    await waitFor(() => {
      expect(screen.getByTestId("session-expired-banner")).toBeInTheDocument();
    });
    expect(screen.getByTestId("session-expired-banner")).toHaveTextContent(
      /your session has expired/i,
    );

    const results = await axe.run(container);
    expect(results.violations).toEqual([]);
  });

  it("gates restricted actions by role and explains insufficient permissions", () => {
    render(
      <UgglaAppProvider
        wsClient={createStubWsClient()}
        initialSession={AUTHENTICATED_VIEWER_SESSION}
        initialPolicyLock={DEFAULT_POLICY_LOCK}
        loginEnabled
      >
        <RoleGate allowedRoles={["owner", "admin"]} actionLabel="manage vault secrets">
          <button type="button">Create Secret</button>
        </RoleGate>
        <AuthView />
      </UgglaAppProvider>,
    );

    expect(screen.queryByRole("button", { name: "Create Secret" })).not.toBeInTheDocument();
    expect(
      screen.getAllByText(/your role \(viewer\) does not permit this action/i).length,
    ).toBeGreaterThanOrEqual(1);
    expect(screen.getByText(/manage vault secrets/i)).toBeInTheDocument();
  });

  it("allows gated content when user holds an allowed role and passes axe", async () => {
    const { container } = render(
      <UgglaAppProvider
        wsClient={createStubWsClient()}
        initialSession={AUTHENTICATED_ADMIN_SESSION}
        initialPolicyLock={DEFAULT_POLICY_LOCK}
        loginEnabled
      >
        <RoleGate allowedRoles={["owner", "admin"]} actionLabel="manage vault secrets">
          <button type="button">Create Secret</button>
        </RoleGate>
        <AuthView />
      </UgglaAppProvider>,
    );

    expect(screen.getByRole("button", { name: "Create Secret" })).toBeInTheDocument();
    const results = await axe.run(container);
    expect(results.violations).toEqual([]);
  });
});

function AuthViewWithRefreshTest(): React.ReactElement {
  const { refreshSession } = useUgglaApp();
  return (
    <div>
      <button
        type="button"
        onClick={() => {
          void refreshSession();
        }}
      >
        Refresh session state
      </button>
      <AuthView />
    </div>
  );
}
