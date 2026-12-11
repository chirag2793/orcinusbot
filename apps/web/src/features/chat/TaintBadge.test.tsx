import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { AppIntlProvider } from "../../i18n";
import { TaintBadge } from "./TaintBadge";

describe("TaintBadge", () => {
  it("says what untrusted content means, on hover and to screen readers", () => {
    render(
      <AppIntlProvider>
        <TaintBadge />
      </AppIntlProvider>,
    );
    const badge = screen.getByText("Untrusted content").closest(".ui-badge");
    expect(badge).toHaveAttribute("title", expect.stringMatching(/did not follow instructions/));
    expect(badge).toHaveTextContent(/web pages or files/);
  });
});
