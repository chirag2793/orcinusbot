import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createApiClient, type FetchLike } from "../../api/client";
import type { UiSession } from "../../api/types";
import { OrcinusWsClient, type WebSocketFactory, type WebSocketLike } from "../../api/wsClient";
import { OrcinusAppProvider, useOrcinusApp } from "../../state/sessionStore";
import { AuthView } from "./AuthView";
import { ChangePasswordView } from "./ChangePasswordView";

const SIGNED_OUT: UiSession = {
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
  password_sign_in: true,
};

const FIRST_LOGIN: UiSession = {
  ...SIGNED_OUT,
  authenticated: true,
  display_name: "admin",
  roles: ["owner"],
  csrf_token: "csrf-1",
  password_change_required: true,
};

function stubWs(): OrcinusWsClient {
  const socket: WebSocketLike = {
    readyState: 3,
    send: vi.fn(),
    close: vi.fn(),
    onopen: null,
    onclose: null,
    onerror: null,
    onmessage: null,
  };
  const factory: WebSocketFactory = () => socket;
  return new OrcinusWsClient({ url: "ws://localhost/ws", webSocketFactory: factory });
}

function json(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

function url(input: RequestInfo | URL): string {
  if (typeof input === "string") return input;
  if (input instanceof URL) return input.toString();
  return input.url;
}

function Who(): React.ReactElement {
  const { session } = useOrcinusApp();
  return <p data-testid="who">{session?.password_change_required === true ? "pending" : "done"}</p>;
}

describe("password sign-in", () => {
  beforeEach(() => {
    window.history.replaceState({}, "", "/auth");
  });

  it("signs in with a username and password and reports the pending change", async () => {
    const user = userEvent.setup();
    const fetchMock = vi.fn<FetchLike>((input, init) => {
      if (url(input).endsWith("/auth/password/login") && init?.method === "POST") {
        return Promise.resolve(json(FIRST_LOGIN));
      }
      return Promise.resolve(json({ error: "nope" }, 404));
    });
    render(
      <OrcinusAppProvider
        apiClient={createApiClient({ fetchImpl: fetchMock })}
        wsClient={stubWs()}
        initialSession={SIGNED_OUT}
      >
        <AuthView />
        <Who />
      </OrcinusAppProvider>,
    );

    expect(screen.queryByLabelText(/install token/i)).not.toBeInTheDocument();
    await user.type(screen.getByLabelText(/username/i), "admin");
    await user.type(screen.getByLabelText(/^password/i), "admin");
    await user.click(screen.getByRole("button", { name: /^sign in/i }));

    await waitFor(() => {
      expect(screen.getByTestId("who")).toHaveTextContent("pending");
    });
    const call = fetchMock.mock.calls.find(([i]) => url(i).endsWith("/auth/password/login"));
    expect(JSON.parse(call?.[1]?.body as string)).toEqual({ username: "admin", password: "admin" });
  });

  it("falls back to the install token on request", async () => {
    const user = userEvent.setup();
    render(
      <OrcinusAppProvider
        apiClient={createApiClient({ fetchImpl: vi.fn<FetchLike>() })}
        wsClient={stubWs()}
        initialSession={SIGNED_OUT}
      >
        <AuthView />
      </OrcinusAppProvider>,
    );
    await user.click(screen.getByRole("button", { name: /install token instead/i }));
    expect(screen.getByLabelText(/install token/i)).toBeInTheDocument();
  });

  it("asks for a new password, checks the two match, then clears the requirement", async () => {
    const user = userEvent.setup();
    const fetchMock = vi.fn<FetchLike>((input, init) => {
      if (url(input).endsWith("/auth/password/change") && init?.method === "POST") {
        return Promise.resolve(json({ ...FIRST_LOGIN, password_change_required: false }));
      }
      return Promise.resolve(json({ error: "nope" }, 404));
    });
    render(
      <OrcinusAppProvider
        apiClient={createApiClient({ fetchImpl: fetchMock })}
        wsClient={stubWs()}
        initialSession={FIRST_LOGIN}
      >
        <ChangePasswordView />
        <Who />
      </OrcinusAppProvider>,
    );

    await user.type(screen.getByLabelText(/current password/i), "admin");
    await user.type(screen.getByLabelText(/^new password/i), "a-much-longer-secret");
    await user.type(screen.getByLabelText(/repeat/i), "something-else-entirely");
    await user.click(screen.getByRole("button", { name: /save and continue/i }));
    expect(await screen.findByRole("alert")).toHaveTextContent(/not the same/i);
    expect(fetchMock.mock.calls.some(([i]) => url(i).endsWith("/auth/password/change"))).toBe(
      false,
    );

    await user.clear(screen.getByLabelText(/repeat/i));
    await user.type(screen.getByLabelText(/repeat/i), "a-much-longer-secret");
    await user.click(screen.getByRole("button", { name: /save and continue/i }));
    await waitFor(() => {
      expect(screen.getByTestId("who")).toHaveTextContent("done");
    });
  });

  it("shows the server's reason when the new password is refused", async () => {
    const user = userEvent.setup();
    const fetchMock = vi.fn<FetchLike>(() =>
      Promise.resolve(json({ error: "Use at least 10 characters." }, 422)),
    );
    render(
      <OrcinusAppProvider
        apiClient={createApiClient({ fetchImpl: fetchMock })}
        wsClient={stubWs()}
        initialSession={FIRST_LOGIN}
      >
        <ChangePasswordView />
      </OrcinusAppProvider>,
    );
    await user.type(screen.getByLabelText(/current password/i), "admin");
    await user.type(screen.getByLabelText(/^new password/i), "short");
    await user.type(screen.getByLabelText(/repeat/i), "short");
    await user.click(screen.getByRole("button", { name: /save and continue/i }));
    expect(await screen.findByRole("alert")).toHaveTextContent(/at least 10/i);
  });
});
