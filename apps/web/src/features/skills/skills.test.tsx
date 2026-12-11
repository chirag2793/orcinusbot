import { afterEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { createApiClient } from "../../api/client";
import type { BotRecord, SkillProposal, SkillSummary } from "../../api/types";
import { AppIntlProvider } from "../../i18n";
import { UgglaAppProvider } from "../../state/sessionStore";
import { SkillsView } from "./SkillsView";

const BOT = { id: "22222222-2222-4222-8222-222222222222", name: "Researcher" } as BotRecord;
const SKILL: SkillSummary = {
  id: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
  name: "weekly-report",
  versions: [
    { id: "v1", version: 1, digest_hex: "00", created_at: "2026-12-01T09:00:00Z" },
    { id: "v2", version: 2, digest_hex: "11", created_at: "2026-12-05T09:00:00Z" },
  ],
};

function mount(api: ReturnType<typeof createApiClient>): void {
  vi.spyOn(api, "listBots").mockResolvedValue([BOT]);
  render(
    <AppIntlProvider>
      <UgglaAppProvider apiClient={api} initialSession={null} initialPolicyLock={null}>
        <SkillsView />
      </UgglaAppProvider>
    </AppIntlProvider>,
  );
}

afterEach(() => {
  vi.restoreAllMocks();
});

describe("skills", () => {
  it("allows the latest version of a library skill for the bot", async () => {
    const api = createApiClient();
    vi.spyOn(api, "listSkills").mockResolvedValue([SKILL]);
    vi.spyOn(api, "listBotSkills").mockResolvedValue([]);
    vi.spyOn(api, "listSkillProposals").mockResolvedValue([]);
    const allow = vi.spyOn(api, "allowBotSkill").mockResolvedValue(undefined);
    mount(api);

    expect(
      await screen.findByText("No skills yet. Allow one from the library below."),
    ).toBeTruthy();
    expect(screen.getByText("2 versions")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Allow for Researcher" }));
    await waitFor(() => {
      expect(allow).toHaveBeenCalledWith(BOT.id, SKILL.id, "v2");
    });
  });

  it("shows the pinned version and removes a skill", async () => {
    const api = createApiClient();
    vi.spyOn(api, "listSkills").mockResolvedValue([SKILL]);
    vi.spyOn(api, "listBotSkills").mockResolvedValue([
      { skill_id: SKILL.id, name: "weekly-report", version_id: "v1" },
    ]);
    vi.spyOn(api, "listSkillProposals").mockResolvedValue([]);
    const revoke = vi.spyOn(api, "revokeBotSkill").mockResolvedValue(undefined);
    mount(api);

    expect(await screen.findByText("Version 1")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Use latest version (v2)" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    await waitFor(() => {
      expect(revoke).toHaveBeenCalledWith(BOT.id, SKILL.id);
    });
  });

  it("holds a taught skill for approval and shows what it would do", async () => {
    const api = createApiClient();
    const proposal: SkillProposal = {
      id: "p1",
      kind: "teach_skill",
      bot_id: BOT.id,
      tainted: true,
      state: "open",
      created_at: "2026-12-08T09:00:00Z",
      bundle: {
        manifest: { name: "file-expenses", description: "Files an expense" },
        instructions: "1. Open the portal\n2. Click <b>Submit</b>",
      },
    };
    vi.spyOn(api, "listSkills").mockResolvedValue([]);
    vi.spyOn(api, "listBotSkills").mockResolvedValue([]);
    vi.spyOn(api, "listSkillProposals").mockResolvedValue([
      proposal,
      { ...proposal, id: "other", bot_id: "someone-else" },
    ]);
    const decide = vi.spyOn(api, "decideSkillProposal").mockResolvedValue(undefined);
    mount(api);

    expect(await screen.findByText("file-expenses")).toBeTruthy();
    expect(screen.getAllByText("file-expenses")).toHaveLength(1);
    expect(screen.getByText(/Recorded from page content/)).toBeTruthy();
    // Steps are shown as text, never as markup.
    expect(screen.getByText(/Click <b>Submit<\/b>/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Reject" }));
    await waitFor(() => {
      expect(decide).toHaveBeenCalledWith("p1", false);
    });
  });
});
