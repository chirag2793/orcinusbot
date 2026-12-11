import type { ReactElement } from "react";
import { FormattedMessage } from "react-intl";
import type { ActivityStep } from "../../api/types";

/** What a finished run made, taken from what its steps did. */
export interface RunResult {
  readonly kind: "file" | "page";
  /** The file's path in the bot's workspace, or the page's slug. */
  readonly label: string;
}

/** Tools that leave a file in the bot's workspace, and the argument that names it. */
const FILE_TOOLS: Readonly<Record<string, string>> = {
  write_file: "path",
  edit_file: "path",
  download_file: "path",
  docx_tracked_edit: "path",
};

function argsOf(step: ActivityStep): Record<string, unknown> {
  try {
    const parsed: unknown = JSON.parse(step.args_redacted ?? "");
    return typeof parsed === "object" && parsed !== null ? (parsed as Record<string, unknown>) : {};
  } catch {
    return {};
  }
}

/**
 * The files and pages a run made, once each, in the order it made them. Only steps that finished
 * count: a write that failed or was stopped made nothing, and is not listed as if it had.
 */
export function resultsOf(steps: readonly ActivityStep[]): readonly RunResult[] {
  const seen = new Set<string>();
  const results: RunResult[] = [];
  for (const step of steps) {
    if (step.kind !== "tool" || step.status !== "completed" || step.tool === undefined) {
      continue;
    }
    const args = argsOf(step);
    const fileArg = FILE_TOOLS[step.tool];
    const label =
      fileArg !== undefined
        ? args[fileArg]
        : step.tool === "publish_page"
          ? args["slug"]
          : undefined;
    if (typeof label !== "string" || label.trim() === "") {
      continue;
    }
    const kind = step.tool === "publish_page" ? "page" : "file";
    const key = `${kind}:${label}`;
    if (!seen.has(key)) {
      seen.add(key);
      results.push({ kind, label: label.trim() });
    }
  }
  return results;
}

/** What the run made, shown under its reply so the outcome is easy to find. Names are shown as
 *  text; the links go to the Files and Pages screens. */
export function RunResults({
  results,
}: {
  readonly results: readonly RunResult[];
}): ReactElement | null {
  if (results.length === 0) {
    return null;
  }
  return (
    <section className="run-results" data-testid="run-results">
      <h3 className="run-results__title">
        <FormattedMessage id="results.title" defaultMessage="Made in this run" />
      </h3>
      <ul className="run-results__list">
        {results.map((result) => (
          <li key={`${result.kind}:${result.label}`}>
            <span className="run-results__name">{result.label}</span>{" "}
            <a href={result.kind === "page" ? "/pages" : "/files"}>
              {result.kind === "page" ? (
                <FormattedMessage id="results.openPages" defaultMessage="Open in Pages" />
              ) : (
                <FormattedMessage id="results.openFiles" defaultMessage="Open in Files" />
              )}
            </a>
          </li>
        ))}
      </ul>
    </section>
  );
}
