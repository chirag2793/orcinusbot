import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createApiClient, type FetchLike } from "../../api/client";
import type { UiSession } from "../../api/types";
import { UgglaWsClient, type WebSocketFactory, type WebSocketLike } from "../../api/wsClient";
import { UgglaAppProvider, useUgglaApp } from "../../state/sessionStore";
import { AuthView } from "./AuthView";
import { ChangePasswordForm } from "./ChangePasswordView";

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
  account_exists: true,
  listen_addr: "127.0.0.1:8081",
  listen_exposed: false,
  server_version: "0.1.0",
};

const FIRST_RUN: UiSession = { ...SIGNED_OUT, account_exists: false };

const SIGNED_IN: UiSession = {
  ...SIGNED_OUT,
  authenticated: true,
  display_name: "chirag",
  roles: ["owner"],
  csrf_token: "csrf-1",
};

function stubWs(): UgglaWsClient {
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
  return new UgglaWsClient({ url: "ws://localhost/ws", webSocketFactory: factory });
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

type Route = (init: RequestInit | undefined) => Response | Promise<Response>;

/** A fake server: `/healthz` answers ok unless overridden; other paths 404. */
function server(routes: Record<string, Route>): ReturnType<typeof vi.fn<FetchLike>> {
  return vi.fn<FetchLike>((input, init) => {
    const path = new URL(url(input), "http://localhost").pathname;
    const route = routes[path];
    if (route) {
      return Promise.resolve(route(init));
    }
    if (path === "/healthz") {
      return Promise.resolve(json({ status: "ok" }));
    }
    if (path === "/v1/policy/lock") {
      return Promise.resolve(json({ locked: false }));
    }
    return Promise.resolve(json({ error: "Not found" }, 404));
  });
}

function Who(): React.ReactElement {
  const { session } = useUgglaApp();
  return <p data-testid="who">{session?.authenticated ? session.display_name : "nobody"}</p>;
}

function show(fetchMock: FetchLike, session: UiSession | null): ReturnType<typeof render> {
  return render(
    <UgglaAppProvider
      apiClient={createApiClient({ fetchImpl: fetchMock })}
      wsClient={stubWs()}
      {...(session === null ? { loginEnabled: true } : { initialSession: session })}
    >
      <AuthView />
      <Who />
    </UgglaAppProvider>,
  );
}

function body(fetchMock: ReturnType<typeof vi.fn<FetchLike>>, path: string): unknown {
  const call = fetchMock.mock.calls.find(([input]) => url(input).endsWith(path));
  return JSON.parse((call?.[1]?.body as string | undefined) ?? "null");
}

beforeEach(() => {
  window.history.replaceState({}, "", "/auth");
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("sign in (an account exists)", () => {
  it("shows only the sign-in card, with no default credentials and no first-run form", async () => {
    show(server({}), SIGNED_OUT);
    expect(screen.getByRole("heading", { level: 1, name: "Sign in" })).toBeInTheDocument();
    expect(screen.getByText("Welcome back to Uggla.")).toBeInTheDocument();
    expect(screen.queryByText(/create your admin account/i)).not.toBeInTheDocument();
    expect(screen.queryByText(/first time here/i)).not.toBeInTheDocument();
    expect(document.body.textContent).not.toMatch(/admin and admin|admin \/ admin/i);
    expect(await screen.findByRole("status", { name: "" })).toHaveTextContent(
      "Server running · local only (127.0.0.1:8081)",
    );
    expect(screen.getByText("Uggla v0.1.0 · Data stays on this computer")).toBeInTheDocument();
  });

  it("signs in with Enter, showing a busy button while the request runs", async () => {
    const user = userEvent.setup();
    let finish: (r: Response) => void = () => undefined;
    const fetchMock = server({
      "/auth/password/login": () =>
        new Promise<Response>((resolve) => {
          finish = resolve;
        }),
    });
    show(fetchMock, SIGNED_OUT);
    await user.type(screen.getByLabelText("Username"), "chirag");
    await user.type(screen.getByLabelText("Password"), "a-long-new-password{Enter}");

    const busy = await screen.findByRole("button", { name: /signing in/i });
    expect(busy).toBeDisabled();
    expect(busy).toHaveAttribute("aria-busy", "true");
    expect(body(fetchMock, "/auth/password/login")).toEqual({
      username: "chirag",
      password: "a-long-new-password",
    });
    await act(async () => {
      finish(json(SIGNED_IN));
      await Promise.resolve();
    });
    await waitFor(() => {
      expect(screen.getByTestId("who")).toHaveTextContent("chirag");
    });
  });

  it("announces a failed sign-in and ties it to the fields", async () => {
    const user = userEvent.setup();
    show(
      server({
        "/auth/password/login": () => json({ error: "Wrong username or password." }, 401),
      }),
      SIGNED_OUT,
    );
    await user.type(screen.getByLabelText("Username"), "chirag");
    await user.type(screen.getByLabelText("Password"), "nope{Enter}");
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Wrong username or password.");
    expect(alert).toHaveAttribute("aria-live", "assertive");
    for (const label of ["Username", "Password"]) {
      const field = screen.getByLabelText(label);
      expect(field).toHaveAttribute("aria-invalid", "true");
      expect(field.getAttribute("aria-describedby")).toContain(alert.id);
    }
    // A wrong password is not an expired session.
    expect(screen.queryByTestId("session-expired-banner")).not.toBeInTheDocument();
  });

  it("asks for both fields before sending anything", async () => {
    const user = userEvent.setup();
    const fetchMock = server({});
    show(fetchMock, SIGNED_OUT);
    await user.click(screen.getByRole("button", { name: "Sign in" }));
    expect(screen.getByRole("alert")).toHaveTextContent("Enter your username and password.");
    expect(fetchMock.mock.calls.some(([i]) => url(i).includes("/auth/password"))).toBe(false);
  });

  it("shows and hides the password with a pressed toggle", async () => {
    const user = userEvent.setup();
    show(server({}), SIGNED_OUT);
    const field = screen.getByLabelText("Password");
    const toggle = screen.getByRole("button", { name: "Show password" });
    expect(field).toHaveAttribute("type", "password");
    expect(toggle).toHaveAttribute("aria-pressed", "false");
    await user.click(toggle);
    expect(field).toHaveAttribute("type", "text");
    expect(toggle).toHaveAttribute("aria-pressed", "true");
  });

  it("tabs through username, password, toggle, forgot, sign in, install token", async () => {
    const user = userEvent.setup();
    show(server({}), SIGNED_OUT);
    screen.getByLabelText("Username").focus();
    const order = [
      screen.getByLabelText("Password"),
      screen.getByRole("button", { name: "Show password" }),
      screen.getByRole("button", { name: "Forgot password?" }),
      screen.getByRole("button", { name: "Sign in" }),
      screen.getByRole("button", { name: /use the install token/i }),
    ];
    for (const next of order) {
      await user.tab();
      expect(document.activeElement).toBe(next);
    }
  });

  it("sends a forgotten password to the install-token sign-in", async () => {
    const user = userEvent.setup();
    const fetchMock = server({ "/auth/local/login": () => json(SIGNED_IN) });
    show(fetchMock, SIGNED_OUT);
    await user.click(screen.getByRole("button", { name: "Forgot password?" }));
    expect(
      screen.getByRole("heading", { level: 1, name: "Sign in with the install token" }),
    ).toBeInTheDocument();
    const token = screen.getByLabelText("Install token");
    await waitFor(() => {
      expect(document.activeElement).toBe(token);
    });
    await user.type(token, "the-install-token{Enter}");
    await waitFor(() => {
      expect(screen.getByTestId("who")).toHaveTextContent("chirag");
    });
    expect(body(fetchMock, "/auth/local/login")).toEqual({ token: "the-install-token" });
  });

  it("can go back from the token to username and password", async () => {
    const user = userEvent.setup();
    show(server({}), SIGNED_OUT);
    await user.click(screen.getByRole("button", { name: /use the install token/i }));
    await user.click(screen.getByRole("button", { name: "Back to username and password" }));
    expect(screen.getByLabelText("Username")).toBeInTheDocument();
  });

  it("keeps the approval example away from screen readers and the keyboard", () => {
    const { container } = show(server({}), SIGNED_OUT);
    const queue = container.querySelector(".signin__queue");
    expect(queue).toHaveAttribute("aria-hidden", "true");
    for (const button of queue?.querySelectorAll("button") ?? []) {
      expect(button).toHaveAttribute("tabindex", "-1");
    }
    expect(container.querySelector(".signin__ring")).toHaveAttribute("aria-hidden", "true");
  });

  it("passes axe", async () => {
    const { container } = show(server({}), SIGNED_OUT);
    await screen.findByText(/local only/);
    const results = await axe.run(container);
    expect(results.violations).toEqual([]);
  });
});

describe("first run (no account yet)", () => {
  it("shows only the setup card, never 'Welcome back'", () => {
    show(server({}), FIRST_RUN);
    expect(
      screen.getByRole("heading", { level: 1, name: "Create your admin account" }),
    ).toBeInTheDocument();
    expect(screen.queryByText("Welcome back to Uggla.")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Forgot password?" })).not.toBeInTheDocument();
    expect(screen.getByLabelText("Install token")).toBeInTheDocument();
    expect(screen.getByLabelText("Confirm password")).toBeInTheDocument();
  });

  it("creates the account with the install token and signs in", async () => {
    const user = userEvent.setup();
    const fetchMock = server({ "/auth/setup": () => json(SIGNED_IN) });
    show(fetchMock, FIRST_RUN);
    await user.type(screen.getByLabelText("Install token"), " printed-token ");
    await user.type(screen.getByLabelText("Username"), "chirag");
    await user.type(screen.getByLabelText("Password"), "Correct-Horse-9");
    expect(screen.getByText("Strong.")).toBeInTheDocument();
    await user.type(screen.getByLabelText("Confirm password"), "Correct-Horse-9{Enter}");
    await waitFor(() => {
      expect(screen.getByTestId("who")).toHaveTextContent("chirag");
    });
    expect(body(fetchMock, "/auth/setup")).toEqual({
      token: "printed-token",
      username: "chirag",
      password: "Correct-Horse-9",
    });
  });

  it("needs the install token before anything is sent", async () => {
    const user = userEvent.setup();
    const fetchMock = server({});
    show(fetchMock, FIRST_RUN);
    await user.type(screen.getByLabelText("Username"), "chirag");
    await user.click(screen.getByRole("button", { name: "Create account" }));
    expect(screen.getByRole("alert")).toHaveTextContent("Enter the install token.");
    expect(screen.getByLabelText("Install token")).toHaveAttribute("aria-invalid", "true");
    expect(fetchMock.mock.calls.some(([i]) => url(i).endsWith("/auth/setup"))).toBe(false);
  });

  it("checks the two passwords match", async () => {
    const user = userEvent.setup();
    const fetchMock = server({});
    show(fetchMock, FIRST_RUN);
    await user.type(screen.getByLabelText("Install token"), "t");
    await user.type(screen.getByLabelText("Username"), "chirag");
    await user.type(screen.getByLabelText("Password"), "Correct-Horse-9");
    await user.type(screen.getByLabelText("Confirm password"), "Correct-Horse-8{Enter}");
    expect(screen.getByRole("alert")).toHaveTextContent("The two passwords are not the same.");
    expect(screen.getByLabelText("Confirm password")).toHaveAttribute("aria-invalid", "true");
    expect(fetchMock.mock.calls.some(([i]) => url(i).endsWith("/auth/setup"))).toBe(false);
  });

  it("marks the token when the server refuses it", async () => {
    const user = userEvent.setup();
    show(
      server({
        "/auth/setup": () => json({ error: "That install token is not right." }, 401),
      }),
      FIRST_RUN,
    );
    await user.type(screen.getByLabelText("Install token"), "guess");
    await user.type(screen.getByLabelText("Username"), "chirag");
    await user.type(screen.getByLabelText("Password"), "Correct-Horse-9");
    await user.type(screen.getByLabelText("Confirm password"), "Correct-Horse-9{Enter}");
    expect(await screen.findByRole("alert")).toHaveTextContent("That install token is not right.");
    expect(screen.getByLabelText("Install token")).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByLabelText("Password")).not.toHaveAttribute("aria-invalid");
  });

  it("switches to sign-in when someone else created the account first", async () => {
    const user = userEvent.setup();
    show(
      server({
        "/auth/setup": () => json({ error: "An account already exists. Sign in instead." }, 409),
        "/auth/session": () => json(SIGNED_OUT),
      }),
      FIRST_RUN,
    );
    await user.type(screen.getByLabelText("Install token"), "t");
    await user.type(screen.getByLabelText("Username"), "chirag");
    await user.type(screen.getByLabelText("Password"), "Correct-Horse-9");
    await user.type(screen.getByLabelText("Confirm password"), "Correct-Horse-9{Enter}");
    expect(await screen.findByRole("heading", { level: 1, name: "Sign in" })).toBeInTheDocument();
  });

  it("passes axe", async () => {
    const { container } = show(server({}), FIRST_RUN);
    await screen.findByText(/local only/);
    const results = await axe.run(container);
    expect(results.violations).toEqual([]);
  });
});

describe("server unreachable", () => {
  it("shows a red chip, then learns the account state once the server is back", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    let up = false;
    const fetchMock = server({
      "/healthz": () => (up ? json({ status: "ok" }) : json({ error: "down" }, 503)),
      "/auth/session": () => (up ? json(FIRST_RUN) : json({ error: "down" }, 503)),
    });
    const { container } = show(fetchMock, null);
    expect(await screen.findByText("Can't reach the server.")).toBeInTheDocument();
    expect(container.querySelector(".signin__status--down")).not.toBeNull();
    // Until the server answers, the usual sign-in form is offered.
    expect(screen.getByLabelText("Username")).toBeInTheDocument();
    expect((await axe.run(container)).violations).toEqual([]);

    up = true;
    await act(async () => {
      await vi.advanceTimersByTimeAsync(5000);
    });
    expect(
      await screen.findByRole("heading", { level: 1, name: "Create your admin account" }),
    ).toBeInTheDocument();
    expect(screen.getByText(/local only/)).toBeInTheDocument();
  });

  it("warns in the chip when the server is open to the network", async () => {
    show(server({}), { ...SIGNED_OUT, listen_addr: "0.0.0.0:8081", listen_exposed: true });
    expect(await screen.findByText(/open to your network \(0\.0\.0\.0:8081\)/)).toBeInTheDocument();
  });
});

describe("changing the password from the account page", () => {
  function Form(fetchMock: FetchLike): ReturnType<typeof render> {
    return render(
      <UgglaAppProvider
        apiClient={createApiClient({ fetchImpl: fetchMock })}
        wsClient={stubWs()}
        initialSession={SIGNED_IN}
      >
        <ChangePasswordForm />
      </UgglaAppProvider>,
    );
  }

  it("checks the two match, then saves", async () => {
    const user = userEvent.setup();
    const fetchMock = server({ "/auth/password/change": () => json(SIGNED_IN) });
    Form(fetchMock);
    await user.type(screen.getByLabelText(/current password/i), "a-long-new-password");
    await user.type(screen.getByLabelText(/^new password/i), "another-long-password");
    await user.type(screen.getByLabelText(/repeat/i), "another-long-passwort");
    await user.click(screen.getByRole("button", { name: /save new password/i }));
    expect(screen.getByRole("alert")).toHaveTextContent(/not the same/i);

    await user.clear(screen.getByLabelText(/repeat/i));
    await user.type(screen.getByLabelText(/repeat/i), "another-long-password");
    await user.click(screen.getByRole("button", { name: /save new password/i }));
    expect(await screen.findByText("New password saved.")).toBeInTheDocument();
    expect(body(fetchMock, "/auth/password/change")).toEqual({
      current_password: "a-long-new-password",
      new_password: "another-long-password",
    });
  });

  it("shows the server's reason when the new password is refused", async () => {
    const user = userEvent.setup();
    Form(
      server({
        "/auth/password/change": () => json({ error: "That password is too easy to guess." }, 422),
      }),
    );
    await user.type(screen.getByLabelText(/current password/i), "a-long-new-password");
    await user.type(screen.getByLabelText(/^new password/i), "adminadmin1");
    await user.type(screen.getByLabelText(/repeat/i), "adminadmin1");
    await user.click(screen.getByRole("button", { name: /save new password/i }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "That password is too easy to guess.",
    );
  });
});
