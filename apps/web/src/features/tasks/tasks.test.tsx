import { afterEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createApiClient } from "../../api/client";
import type { BackgroundTask, RunActivity } from "../../api/types";
import { AppIntlProvider } from "../../i18n";
import { OrcinusAppProvider } from "../../state/sessionStore";
import { ActivityTimeline } from "./ActivityTimeline";
import { BackgroundTasks, isTaskActive } from "./BackgroundTasks";

const SESSION = "11111111-1111-4111-8111-111111111111";

function task(over: Partial<BackgroundTask> = {}): BackgroundTask {
  return {
    run_id: "22222222-2222-4222-8222-222222222222",
    title: "Check container updates",
    instructions: `TASK ${"look at every image and report. ".repeat(12)}`,
    state: "running",
    tainted: false,
    created_at: new Date(Date.now() - 125_000).toISOString(),
    finished_at: null,
    ...over,
  };
}

const activity: RunActivity = {
  run_id: task().run_id,
  state: "running",
  tainted: false,
  created_at: task().created_at,
  steps: [
    { kind: "note", text: "Found the compose file." },
    {
      kind: "tool",
      call_id: "c1",
      tool: "shell_exec",
      args_redacted: "{}",
      summary_redacted: "ok",
      tainted: true,
      status: "completed",
    },
  ],
  reply: null,
};

function mount(
  api: ReturnType<typeof createApiClient>,
  props: Partial<React.ComponentProps<typeof BackgroundTasks>> = {},
) {
  const onFinished = vi.fn();
  const onTasks = vi.fn();
  const node = (refreshKey: string) => (
    <AppIntlProvider>
      <OrcinusAppProvider apiClient={api} initialSession={null} initialPolicyLock={null}>
        <BackgroundTasks
          sessionId={SESSION}
          refreshKey={refreshKey}
          onFinished={onFinished}
          onTasks={onTasks}
          {...props}
        />
      </OrcinusAppProvider>
    </AppIntlProvider>
  );
  const view = render(node("a"));
  return {
    onFinished,
    onTasks,
    refresh: (key: string) => {
      view.rerender(node(key));
    },
  };
}

afterEach(() => {
  vi.restoreAllMocks();
});

describe("background tasks", () => {
  it("shows nothing when a conversation has no tasks", async () => {
    const api = createApiClient();
    const list = vi.spyOn(api, "listSessionTasks").mockResolvedValue([]);
    mount(api);
    await waitFor(() => {
      expect(list).toHaveBeenCalled();
    });
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("counts running tasks, lists them with elapsed time and cancels one", async () => {
    const api = createApiClient();
    vi.spyOn(api, "listSessionTasks").mockResolvedValue([task()]);
    const cancel = vi.spyOn(api, "cancelRun").mockResolvedValue({} as never);
    const { onTasks } = mount(api);

    const pill = await screen.findByRole("button", { name: /1 task running in the background/ });
    expect(onTasks).toHaveBeenCalledWith([task().run_id]);
    fireEvent.click(pill);
    expect(screen.getByText("Check container updates")).toBeTruthy();
    expect(screen.getByText(/2 min/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => {
      expect(cancel).toHaveBeenCalledWith(task().run_id);
    });
  });

  it("opens a task window with instructions, plain-language steps and cancel", async () => {
    const api = createApiClient();
    vi.spyOn(api, "listSessionTasks").mockResolvedValue([task()]);
    vi.spyOn(api, "getRunActivity").mockResolvedValue(activity);
    const cancel = vi.spyOn(api, "cancelRun").mockRejectedValue(new Error("no connection"));
    mount(api);

    fireEvent.click(await screen.findByRole("button", { name: /running in the background/ }));
    fireEvent.click(screen.getByRole("button", { name: /Check container updates/ }));
    const dialog = await screen.findByRole("dialog");
    expect(await within(dialog).findByText("Running a command")).toBeTruthy();
    expect(within(dialog).getByText("Found the compose file.")).toBeTruthy();
    expect(within(dialog).getByText("Running")).toBeTruthy();

    const more = within(dialog).getByRole("button", { name: "Show more" });
    fireEvent.click(more);
    expect(within(dialog).getByRole("button", { name: "Show less" })).toBeTruthy();

    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel task" }));
    await waitFor(() => {
      expect(cancel).toHaveBeenCalled();
    });
    fireEvent.click(within(dialog).getByRole("button", { name: "Close dialog" }));
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).toBeNull();
    });
    expect(await screen.findByText("no connection")).toBeTruthy();
  });

  it("tells the conversation once when a running task ends", async () => {
    const api = createApiClient();
    const list = vi.spyOn(api, "listSessionTasks").mockResolvedValue([task()]);
    const { onFinished, refresh } = mount(api);
    await screen.findByRole("button", { name: /running in the background/ });
    expect(onFinished).not.toHaveBeenCalled();

    list.mockResolvedValue([task({ state: "completed", finished_at: new Date().toISOString() })]);
    refresh("b");
    await screen.findByRole("button", { name: /1 background task/ });
    refresh("c");
    await waitFor(() => {
      expect(list).toHaveBeenCalledTimes(3);
    });
    expect(onFinished).toHaveBeenCalledTimes(1);
  });

  it("treats only finished states as inactive", () => {
    expect(
      ["queued", "running", "suspended_approval"].map((s) => isTaskActive(s as never)),
    ).toEqual([true, true, true]);
    expect(["completed", "failed", "cancelled"].map((s) => isTaskActive(s as never))).toEqual([
      false,
      false,
      false,
    ]);
  });
});

describe("activity timeline", () => {
  it("names steps from the tool, never from model text", () => {
    const step = (tool: string) => ({ kind: "tool" as const, call_id: tool, tool });
    render(
      <AppIntlProvider>
        <ActivityTimeline
          steps={[
            step("read_file"),
            step("write_file"),
            step("web_search"),
            step("memory_remember"),
            step("start_background_task"),
            step("github:list_issues"),
            step("something_else"),
          ]}
        />
      </AppIntlProvider>,
    );
    for (const label of [
      "Reviewing files",
      "Updating files",
      "Searching the web",
      "Saving to memory",
      "Starting a background task",
      "Using github",
      "Using a tool",
    ]) {
      expect(screen.getByText(label)).toBeTruthy();
    }
  });
});
