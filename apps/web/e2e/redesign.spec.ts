import { expect, test } from "@playwright/test";
import { openApp, resetE2eServer } from "./helpers.ts";

test.describe("Redesign layout (SC-006, SC-007)", () => {
  test.beforeEach(async ({ request }) => {
    await resetE2eServer(request);
  });

  test("keeps the composer on screen at 1366x768", async ({ page }) => {
    await page.setViewportSize({ width: 1366, height: 768 });
    await openApp(page);
    await expect(page.getByRole("textbox", { name: /message input/i })).toBeInViewport({
      ratio: 1,
    });
    await expect(page.getByRole("button", { name: /^send$/i })).toBeInViewport({ ratio: 1 });
    await expect(page.getByRole("button", { name: /navigation menu/i })).toBeHidden();
  });

  test("starts with the menu closed at 360px", async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 780 });
    await openApp(page);
    const nav = page.getByRole("navigation", { name: "Primary" });
    await expect(nav).toBeHidden();
    await expect(page.getByRole("textbox", { name: /message input/i })).toBeInViewport();
    await page.getByRole("button", { name: /open navigation menu/i }).click();
    await expect(nav).toBeVisible();
  });
});
