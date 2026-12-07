import { QueryClient } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { OrcinusApiClient } from "../../api/client";
import type {
  BotRecord,
  ConnectorGrantView,
  ConnectorListingView,
  PolicyLockState,
  UiSession,
} from "../../api/types";
import { OrcinusAppProvider } from "../../state/sessionStore";
import { ConnectorsView } from "./ConnectorsView";

beforeAll(() => {
  if (typeof HTMLElement.prototype.scrollIntoView !== "function") {
    HTMLElement.prototype.scrollIntoView = vi.fn();
  }
  if (typeof HTMLElement.prototype.hasPointerCapture !== "function") {
    HTMLElement.prototype.hasPointerCapture = () => false;
  }
  if (typeof HTMLElement.prototype.releasePointerCapture !== "function") {
    HTMLElement.prototype.releasePointerCapture = vi.fn();
  }
});

const TEST_SESSION: UiSession = {
  authenticated: true,
  edition: "hosted",
  subject_id: "11111111-1111-1111-1111-111111111111",
  org_id: "22222222-2222-2222-2222-222222222222",
  display_name: "Ada Lovelace",
  roles: ["admin"],
  device_id: "dev-1",
  device_bound: true,
  csrf_token: "csrf-test-token",
  expires_at: "2026-12-08T00:00:00Z",
};

const UNLOCKED_POLICY: PolicyLockState = {
  lock: {
    disable_local_pc: false,
    disable_chrome_ext: false,
    require_verified_marketplace: false,
    disable_cloud_stt: false,
  },
  settings: {
    local_pc_enabled: true,
    chrome_ext_enabled: true,
    cloud_stt_enabled: true,
  },
};

const LOCKED_MARKETPLACE_POLICY: PolicyLockState = {
  lock: {
    disable_local_pc: false,
    disable_chrome_ext: false,
    require_verified_marketplace: true,
    disable_cloud_stt: false,
  },
  settings: {
    local_pc_enabled: true,
    chrome_ext_enabled: true,
    cloud_stt_enabled: true,
  },
};

const SAMPLE_CONNECTORS: ConnectorListingView[] = [
  {
    id: "conn-verified-1",
    connector_id: "github-enterprise",
    version: "1.4.0",
    publisher: "Orcinus Verified",
    review_status: "verified",
    visibility: "first_party",
    trust: "verified",
    install_state: "connected",
    permissions: ["repo:read", "issues:write"],
    tools: ["get_issue", "create_issue"],
    created_at: "2026-12-01T12:00:00Z",
  },
  {
    id: "conn-unverified-2",
    connector_id: "community-webhook-relay",
    version: "0.3.1",
    publisher: "Community Publisher",
    review_status: "unreviewed",
    visibility: "public",
    trust: "unverified",
    install_state: "installed",
    permissions: ["net:egress"],
    tools: ["send_webhook"],
    created_at: "2026-12-05T15:00:00Z",
  },
];

const SAMPLE_BOTS: BotRecord[] = [
  {
    id: "bot-1111-1111-1111-111111111111",
    org_id: "22222222-2222-2222-2222-222222222222",
    name: "TriageBot",
    owner_subject: "11111111-1111-1111-1111-111111111111",
    config: {},
    state: "active",
    created_at: "2026-12-01T00:00:00Z",
    updated_at: "2026-12-01T00:00:00Z",
  },
];

function renderConnectorsView(
  apiClient: OrcinusApiClient,
  policyLock: PolicyLockState = UNLOCKED_POLICY,
): ReturnType<typeof render> {
  const queryClient = new QueryClient({
    defaultOptions: {
      queries: { retry: false },
    },
  });

  return render(
    <OrcinusAppProvider
      apiClient={apiClient}
      initialSession={TEST_SESSION}
      initialPolicyLock={policyLock}
      queryClient={queryClient}
    >
      <ConnectorsView />
    </OrcinusAppProvider>,
  );
}

describe("ConnectorsView", () => {
  it("lists connectors with permissions, trust badges, review_status, and install_state", async () => {
    const api = new OrcinusApiClient({ csrfToken: "csrf-test" });
    vi.spyOn(api, "listConnectors").mockResolvedValue(SAMPLE_CONNECTORS);
    vi.spyOn(api, "listBots").mockResolvedValue(SAMPLE_BOTS);

    const { container } = renderConnectorsView(api);

    expect(await screen.findByText("github-enterprise")).toBeInTheDocument();
    expect(screen.getByText("community-webhook-relay")).toBeInTheDocument();

    expect(screen.getByText("repo:read")).toBeInTheDocument();
    expect(screen.getByText("issues:write")).toBeInTheDocument();
    expect(screen.getByText("net:egress")).toBeInTheDocument();

    expect(screen.getByText("Verified")).toBeInTheDocument();
    expect(screen.getByText("Unverified")).toBeInTheDocument();
    expect(screen.getByText(/connected/i)).toBeInTheDocument();
    expect(screen.getByText(/installed/i)).toBeInTheDocument();
    expect(screen.getByText(/unreviewed/i)).toBeInTheDocument();

    const axeResults = await axe.run(container);
    expect(axeResults.violations).toEqual([]);
  });

  it("disables unverified connector Grant control with PolicyLockIndicator when require_verified_marketplace is true", async () => {
    const api = new OrcinusApiClient({ csrfToken: "csrf-test" });
    vi.spyOn(api, "listConnectors").mockResolvedValue(SAMPLE_CONNECTORS);
    vi.spyOn(api, "listBots").mockResolvedValue(SAMPLE_BOTS);
    const grantSpy = vi.spyOn(api, "grantConnector");

    const { container } = renderConnectorsView(api, LOCKED_MARKETPLACE_POLICY);

    await screen.findByText("community-webhook-relay");

    const unverifiedCard = screen.getByText("community-webhook-relay").closest("article");
    if (!unverifiedCard) {
      throw new Error("Expected unverified connector card");
    }

    const verifiedCard = screen.getByText("github-enterprise").closest("article");
    if (!verifiedCard) {
      throw new Error("Expected verified connector card");
    }

    // Unverified connector grant button disabled and PolicyLockIndicator displayed
    const lockedGrantButton = within(unverifiedCard).getByRole("button", {
      name: /Grant access/i,
    });
    expect(lockedGrantButton).toBeDisabled();
    expect(within(unverifiedCard).getByText(/Locked by policy:/i)).toBeInTheDocument();
    expect(within(unverifiedCard).getByText(/enforced server-side/i)).toBeInTheDocument();

    // Verified connector grant button remains enabled
    const verifiedGrantButton = within(verifiedCard).getByRole("button", {
      name: /Grant access/i,
    });
    expect(verifiedGrantButton).toBeEnabled();
    expect(grantSpy).not.toHaveBeenCalled();

    const axeResults = await axe.run(container);
    expect(axeResults.violations).toEqual([]);
  });

  it("grants connector access to a bot and revokes via ConfirmDialog", async () => {
    const api = new OrcinusApiClient({ csrfToken: "csrf-test" });
    vi.spyOn(api, "listConnectors").mockResolvedValue(SAMPLE_CONNECTORS);
    vi.spyOn(api, "listBots").mockResolvedValue(SAMPLE_BOTS);

    const grantView: ConnectorGrantView = {
      id: "cgrant-1",
      org_id: "22222222-2222-2222-2222-222222222222",
      install_id: "conn-verified-1",
      bot_id: "bot-1111-1111-1111-111111111111",
      tools_allowed: ["get_issue", "create_issue"],
      granted_by: "11111111-1111-1111-1111-111111111111",
      revoked_at: null,
      created_at: "2026-12-07T10:40:00Z",
    };

    const grantSpy = vi.spyOn(api, "grantConnector").mockResolvedValue(grantView);
    const revokeSpy = vi.spyOn(api, "revokeConnectorGrant").mockResolvedValue(undefined);

    const user = userEvent.setup();
    renderConnectorsView(api);

    await screen.findByText("github-enterprise");

    const verifiedCard = screen.getByText("github-enterprise").closest("article");
    if (!verifiedCard) {
      throw new Error("Expected verified connector card");
    }

    await user.click(within(verifiedCard).getByRole("combobox", { name: /Target bot/i }));
    await user.click(screen.getByRole("option", { name: "TriageBot" }));

    await user.click(within(verifiedCard).getByRole("button", { name: /Grant access/i }));

    await waitFor(() => {
      expect(grantSpy).toHaveBeenCalledWith("conn-verified-1", {
        bot_id: "bot-1111-1111-1111-111111111111",
        tools_allowed: ["get_issue", "create_issue"],
      });
    });

    expect((await screen.findAllByText(/cgrant-1/)).length).toBeGreaterThanOrEqual(1);

    // Revoke requires ConfirmDialog
    await user.click(screen.getByRole("button", { name: /Revoke access/i }));
    expect(revokeSpy).not.toHaveBeenCalled();

    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: /Confirm/i }));

    await waitFor(() => {
      expect(revokeSpy).toHaveBeenCalledWith("conn-verified-1", "cgrant-1");
    });

    expect(await screen.findByText(/Connector grant revoked/i)).toBeInTheDocument();
  });
});
