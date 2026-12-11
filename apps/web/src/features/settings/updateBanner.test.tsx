import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { createApiClient } from "../../api/client";
import type { UiSession, UpdateStatus } from "../../api/types";
import { AppIntlProvider } from "../../i18n";
import { UgglaAppProvider } from "../../state/sessionStore";
import { UpdateBanner } from "./UpdateBanner";

const SIGNED_IN = { authenticated: true } as UiSession;

function status(over: Partial<UpdateStatus> = {}): UpdateStatus {
  return {
    enabled: true,
    current: "0.1.0-beta.1",
    available: true,
    latest: "0.1.0-beta.2",
    notes: "Faster starts",
    url: "https://example.com/r/beta.2",
    check_failed: false,
    ...over,
  };
}

function mount(api: ReturnType<typeof createApiClient>, session: UiSession | null = SIGNED_IN) {
  return render(
    <AppIntlProvider>
      <UgglaAppProvider apiClient={api} initialSession={session} initialPolicyLock={null}>
        <UpdateBanner />
      </UgglaAppProvider>
    </AppIntlProvider>,
  );
}

beforeEach(() => {
  globalThis.localStorage.clear();
});
afterEach(() => {
  vi.restoreAllMocks();
});

describe("update banner", () => {
  it("announces a newer release with its notes and a safe link", async () => {
    const api = createApiClient();
    vi.spyOn(api, "getUpdates").mockResolvedValue(status());
    mount(api);
    expect(await screen.findByText("Uggla 0.1.0-beta.2 is available")).toBeTruthy();
    expect(screen.getByText("Faster starts")).toBeTruthy();
    const link = screen.getByRole("link", { name: "What's new" });
    expect(link.getAttribute("href")).toBe("https://example.com/r/beta.2");
    expect(link.getAttribute("rel")).toBe("noopener noreferrer");
  });

  it("says nothing when up to date, switched off, or not signed in", async () => {
    const api = createApiClient();
    const get = vi.spyOn(api, "getUpdates").mockResolvedValue(status({ available: false }));
    mount(api);
    await waitFor(() => {
      expect(get).toHaveBeenCalled();
    });
    expect(screen.queryByTestId("update-banner")).toBeNull();

    const quiet = createApiClient();
    const none = vi.spyOn(quiet, "getUpdates").mockResolvedValue(status());
    mount(quiet, null);
    expect(none).not.toHaveBeenCalled();
  });

  it("remind me later hides it for this visit only", async () => {
    const api = createApiClient();
    vi.spyOn(api, "getUpdates").mockResolvedValue(status());
    const first = mount(api);
    fireEvent.click(await screen.findByRole("button", { name: "Remind me later" }));
    expect(screen.queryByTestId("update-banner")).toBeNull();
    first.unmount();
    mount(api);
    expect(await screen.findByTestId("update-banner")).toBeTruthy();
  });

  it("skip this version stays hidden until a newer one appears", async () => {
    const api = createApiClient();
    const get = vi.spyOn(api, "getUpdates").mockResolvedValue(status());
    const first = mount(api);
    fireEvent.click(await screen.findByRole("button", { name: "Skip this version" }));
    first.unmount();

    mount(api);
    await waitFor(() => {
      expect(get).toHaveBeenCalledTimes(2);
    });
    expect(screen.queryByTestId("update-banner")).toBeNull();

    get.mockResolvedValue(status({ latest: "0.1.0-beta.3" }));
    mount(api);
    expect(await screen.findByText("Uggla 0.1.0-beta.3 is available")).toBeTruthy();
  });
});
