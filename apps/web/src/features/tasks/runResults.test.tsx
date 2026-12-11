import { afterEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { createApiClient } from "../../api/client";
import type { ActivityStep } from "../../api/types";
import { AppIntlProvider } from "../../i18n";
import { UgglaAppProvider } from "../../state/sessionStore";
import { RunResults, resultsOf } from "./RunResults";

const step = (
  tool: string,
  args: unknown,
  status: ActivityStep["status"] = "completed",
): ActivityStep => ({
  kind: "tool",
  call_id: `${tool}-${JSON.stringify(args)}`,
  tool,
  status,
  args_redacted: typeof args === "string" ? args : JSON.stringify(args),
});

describe("what a run made", () => {
  it("lists each finished file and page once, in the order they were made", () => {
    const results = resultsOf([
      step("write_file", { path: "report.md" }),
      step("shell_exec", { command: "ls" }),
      step("edit_file", { path: "report.md" }),
      step("docx_tracked_edit", { path: "plan.docx" }),
      step("publish_page", { slug: "weekly" }),
      step("download_file", { path: "data/in.csv" }),
    ]);
    expect(results).toEqual([
      { kind: "file", label: "report.md" },
      { kind: "file", label: "plan.docx" },
      { kind: "page", label: "weekly" },
      { kind: "file", label: "data/in.csv" },
    ]);
  });

  it("does not list work that failed, was stopped, or is still running", () => {
    expect(
      resultsOf([
        step("write_file", { path: "a.md" }, "failed"),
        step("write_file", { path: "b.md" }, "stopped"),
        step("write_file", { path: "c.md" }, "pending"),
      ]),
    ).toEqual([]);
  });

  it("ignores steps whose arguments say nothing usable", () => {
    expect(
      resultsOf([
        step("write_file", "not json"),
        step("write_file", { path: "" }),
        step("write_file", { path: 5 }),
        { kind: "note", text: "hello" },
      ]),
    ).toEqual([]);
  });

  it("shows names as text and links to Files and Pages", () => {
    render(
      <AppIntlProvider>
        <RunResults
          results={[
            { kind: "file", label: "<b>x</b>.md" },
            { kind: "page", label: "weekly" },
          ]}
        />
      </AppIntlProvider>,
    );
    expect(screen.getByText("<b>x</b>.md")).toBeTruthy();
    expect(document.querySelector("b")).toBeNull();
    expect(screen.getByRole("link", { name: "Open in Files" }).getAttribute("href")).toBe("/files");
    expect(screen.getByRole("link", { name: "Open in Pages" }).getAttribute("href")).toBe("/pages");
  });

  it("shows nothing when nothing was made", () => {
    render(
      <AppIntlProvider>
        <RunResults results={[]} />
      </AppIntlProvider>,
    );
    expect(screen.queryByTestId("run-results")).toBeNull();
  });

  describe("opened beside the chat", () => {
    afterEach(() => {
      vi.restoreAllMocks();
    });

    function mount(api: ReturnType<typeof createApiClient>, label: string): void {
      render(
        <AppIntlProvider>
          <UgglaAppProvider apiClient={api} initialSession={null} initialPolicyLock={null}>
            <RunResults botId="bot-1" results={[{ kind: "file", label }]} />
          </UgglaAppProvider>
        </AppIntlProvider>,
      );
    }

    it("shows a file the run made in the same panel as the Files page", async () => {
      const api = createApiClient();
      vi.spyOn(api, "listArtifacts").mockResolvedValue([
        {
          path: "reports/q3.md",
          name: "q3.md",
          kind: "markdown",
          size: 10,
          modified_at: "2026-12-10T09:00:00Z",
          previewable: true,
        },
      ]);
      vi.spyOn(api, "previewArtifact").mockResolvedValue({
        path: "reports/q3.md",
        text: "Revenue grew",
        truncated: false,
      });
      vi.spyOn(api, "artifactHistory").mockResolvedValue([]);
      // The tool wrote the path as the bot saw it.
      mount(api, "/workspace/reports/q3.md");

      fireEvent.click(screen.getByRole("button", { name: "/workspace/reports/q3.md" }));
      const drawer = await screen.findByRole("dialog");
      expect(await within(drawer).findByText("Revenue grew")).toBeTruthy();
      expect(within(drawer).getByRole("link", { name: "Download" })).toBeTruthy();
      fireEvent.click(within(drawer).getByRole("button", { name: "Close" }));
      expect(screen.queryByRole("dialog")).toBeNull();
    });

    it("says so when the file is not in the list, instead of failing", async () => {
      const api = createApiClient();
      vi.spyOn(api, "listArtifacts").mockResolvedValue([]);
      mount(api, "gone.md");
      fireEvent.click(screen.getByRole("button", { name: "gone.md" }));
      expect(await screen.findByText(/This file is not in the list yet/)).toBeTruthy();
    });
  });
});
