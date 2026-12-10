import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { createApiClient, type FetchLike } from "../../api/client";
import type { LocalPcGrant, PolicyLockState, UiSession } from "../../api/types";
import { UgglaWsClient, type WebSocketLike } from "../../api/wsClient";
import { UgglaAppProvider } from "../../state/sessionStore";
import { FoldersTab } from "./FoldersTab";

const BOT = "00000000-0000-0000-0000-0000000000b1";

const SESSION: UiSession = {
  authenticated: true,
  edition: "local",
  subject_id: "00000000-0000-0000-0000-000000000101",
  org_id: "00000000-0000-0000-0000-000000000202",
  display_name: "Ada",
  roles: ["admin"],
  device_id: "dev-1",
  device_bound: true,
  csrf_token: "csrf-1",
  expires_at: "2026-12-30T18:30:00Z",
};

function policy(enabled: boolean, locked = false): PolicyLockState {
  return {
    lock: {
      disable_local_pc: locked,
      disable_chrome_ext: false,
      require_verified_marketplace: false,
      disable_cloud_stt: false,
    },
    settings: { local_pc_enabled: enabled, chrome_ext_enabled: false, cloud_stt_enabled: false },
  };
}

function stubWs(): UgglaWsClient {
  const socket: WebSocketLike = {
    readyState: 3,
    send: vi.fn(),
    close: vi.fn(),
    onopen: null,
    onclose: null,
    onerror: null,
    onmessage: null,
  };
  return new UgglaWsClient({ url: "ws://localhost/ws", webSocketFactory: () => socket });
}

function urlOf(input: RequestInfo | URL): string {
  return typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
}

function json(body: unknown, status = 200): Promise<Response> {
  return Promise.resolve(
    new Response(status === 204 ? null : JSON.stringify(body), {
      status,
      headers: { "Content-Type": "application/json" },
    }),
  );
}

/** A server holding the bot's folders, answering the folder routes like the real one. */
function folderServer(state: PolicyLockState): {
  fetch: ReturnType<typeof vi.fn<FetchLike>>;
  grants: LocalPcGrant[];
} {
  const grants: LocalPcGrant[] = [
    {
      id: "g1",
      bot_id: BOT,
      canonical_root: "/home/ada/project",
      mode: "read_write",
      revoked_at: null,
      created_at: "2026-12-10T10:00:00Z",
    },
  ];
  const fetch = vi.fn<FetchLike>((input, init) => {
    const url = urlOf(input);
    const method = init?.method ?? "GET";
    if (url.endsWith("/v1/policy/lock")) {
      return json(state);
    }
    if (url.endsWith(`/v1/bots/${BOT}/local-pc/roots`) && method === "GET") {
      return json(grants);
    }
    if (url.endsWith(`/v1/bots/${BOT}/local-pc/roots`) && method === "POST") {
      const body = JSON.parse(typeof init?.body === "string" ? init.body : "{}") as {
        root_path: string;
        mode: LocalPcGrant["mode"];
      };
      const grant: LocalPcGrant = {
        id: `g${String(grants.length + 1)}`,
        bot_id: BOT,
        canonical_root: body.root_path,
        mode: body.mode,
        revoked_at: null,
        created_at: "2026-12-10T11:00:00Z",
      };
      grants.push(grant);
      return json(grant, 201);
    }
    const revoke = /\/local-pc\/roots\/([^/]+)$/.exec(url);
    if (revoke && method === "DELETE") {
      const index = grants.findIndex((g) => g.id === revoke[1]);
      const found = grants[index];
      if (found) {
        grants[index] = { ...found, revoked_at: "2026-12-10T12:00:00Z" };
      }
      return json(null, 204);
    }
    return json({ error: "not found" }, 404);
  });
  return { fetch, grants };
}

function renderTab(state: PolicyLockState, fetch: FetchLike): void {
  render(
    <UgglaAppProvider
      apiClient={createApiClient({ fetchImpl: fetch })}
      wsClient={stubWs()}
      initialSession={SESSION}
      initialPolicyLock={state}
    >
      <FoldersTab botId={BOT} />
    </UgglaAppProvider>,
  );
}

describe("FoldersTab (spec 011 US3)", () => {
  it("points to Settings while sharing folders is off, and asks the server nothing", () => {
    const { fetch } = folderServer(policy(false));
    renderTab(policy(false), fetch);
    expect(screen.getByText(/Turn on Local PC folders in Settings/i)).toBeInTheDocument();
    expect(fetch.mock.calls.some(([input]) => urlOf(input).includes("/local-pc/roots"))).toBe(
      false,
    );
  });

  it("says so when policy forbids sharing", () => {
    const { fetch } = folderServer(policy(true, true));
    renderTab(policy(true, true), fetch);
    expect(screen.getByText(/policy does not allow sharing folders/i)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /share folder/i })).toBeNull();
  });

  it("lists shared folders, shares a new one read only, and stops sharing", async () => {
    const user = userEvent.setup();
    const { fetch, grants } = folderServer(policy(true));
    renderTab(policy(true), fetch);

    expect(await screen.findByText("/home/ada/project")).toBeInTheDocument();
    const list = screen.getByRole("list", { name: /shared folders/i });
    expect(within(list).getByText("Can change files")).toBeInTheDocument();

    await user.type(screen.getByLabelText(/^folder/i), "/home/ada/notes");
    await user.click(screen.getByRole("button", { name: /share folder/i }));
    expect(await screen.findByText("/home/ada/notes")).toBeInTheDocument();
    expect(grants.at(-1)).toMatchObject({ canonical_root: "/home/ada/notes", mode: "read" });

    const stopButtons = screen.getAllByRole("button", { name: /stop sharing/i });
    await user.click(stopButtons[0] as HTMLElement);
    await waitFor(() => {
      expect(screen.queryByText("/home/ada/project")).toBeNull();
    });
    expect(grants[0]?.revoked_at).not.toBeNull();
  });
});
