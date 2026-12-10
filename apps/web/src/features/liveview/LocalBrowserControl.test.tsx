import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApiClient } from "../../api/client";
import type { LocalBrowserStatus, UiSession } from "../../api/types";
import { UgglaWsClient, type WebSocketLike } from "../../api/wsClient";
import { UgglaAppProvider } from "../../state/sessionStore";
import { LocalBrowserControl } from "./LocalBrowserControl";

const SESSION: UiSession = {
  authenticated: true,
  edition: "local",
  subject_id: "u1",
  org_id: "org-1",
  display_name: "Owner",
  roles: ["owner"],
  device_id: "d1",
  device_bound: true,
  csrf_token: "csrf",
  expires_at: "2030-01-01T00:00:00Z",
};

const off = (available = true): LocalBrowserStatus => ({
  available,
  active: false,
  expires_at: null,
  browser: available ? "google-chrome" : null,
});
const on: LocalBrowserStatus = {
  available: true,
  active: true,
  expires_at: "2030-01-01T10:30:00Z",
  browser: "google-chrome",
};

function setup(initial: LocalBrowserStatus) {
  const api = createApiClient({ baseUrl: "http://api.test" });
  vi.spyOn(api, "getLocalBrowser").mockResolvedValue(initial);
  const enable = vi.spyOn(api, "enableLocalBrowser").mockResolvedValue(on);
  const revoke = vi.spyOn(api, "revokeLocalBrowser").mockResolvedValue();
  const focus = vi.spyOn(api, "focusLocalBrowser").mockResolvedValue({ shown: false });
  const ws = new UgglaWsClient({
    url: "ws://x",
    webSocketFactory: () => ({ readyState: 0, send() {}, close() {} }) as unknown as WebSocketLike,
  });
  render(
    <UgglaAppProvider
      apiClient={api}
      wsClient={ws}
      initialSession={SESSION}
      initialPolicyLock={null}
    >
      <LocalBrowserControl botId="bot-1" />
    </UgglaAppProvider>,
  );
  return { enable, revoke, focus };
}

describe("LocalBrowserControl", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("is off by default and explains what turning it on means before it can be turned on", async () => {
    const { enable } = setup(off());
    expect(await screen.findByText(/its own profile/i)).toBeInTheDocument();
    expect(screen.getByText(/never your private network/i)).toBeInTheDocument();
    expect(enable).not.toHaveBeenCalled();
  });

  it("turns on only after an explicit click, for a limited time", async () => {
    const user = userEvent.setup();
    const { enable } = setup(off());
    await user.click(await screen.findByRole("button", { name: /turn on for 1 hour/i }));
    await waitFor(() => {
      expect(enable).toHaveBeenCalledWith("bot-1", 60);
    });
    expect(await screen.findByText(/on until/i)).toBeInTheDocument();
  });

  it("shows a stop button while on, and stops at once", async () => {
    const user = userEvent.setup();
    const { revoke } = setup(on);
    await user.click(await screen.findByRole("button", { name: /stop and close/i }));
    await waitFor(() => {
      expect(revoke).toHaveBeenCalledWith("bot-1");
    });
    expect(await screen.findByRole("button", { name: /turn on for 1 hour/i })).toBeInTheDocument();
  });

  it("brings the window forward on request, and says when it has not opened yet", async () => {
    const user = userEvent.setup();
    const { focus } = setup(on);
    await user.click(await screen.findByRole("button", { name: /show window/i }));
    await waitFor(() => {
      expect(focus).toHaveBeenCalledWith("bot-1");
    });
    expect(await screen.findByRole("status")).toHaveTextContent(/visits its first page/i);
  });

  it("says what to do when no browser is installed, and offers no turn-on button", async () => {
    setup(off(false));
    expect(await screen.findByText(/UGGLA_LOCAL_BROWSER_BIN/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /turn on/i })).not.toBeInTheDocument();
  });
});
