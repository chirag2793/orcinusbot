import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApiClient } from "../../api/client";
import type { BotEgressRuleRecord, UiSession } from "../../api/types";
import { OrcinusWsClient, type WebSocketLike } from "../../api/wsClient";
import { OrcinusAppProvider } from "../../state/sessionStore";
import { BlockedSites } from "./BlockedSites";

const SESSION: UiSession = {
  authenticated: true,
  edition: "local",
  subject_id: "u1",
  org_id: "org-1",
  display_name: "Owner",
  roles: ["owner"],
  device_id: "d1",
  device_bound: true,
  csrf_token: "csrf",
  expires_at: "2030-01-01T00:00:00Z",
};

const rule = (suffix: string, effect: "allow" | "block"): BotEgressRuleRecord => ({
  bot_id: "bot-1",
  org_id: "org-1",
  suffix,
  effect,
});

function setup(initial: BotEgressRuleRecord[]) {
  const api = createApiClient({ baseUrl: "http://api.test" });
  let rules = [...initial];
  vi.spyOn(api, "listBotEgressRules").mockImplementation(() => Promise.resolve([...rules]));
  const upsert = vi.spyOn(api, "upsertBotEgressRule").mockImplementation((_b, req) => {
    const r = rule(req.domain_suffix, req.effect);
    rules = [...rules.filter((x) => x.suffix !== r.suffix), r];
    return Promise.resolve(r);
  });
  const remove = vi.spyOn(api, "deleteBotEgressRule").mockImplementation((_b, suffix) => {
    rules = rules.filter((x) => x.suffix !== suffix);
    return Promise.resolve();
  });
  const ws = new OrcinusWsClient({
    url: "ws://x",
    webSocketFactory: () => ({ readyState: 0, send() {}, close() {} }) as unknown as WebSocketLike,
  });
  render(
    <OrcinusAppProvider
      apiClient={api}
      wsClient={ws}
      initialSession={SESSION}
      initialPolicyLock={null}
    >
      <BlockedSites botId="bot-1" />
    </OrcinusAppProvider>,
  );
  return { upsert, remove };
}

describe("BlockedSites", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("says everything public is reachable when there are no rules", async () => {
    setup([]);
    expect(await screen.findByText(/all public sites are open/i)).toBeInTheDocument();
  });

  it("blocks a site, normalising a pasted URL to its host", async () => {
    const user = userEvent.setup();
    const { upsert } = setup([]);
    await screen.findByText(/all public sites are open/i);
    await user.type(screen.getByLabelText(/site to block/i), "https://Evil.example.com/path");
    await user.click(screen.getByRole("button", { name: /^block$/i }));
    await waitFor(() => {
      expect(upsert).toHaveBeenCalledWith("bot-1", {
        domain_suffix: "evil.example.com",
        effect: "block",
      });
    });
    expect(await screen.findByText("evil.example.com")).toBeInTheDocument();
  });

  it("unblocks a site", async () => {
    const user = userEvent.setup();
    const { remove } = setup([rule("evil.com", "block")]);
    await user.click(await screen.findByRole("button", { name: /unblock evil\.com/i }));
    await waitFor(() => {
      expect(remove).toHaveBeenCalledWith("bot-1", "evil.com");
    });
  });

  it("warns when an allow rule turns the bot into allow-list mode", async () => {
    setup([rule("example.com", "allow")]);
    expect(await screen.findByText(/only these sites are reachable/i)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /remove example\.com/i })).toBeInTheDocument();
  });
});
