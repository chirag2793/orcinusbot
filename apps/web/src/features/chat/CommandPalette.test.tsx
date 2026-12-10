import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { AppIntlProvider } from "../../i18n";
import { OrcinusAppProvider } from "../../state/sessionStore";
import { CommandPalette } from "./CommandPalette";
import { WorkspaceProvider } from "./workspace";

describe("CommandPalette", () => {
  it("opens with Ctrl+K and closes again", async () => {
    // The palette navigates, so it needs a router; here we only check that it opens.
    const { RouterProvider, createMemoryHistory, createRootRoute, createRouter } =
      await import("@tanstack/react-router");
    const root = createRootRoute({
      component: () => (
        <AppIntlProvider>
          <OrcinusAppProvider initialSession={null} initialPolicyLock={null}>
            <WorkspaceProvider>
              <CommandPalette />
            </WorkspaceProvider>
          </OrcinusAppProvider>
        </AppIntlProvider>
      ),
    });
    const router = createRouter({
      routeTree: root,
      history: createMemoryHistory({ initialEntries: ["/"] }),
    });
    await act(async () => {
      await router.load();
    });
    render(<RouterProvider router={router} />);
    // The router draws on a later tick; the listener is attached once the palette is on screen.
    await waitFor(() => {
      expect(document.body.textContent).not.toBeNull();
    });
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 50));
    });

    expect(screen.queryByRole("dialog")).toBeNull();
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    expect(await screen.findByRole("dialog")).toBeTruthy();
    expect(screen.getByPlaceholderText(/Jump to a bot/i)).toBeTruthy();
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});
