import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { createApiClient } from "../../api/client";
import type { BackgroundTask, RunActivity } from "../../api/types";
import { AppIntlProvider } from "../../i18n";
import { UgglaAppProvider } from "../../state/sessionStore";
import { BackgroundTasks, JobResults, formatCost } from "./BackgroundTasks";
import { jobNotificationsEnabled, notifyJob, setJobNotifications } from "./notify";

const SESSION = "11111111-1111-4111-8111-111111111111";

function task(over: Partial<BackgroundTask> = {}): BackgroundTask {
  return {
    run_id: "22222222-2222-4222-8222-222222222222",
    bot_id: "33333333-3333-4333-8333-333333333333",
    bot_name: "Researcher",
    kind: "task",
    title: "Compare suppliers",
    instructions: "TASK compare",
    state: "running",
    tainted: false,
    created_at: new Date(Date.now() - 60 * 60_000).toISOString(),
    finished_at: null,
    task_session_id: "44444444-4444-4444-8444-444444444444",
    waiting: false,
    paused: false,
    stalled: false,
    last_progress_at: new Date(Date.now() - 5_000).toISOString(),
    cost_micro_eur: 0,
    ...over,
  };
}

function mount(api: ReturnType<typeof createApiClient>) {
  render(
    <AppIntlProvider>
      <UgglaAppProvider apiClient={api} initialSession={null} initialPolicyLock={null}>
        <BackgroundTasks
          sessionId={SESSION}
          refreshKey="a"
          onFinished={vi.fn()}
          onTasks={vi.fn()}
        />
      </UgglaAppProvider>
    </AppIntlProvider>,
  );
}

async function openList(): Promise<void> {
  fireEvent.click(await screen.findByRole("button", { name: /running in the background/ }));
}

// jsdom here has no usable localStorage, so give the notification setting a small in-memory one.
const memory = new Map<string, string>();
Object.defineProperty(window, "localStorage", {
  configurable: true,
  value: {
    getItem: (k: string) => memory.get(k) ?? null,
    setItem: (k: string, v: string) => memory.set(k, v),
    removeItem: (k: string) => memory.delete(k),
    clear: () => {
      memory.clear();
    },
    key: () => null,
    length: 0,
  },
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  memory.clear();
});

describe("long-running jobs (017)", () => {
  it("pauses a running job", async () => {
    const api = createApiClient();
    vi.spyOn(api, "listSessionTasks").mockResolvedValue([task()]);
    const pause = vi
      .spyOn(api, "pauseRun")
      .mockResolvedValue({ run_id: task().run_id, paused: true });
    mount(api);
    await openList();
    fireEvent.click(screen.getByRole("button", { name: "Pause" }));
    await waitFor(() => {
      expect(pause).toHaveBeenCalledWith(task().run_id);
    });
  });

  it("shows a paused job as paused and resumes it", async () => {
    const api = createApiClient();
    vi.spyOn(api, "listSessionTasks").mockResolvedValue([task({ paused: true, state: "queued" })]);
    const resume = vi
      .spyOn(api, "resumeRun")
      .mockResolvedValue({ run_id: task().run_id, paused: false });
    mount(api);
    await openList();
    expect(screen.getByText(/Paused/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Pause" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Resume" }));
    await waitFor(() => {
      expect(resume).toHaveBeenCalledWith(task().run_id);
    });
  });

  it("flags a stuck job with how long it has been quiet and offers a restart", async () => {
    const api = createApiClient();
    vi.spyOn(api, "listSessionTasks").mockResolvedValue([
      task({
        stalled: true,
        last_progress_at: new Date(Date.now() - 14 * 60_000).toISOString(),
        cost_micro_eur: 420_000,
      }),
    ]);
    const restart = vi
      .spyOn(api, "restartRun")
      .mockResolvedValue({ run_id: task().run_id, restarted: true });
    mount(api);
    await openList();
    expect(screen.getByText("No progress for 14 min")).toBeTruthy();
    expect(screen.getByText(/€0\.42/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Restart from last step" }));
    await waitFor(() => {
      expect(restart).toHaveBeenCalledWith(task().run_id);
    });
  });

  it("gathers what a job produced into one results list", () => {
    const activity: RunActivity = {
      run_id: "r1",
      state: "completed",
      tainted: false,
      created_at: new Date().toISOString(),
      steps: [],
      reply: "Done",
      outputs: [
        { kind: "file", label: "/workspace/report.md" },
        { kind: "page", label: "weekly" },
      ],
      links: ["https://example.com/a"],
    };
    render(
      <AppIntlProvider>
        <JobResults activity={activity} />
      </AppIntlProvider>,
    );
    expect(screen.getByRole("heading", { name: "Results" })).toBeTruthy();
    expect(screen.getByText("File: /workspace/report.md")).toBeTruthy();
    expect(screen.getByText("Page: weekly")).toBeTruthy();
    const link = screen.getByRole("link", { name: "https://example.com/a" });
    expect(link.getAttribute("rel")).toContain("noopener");
  });

  it("shows no results section when a job produced nothing", () => {
    const { container } = render(
      <AppIntlProvider>
        <JobResults
          activity={{
            run_id: "r1",
            state: "completed",
            tainted: false,
            created_at: new Date().toISOString(),
            steps: [],
            outputs: [],
            links: [],
          }}
        />
      </AppIntlProvider>,
    );
    expect(container.textContent).toBe("");
  });

  it("formats small costs with enough digits to be meaningful", () => {
    expect(formatCost(420_000, "en")).toBe("€0.42");
    expect(formatCost(1_250, "en")).toBe("€0.0013");
  });
});

describe("job notifications (017)", () => {
  function fakeNotification(permission: NotificationPermission) {
    const shown: { title: string; options?: NotificationOptions }[] = [];
    // Stands in for the browser's Notification constructor, which has static members.
    // eslint-disable-next-line @typescript-eslint/no-extraneous-class
    class Fake {
      static permission = permission;
      static requestPermission = vi.fn(() => Promise.resolve(permission));
      constructor(title: string, options?: NotificationOptions) {
        shown.push({ title, ...(options ? { options } : {}) });
      }
    }
    vi.stubGlobal("Notification", Fake);
    return shown;
  }

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("stays off until turned on, and only notifies while in the background", async () => {
    const shown = fakeNotification("granted");
    const visibility = vi.spyOn(document, "visibilityState", "get");
    visibility.mockReturnValue("hidden");
    notifyJob("finished", "Compare suppliers", "r1");
    expect(shown).toHaveLength(0);

    expect(await setJobNotifications(true)).toBe(true);
    expect(jobNotificationsEnabled()).toBe(true);
    notifyJob("finished", "Compare suppliers", "r1");
    expect(shown).toEqual([
      { title: "Job finished", options: { body: "Compare suppliers", tag: "uggla-r1-finished" } },
    ]);

    visibility.mockReturnValue("visible");
    notifyJob("failed", "Compare suppliers", "r1");
    expect(shown).toHaveLength(1);
  });

  it("does not turn on when the browser refuses permission", async () => {
    fakeNotification("denied");
    expect(await setJobNotifications(true)).toBe(false);
    expect(jobNotificationsEnabled()).toBe(false);
  });
});
