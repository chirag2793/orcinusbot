import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { createApiClient } from "../../api/client";
import type { BotRecord, MessageView, SessionRecord } from "../../api/types";
import { AppIntlProvider } from "../../i18n";
import { UgglaAppProvider } from "../../state/sessionStore";
import { ConversationPanel, branchPointBefore } from "./ConversationPanel";

const at = (min: number): string => new Date(Date.UTC(2026, 11, 1, 9, min)).toISOString();

function message(seq: number, role: MessageView["role"], min: number): MessageView {
  return {
    id: `m${String(seq)}`,
    seq,
    role,
    content: `m${String(seq)}`,
    tainted: false,
    created_at: at(min),
  };
}

const SESSION: SessionRecord = {
  id: "11111111-1111-4111-8111-111111111111",
  org_id: "22222222-2222-4222-8222-222222222222",
  bot_id: "33333333-3333-4333-8333-333333333333",
  subject_id: "44444444-4444-4444-8444-444444444444",
  title: "Launch",
  created_at: at(0),
};

function bot(id: string, name: string): BotRecord {
  return {
    id,
    org_id: SESSION.org_id,
    name,
    owner_subject: SESSION.subject_id,
    config: {},
    state: "active",
    created_at: at(0),
    updated_at: at(0),
  };
}

const SAGE = bot(SESSION.bot_id, "Sage");
const PLANNER = bot("55555555-5555-4555-8555-555555555555", "Planner");

function mount(api: ReturnType<typeof createApiClient>) {
  const onOpenNew = vi.fn();
  const onClose = vi.fn();
  render(
    <AppIntlProvider>
      <UgglaAppProvider apiClient={api} initialSession={null} initialPolicyLock={null}>
        <ConversationPanel
          session={SESSION}
          bot={SAGE}
          bots={[SAGE, PLANNER]}
          onClose={onClose}
          onOpenNew={onOpenNew}
          onOpenFound={() => true}
        />
      </UgglaAppProvider>
    </AppIntlProvider>,
  );
  return { onOpenNew, onClose };
}

function stubPanel(api: ReturnType<typeof createApiClient>) {
  vi.spyOn(api, "getSessionMemory").mockResolvedValue({
    summary: "We picked March.",
    summary_covers_seq: 40,
    notes: "- Budget 5k",
  });
  vi.spyOn(api, "getBotForecast").mockResolvedValue({
    estimated_micro_eur: 300_000,
    high_micro_eur: 900_000,
    typical_minutes: 12,
    sample_count: 5,
    basis: "history",
  });
  vi.spyOn(api, "getSessionTimeline").mockResolvedValue([
    {
      run_id: "r1",
      state: "completed",
      created_at: at(2),
      finished_at: at(3),
      cost_micro_eur: 100_000,
      approvals: 1,
      paused: false,
    },
  ]);
  vi.spyOn(api, "listMessages").mockResolvedValue([
    message(1, "user", 0),
    message(2, "assistant", 1),
    message(3, "user", 2),
    message(4, "assistant", 3),
  ]);
}

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("branch point", () => {
  it("keeps everything before a run, without the message that started it", () => {
    const msgs = [message(1, "user", 0), message(2, "assistant", 1), message(3, "user", 2)];
    // The run started at minute 2:30, after message 3 asked for it.
    expect(branchPointBefore(msgs, new Date(Date.UTC(2026, 11, 1, 9, 2, 30)).toISOString())).toBe(
      2,
    );
    expect(branchPointBefore(msgs, at(0))).toBeNull();
  });
});

describe("conversation panel (017)", () => {
  it("shows the summary, notes, typical cost and timeline, and saves edited notes", async () => {
    const api = createApiClient();
    stubPanel(api);
    const save = vi.spyOn(api, "putSessionNotes").mockResolvedValue(undefined);
    mount(api);
    expect(await screen.findByDisplayValue("We picked March.")).toBeTruthy();
    expect(screen.getByText(/Stands in for the first 40 messages/)).toBeTruthy();
    expect(
      screen.getByText(/costs about €0\.30 and takes about 12 min, from its last 5 jobs/),
    ).toBeTruthy();
    expect(screen.getByText(/1 approval/)).toBeTruthy();
    fireEvent.change(screen.getByDisplayValue("- Budget 5k"), {
      target: { value: "- Budget 6k" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save notes" }));
    await waitFor(() => {
      expect(save).toHaveBeenCalledWith(SESSION.id, "- Budget 6k");
    });
    expect(await screen.findByText("Notes saved.")).toBeTruthy();
  });

  it("branches from before a run and opens the new conversation", async () => {
    const api = createApiClient();
    stubPanel(api);
    const created = {
      ...SESSION,
      id: "66666666-6666-4666-8666-666666666666",
      title: "Branch of Launch",
    };
    const branch = vi.spyOn(api, "branchSession").mockResolvedValue(created);
    const { onOpenNew, onClose } = mount(api);
    fireEvent.click(await screen.findByRole("button", { name: "Branch from before this" }));
    await waitFor(() => {
      expect(branch).toHaveBeenCalledWith(SESSION.id, 2);
    });
    expect(onOpenNew).toHaveBeenCalledWith(created);
    expect(onClose).toHaveBeenCalled();
  });

  it("finds messages across conversations", async () => {
    const api = createApiClient();
    stubPanel(api);
    const search = vi.spyOn(api, "searchMessages").mockResolvedValue([
      {
        session_id: SESSION.id,
        session_title: "Launch",
        bot_id: SAGE.id,
        seq: 3,
        role: "user",
        snippet: "book the Zurich venue",
        created_at: at(2),
      },
    ]);
    mount(api);
    fireEvent.change(await screen.findByRole("searchbox", { name: "Words to find" }), {
      target: { value: "zurich" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Find" }));
    await waitFor(() => {
      expect(search).toHaveBeenCalledWith("zurich");
    });
    expect(await screen.findByText("book the Zurich venue")).toBeTruthy();
  });
});
