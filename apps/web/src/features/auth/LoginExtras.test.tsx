import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { createApiClient } from "../../api/client";
import { makePoints } from "../../components/Constellation";
import { AppIntlProvider } from "../../i18n";
import { CapsLockHint, LoginDemo, ServerStatus, useCapsLock } from "./LoginExtras";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

function CapsField(): React.ReactElement {
  const { capsLock, onKey } = useCapsLock();
  return (
    <AppIntlProvider>
      <input aria-label="pw" onKeyDown={onKey} onKeyUp={onKey} />
      {capsLock ? <CapsLockHint /> : null}
    </AppIntlProvider>
  );
}

describe("sign-in helpers", () => {
  it("says when the server answers", async () => {
    const api = createApiClient();
    vi.spyOn(api, "getHealth").mockResolvedValue({ status: "ok" });
    render(
      <AppIntlProvider>
        <ServerStatus api={api} />
      </AppIntlProvider>,
    );
    expect(await screen.findByText("Server is running on this computer")).toBeTruthy();
  });

  it("says when the server cannot be reached", async () => {
    const api = createApiClient();
    vi.spyOn(api, "getHealth").mockRejectedValue(new Error("offline"));
    render(
      <AppIntlProvider>
        <ServerStatus api={api} />
      </AppIntlProvider>,
    );
    expect(await screen.findByText(/Can't reach the server/)).toBeTruthy();
  });

  it("warns while Caps Lock is on", () => {
    render(<CapsField />);
    const field = screen.getByLabelText("pw");
    fireEvent.keyDown(field, { key: "A", modifierCapsLock: true });
    expect(screen.queryByText("Caps Lock is on")).toBeTruthy();
    fireEvent.keyDown(field, { key: "a", modifierCapsLock: false });
    expect(screen.queryByText("Caps Lock is on")).toBeNull();
  });

  it("hides the demo conversation from screen readers", () => {
    const { container } = render(
      <AppIntlProvider>
        <LoginDemo />
      </AppIntlProvider>,
    );
    expect(container.querySelector(".login-demo")?.getAttribute("aria-hidden")).toBe("true");
  });

  it("lays the ring out the same way every time", () => {
    expect(makePoints(40)).toEqual(makePoints(40));
    expect(makePoints(40)).toHaveLength(40);
  });
});
