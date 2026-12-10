import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { UiSession } from "../../api/types";
import { makePoints } from "../../components/Constellation";
import { AppIntlProvider } from "../../i18n";
import {
  CapsLockHint,
  passwordStrength,
  type Reach,
  ServerStatus,
  StrengthHint,
  useCapsLock,
} from "./LoginExtras";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const SESSION: UiSession = {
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

function chip(reach: Reach, session: UiSession | null): HTMLElement {
  render(
    <AppIntlProvider>
      <ServerStatus reach={reach} session={session} />
    </AppIntlProvider>,
  );
  return screen.getByRole("status");
}

function CapsField(): React.ReactElement {
  const { capsLock, onKey } = useCapsLock();
  return (
    <AppIntlProvider>
      <input aria-label="pw" onKeyDown={onKey} onKeyUp={onKey} />
      {capsLock ? <CapsLockHint /> : null}
    </AppIntlProvider>
  );
}

describe("server chip", () => {
  it("names the address the server listens on", () => {
    const status = chip("up", SESSION);
    expect(status).toHaveTextContent("Server running · local only (127.0.0.1:8081)");
    expect(status).toHaveClass("signin__status--up");
  });

  it("warns when the server is open to the network", () => {
    const status = chip("up", { ...SESSION, listen_addr: "0.0.0.0:8081", listen_exposed: true });
    expect(status).toHaveTextContent("open to your network (0.0.0.0:8081)");
    expect(status).toHaveTextContent(/Bind to 127.0.0.1/);
    expect(status).toHaveClass("signin__status--exposed");
  });

  it("turns red when the server cannot be reached", () => {
    const status = chip("down", null);
    expect(status).toHaveTextContent("Can't reach the server.");
    expect(status).toHaveClass("signin__status--down");
  });

  it("leaves the address out until the server has said it", () => {
    expect(chip("up", null)).toHaveTextContent(/^Server running$/);
  });
});

describe("new password strength", () => {
  it("scores length, variety and obvious guesses", () => {
    expect(passwordStrength("short")).toBe(0);
    expect(passwordStrength("aaaaaaaaaaaa")).toBe(1);
    expect(passwordStrength("chirag-secret-1", "chirag")).toBe(1);
    expect(passwordStrength("mypassword99")).toBe(1);
    expect(passwordStrength("lowercaseonly")).toBe(1);
    expect(passwordStrength("lettersand99")).toBe(2);
    expect(passwordStrength("Correct-Horse-9")).toBe(3);
    expect(passwordStrength("a much longer passphrase")).toBe(3);
  });

  it("says what to do in words, not only with the meter", () => {
    render(
      <AppIntlProvider>
        <StrengthHint password="abc" username="" />
      </AppIntlProvider>,
    );
    expect(screen.getByText("Use at least 10 characters.")).toBeInTheDocument();
  });
});

describe("sign-in helpers", () => {
  it("warns while Caps Lock is on", () => {
    render(<CapsField />);
    const field = screen.getByLabelText("pw");
    fireEvent.keyDown(field, { key: "A", modifierCapsLock: true });
    expect(screen.queryByText("Caps Lock is on")).toBeTruthy();
    fireEvent.keyDown(field, { key: "a", modifierCapsLock: false });
    expect(screen.queryByText("Caps Lock is on")).toBeNull();
  });

  it("lays the chat ring out the same way every time", () => {
    expect(makePoints(40)).toEqual(makePoints(40));
    expect(makePoints(40)).toHaveLength(40);
  });
});
