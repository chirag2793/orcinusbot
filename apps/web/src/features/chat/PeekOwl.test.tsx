import { act, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { PeekOwl } from "./PeekOwl";

function peek(container: HTMLElement): HTMLElement {
  const el = container.querySelector<HTMLElement>(".composer__peek");
  if (!el) throw new Error("no peek");
  return el;
}

describe("PeekOwl", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("stays hidden without a draft and is invisible to assistive technology", () => {
    const { container } = render(<PeekOwl draft="" />);
    expect(peek(container).dataset.visible).toBe("false");
    expect(peek(container).getAttribute("aria-hidden")).toBe("true");
  });

  it("peeks in while there is a draft, watches the typing, then settles", () => {
    vi.useFakeTimers();
    const { container, rerender } = render(<PeekOwl draft="" />);
    rerender(<PeekOwl draft="h" />);
    expect(peek(container).dataset.visible).toBe("true");
    expect(peek(container).dataset.typing).toBe("true");
    act(() => {
      vi.advanceTimersByTime(800);
    });
    expect(peek(container).dataset.typing).toBe("false");
    expect(peek(container).dataset.visible).toBe("true");
  });

  it("does not look like typing for a restored draft, and leaves once it is sent", () => {
    const { container, rerender } = render(<PeekOwl draft="saved draft" />);
    expect(peek(container).dataset.visible).toBe("true");
    expect(peek(container).dataset.typing).toBe("false");
    rerender(<PeekOwl draft="" />);
    expect(peek(container).dataset.visible).toBe("false");
    expect(peek(container).dataset.typing).toBe("false");
  });
});
