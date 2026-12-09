import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { AppIntlProvider } from "../i18n";
import { LiveStep } from "../features/chat/LiveStep";
import { applyTheme } from "./themes";

describe("motion hooks", () => {
  it("marks the live step as leaving once the run has ended", () => {
    render(
      <AppIntlProvider>
        <LiveStep steps={[]} avatar={null} leaving onStop={() => {}} />
      </AppIntlProvider>,
    );
    expect(screen.getByRole("status").getAttribute("data-leaving")).toBe("true");
  });

  it("fades colours across a theme change, then stops", () => {
    vi.useFakeTimers();
    const root = document.documentElement;
    applyTheme("light");
    expect(root.classList.contains("theme-fading")).toBe(false);
    applyTheme("dark");
    expect(root.classList.contains("theme-fading")).toBe(true);
    vi.advanceTimersByTime(400);
    expect(root.classList.contains("theme-fading")).toBe(false);
    vi.useRealTimers();
  });
});
