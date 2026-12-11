import { afterEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { createApiClient } from "../../api/client";
import type { Artifact, BotRecord } from "../../api/types";
import { AppIntlProvider } from "../../i18n";
import { UgglaAppProvider } from "../../state/sessionStore";
import { ArtifactsView } from "./ArtifactsView";

const BOT = { id: "22222222-2222-4222-8222-222222222222", name: "Researcher" } as BotRecord;

function file(over: Partial<Artifact> = {}): Artifact {
  return {
    path: "summary.md",
    name: "summary.md",
    kind: "markdown",
    size: 2048,
    modified_at: "2026-12-08T09:00:00Z",
    previewable: true,
    ...over,
  };
}

function mount(api: ReturnType<typeof createApiClient>): void {
  vi.spyOn(api, "listBots").mockResolvedValue([BOT]);
  render(
    <AppIntlProvider>
      <UgglaAppProvider apiClient={api} initialSession={null} initialPolicyLock={null}>
        <ArtifactsView />
      </UgglaAppProvider>
    </AppIntlProvider>,
  );
}

afterEach(() => {
  vi.restoreAllMocks();
});

describe("files", () => {
  it("says so when a bot has made nothing", async () => {
    const api = createApiClient();
    vi.spyOn(api, "listArtifacts").mockResolvedValue([]);
    mount(api);
    expect(await screen.findByText(/No files yet/)).toBeTruthy();
  });

  it("offers each kind as a filter and shows text as text, never as markup", async () => {
    const api = createApiClient();
    vi.spyOn(api, "listArtifacts").mockResolvedValue([
      file(),
      file({ path: "reports/q3.docx", name: "q3.docx", kind: "document", previewable: false }),
    ]);
    const previewSpy = vi
      .spyOn(api, "previewArtifact")
      .mockResolvedValue({ path: "summary.md", text: "# Q3 <script>x</script>", truncated: true });
    vi.spyOn(api, "artifactHistory").mockResolvedValue([]);
    mount(api);

    expect(await screen.findByText("Documents")).toBeTruthy();
    expect(screen.getByText("Notes and reports")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /summary\.md/ }));
    expect(await screen.findByText("# Q3 <script>x</script>")).toBeTruthy();
    expect(document.querySelector("script")).toBeNull();
    expect(screen.getByText(/Only the start is shown/)).toBeTruthy();
    expect(previewSpy).toHaveBeenCalledWith(BOT.id, "summary.md");
    const link = screen.getByRole("link", { name: "Download" });
    expect(link.getAttribute("href")).toContain(
      `/v1/bots/${BOT.id}/artifacts/file?path=summary.md`,
    );
  });

  it("narrows the files by type and by name, in a grid or a list, and closes the panel", async () => {
    const api = createApiClient();
    vi.spyOn(api, "listArtifacts").mockResolvedValue([
      file(),
      file({ path: "q3.docx", name: "q3.docx", kind: "document", previewable: false }),
    ]);
    vi.spyOn(api, "previewArtifact").mockResolvedValue({
      path: "summary.md",
      text: "hello",
      truncated: false,
    });
    vi.spyOn(api, "artifactHistory").mockResolvedValue([]);
    mount(api);

    await screen.findByRole("button", { name: /summary\.md/ });
    fireEvent.click(screen.getByRole("button", { name: "Documents" }));
    expect(screen.queryByRole("button", { name: /summary\.md/ })).toBeNull();
    expect(screen.getByRole("button", { name: /q3\.docx/ })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "All files" }));
    fireEvent.change(screen.getByRole("searchbox", { name: "Search files" }), {
      target: { value: "SUMM" },
    });
    expect(screen.queryByRole("button", { name: /q3\.docx/ })).toBeNull();
    fireEvent.change(screen.getByRole("searchbox", { name: "Search files" }), {
      target: { value: "zzz" },
    });
    expect(screen.getByText("No files match.")).toBeTruthy();
    fireEvent.change(screen.getByRole("searchbox", { name: "Search files" }), {
      target: { value: "" },
    });

    expect(document.querySelector(".card-grid")).not.toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "List" }));
    expect(document.querySelector(".file-list")).not.toBeNull();
    expect(document.querySelector(".card-grid")).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: /summary\.md/ }));
    expect(await screen.findByRole("complementary", { name: "summary.md" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(screen.queryByRole("complementary", { name: "summary.md" })).toBeNull();
  });

  it("does not ask for a text preview of a binary file", async () => {
    const api = createApiClient();
    vi.spyOn(api, "listArtifacts").mockResolvedValue([
      file({ path: "q3.docx", name: "q3.docx", kind: "document", previewable: false }),
    ]);
    const previewSpy = vi.spyOn(api, "previewArtifact");
    vi.spyOn(api, "artifactHistory").mockResolvedValue([]);
    mount(api);
    fireEvent.click(await screen.findByRole("button", { name: /q3\.docx/ }));
    await screen.findByRole("link", { name: "Download" });
    expect(previewSpy).not.toHaveBeenCalled();
  });

  it("restores an earlier version and refreshes", async () => {
    const api = createApiClient();
    const list = vi.spyOn(api, "listArtifacts").mockResolvedValue([file()]);
    vi.spyOn(api, "previewArtifact").mockResolvedValue({
      path: "summary.md",
      text: "v2",
      truncated: false,
    });
    vi.spyOn(api, "artifactHistory").mockResolvedValue([
      { id: "v1", saved_at: "2026-12-07T09:00:00Z", existed: true, size: 10 },
    ]);
    const restore = vi.spyOn(api, "restoreArtifactVersion").mockResolvedValue(undefined);
    mount(api);

    fireEvent.click(await screen.findByRole("button", { name: /summary\.md/ }));
    fireEvent.click(await screen.findByRole("button", { name: "Restore" }));
    await waitFor(() => {
      expect(restore).toHaveBeenCalledWith(BOT.id, "v1");
    });
    await waitFor(() => {
      expect(list).toHaveBeenCalledTimes(2);
    });
  });
});
