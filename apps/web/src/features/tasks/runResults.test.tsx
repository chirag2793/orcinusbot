import { describe, expect, it } from "vitest";
import { render, screen } from "@testing-library/react";
import type { ActivityStep } from "../../api/types";
import { AppIntlProvider } from "../../i18n";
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
});
