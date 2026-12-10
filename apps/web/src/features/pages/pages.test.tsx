import { afterEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { createApiClient } from "../../api/client";
import type { PageSummary, PageView } from "../../api/types";
import { AppIntlProvider } from "../../i18n";
import { OrcinusAppProvider } from "../../state/sessionStore";
import { PagesView } from "./PagesView";

function summary(over: Partial<PageSummary> = {}): PageSummary {
  return {
    id: "11111111-1111-4111-8111-111111111111",
    bot_id: "22222222-2222-4222-8222-222222222222",
    bot_name: "Researcher",
    slug: "weekly",
    title: "Weekly report",
    version: 3,
    tainted: false,
    created_at: "2026-12-01T09:00:00Z",
    updated_at: "2026-12-08T09:00:00Z",
    ...over,
  };
}

function mount(api: ReturnType<typeof createApiClient>): void {
  render(
    <AppIntlProvider>
      <OrcinusAppProvider apiClient={api} initialSession={null} initialPolicyLock={null}>
        <PagesView />
      </OrcinusAppProvider>
    </AppIntlProvider>,
  );
}

afterEach(() => {
  vi.restoreAllMocks();
});

describe("pages", () => {
  it("says so when no bot has written a page", async () => {
    const api = createApiClient();
    vi.spyOn(api, "listPages").mockResolvedValue([]);
    mount(api);
    expect(await screen.findByText(/No pages yet/)).toBeTruthy();
  });

  it("lists pages with their bot and version, and reads one as safe text", async () => {
    const api = createApiClient();
    vi.spyOn(api, "listPages").mockResolvedValue([summary()]);
    const view: PageView = {
      ...summary({ tainted: true }),
      content: "# Week 3\n\nAll quiet.\n\n<script>alert(1)</script>",
    };
    vi.spyOn(api, "getPage").mockResolvedValue(view);
    mount(api);

    fireEvent.click(await screen.findByRole("button", { name: /Weekly report/ }));
    expect(await screen.findByText("All quiet.")).toBeTruthy();
    expect(screen.getByText(/Researcher · v3/)).toBeTruthy();
    expect(screen.getByText(/Written after reading untrusted content/)).toBeTruthy();
    expect(document.querySelector("script")).toBeNull();
  });

  it("deletes a page and refreshes the list", async () => {
    const api = createApiClient();
    const list = vi.spyOn(api, "listPages").mockResolvedValue([summary()]);
    vi.spyOn(api, "getPage").mockResolvedValue({ ...summary(), content: "x" });
    const del = vi.spyOn(api, "deletePage").mockResolvedValue(undefined);
    mount(api);

    fireEvent.click(await screen.findByRole("button", { name: /Weekly report/ }));
    fireEvent.click(await screen.findByRole("button", { name: "Delete" }));
    await waitFor(() => {
      expect(del).toHaveBeenCalledWith(summary().id);
    });
    await waitFor(() => {
      expect(list).toHaveBeenCalledTimes(2);
    });
  });
});
