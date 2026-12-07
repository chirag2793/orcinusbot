import { expect, test } from "@playwright/test";
import { openApp, navigateViaNav, resetE2eServer } from "./helpers.ts";

test.describe("US3: Live View & Control Lease (T010)", () => {
  test.beforeEach(async ({ request }) => {
    await resetE2eServer(request);
  });

  test("read-only mode blocks input until Take control acquires lease, allows terminal typing, and Hand back releases", async ({
    page,
  }) => {
    await openApp(page);
    await navigateViaNav(page, /live view/i);

    await expect(
      page.getByText(/read-only view\. take control to send keyboard or pointer input\./i),
    ).toBeVisible();

    // Switch to Terminal tab and verify input is disabled/blocked without lease.
    const terminalTab = page.getByRole("tab", { name: /terminal/i });
    await expect(terminalTab).toBeVisible();
    await terminalTab.click();

    const terminalInput = page.getByRole("textbox", { name: /terminal/i });
    if (await terminalInput.count()) {
      await expect(terminalInput).toBeDisabled();
    }

    // Acquire exclusive control lease.
    const takeControlBtn = page.getByRole("button", { name: /take control/i });
    await expect(takeControlBtn).toBeVisible();
    await takeControlBtn.click();

    await expect(page.getByText(/you hold control until/i)).toBeVisible();
    await expect(
      page.getByText(/keyboard and pointer input captured \(active lease\)\./i),
    ).toBeVisible();

    // Terminal typing now succeeds under the active lease.
    if (await terminalInput.count()) {
      await expect(terminalInput).toBeEnabled();
      await terminalInput.fill("ls -la");
      await terminalInput.press("Enter");
      await expect(page.getByText(/executed: ls -la/i)).toBeVisible();
    }

    // Verify server recorded terminal input only while lease was held.
    const stateResp = await page.request.get("/test/state");
    const serverState = (await stateResp.json()) as {
      recordedTerminalInputs: Array<{ text: string }>;
    };
    expect(serverState.recordedTerminalInputs.some((entry) => entry.text.includes("ls -la"))).toBe(
      true,
    );

    // Hand back control and confirm lease is released.
    const handBackBtn = page.getByRole("button", { name: /hand back/i });
    await expect(handBackBtn).toBeVisible();
    await handBackBtn.click();

    await expect(
      page.getByText(/read-only view\. take control to send keyboard or pointer input\./i),
    ).toBeVisible();
  });

  test("handles contested 409 control lease and lease expiry by disabling input", async ({
    page,
    request,
  }) => {
    await resetE2eServer(request);
    await openApp(page);
    await navigateViaNav(page, /live view/i);

    // The page shows the selected bot's computer, which has the bot's id.
    const [bot] = (await (await page.request.get("/v1/bots")).json()) as Array<{ id: string }>;
    const sandboxId = bot?.id ?? "";

    // Competing operator acquires lease first.
    const contestResp = await page.request.post("/test/contest-lease", {
      data: { sandbox_id: sandboxId },
    });
    expect(contestResp.ok()).toBe(true);

    // Attempting to take control yields 409 conflict banner.
    await page.getByRole("button", { name: /take control/i }).click();
    await expect(
      page.getByText(/controlled by .* \(contested\)|control lease is currently held by/i).first(),
    ).toBeVisible();

    // Expire competing lease, then acquire our own, then expire it mid-session.
    await page.request.post("/test/expire-lease", {
      data: { sandbox_id: sandboxId },
    });

    await page.getByRole("button", { name: /take control/i }).click();
    await expect(page.getByText(/you hold control until/i)).toBeVisible();

    await page.request.post("/test/expire-lease", {
      data: { sandbox_id: sandboxId },
    });

    // Attempting terminal or screen action after expiry disables input capture.
    const terminalTab = page.getByRole("tab", { name: /terminal/i });
    await terminalTab.click();
    await expect(page.getByText(/control lease expired|read-only view/i)).toBeVisible();
  });
});
