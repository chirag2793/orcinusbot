import type * as React from "react";
import { FormattedMessage } from "react-intl";
import type { ActivityStep } from "../../api/types";
import { StepLabel } from "../tasks/ActivityTimeline";

/** The command of a shell step, from its already-redacted arguments. */
function commandOf(argsRedacted: string | undefined): string | null {
  if (!argsRedacted) {
    return null;
  }
  try {
    const parsed: unknown = JSON.parse(argsRedacted);
    if (parsed !== null && typeof parsed === "object" && "command" in parsed) {
      const command = (parsed as { command?: unknown }).command;
      return typeof command === "string" && command.trim() !== "" ? command.trim() : null;
    }
  } catch {
    // Not JSON, so there is nothing to show beyond the step's name.
  }
  return null;
}

export interface LiveStepProps {
  readonly steps: readonly ActivityStep[];
  readonly avatar: React.ReactNode;
  readonly onStop: () => void;
  /** The run has ended; the line fades out. */
  readonly leaving?: boolean;
}

/** One quiet line above the composer while the bot works: what it is doing now, and Stop. */
export function LiveStep({
  steps,
  avatar,
  onStop,
  leaving = false,
}: LiveStepProps): React.ReactElement {
  const current = [...steps].reverse().find((s) => s.kind === "tool");
  const command = current?.kind === "tool" ? commandOf(current.args_redacted) : null;
  return (
    <div className="live-step" role="status" data-leaving={leaving}>
      {avatar}
      <span className="live-step__text">
        {current?.kind === "tool" ? (
          <>
            <StepLabel tool={current.tool ?? ""} />
            {command !== null ? <code>{command.slice(0, 120)}</code> : null}
          </>
        ) : (
          <FormattedMessage id="chat.runWorking" defaultMessage="Working…" />
        )}
      </span>
      <button type="button" className="live-step__stop" onClick={onStop}>
        <FormattedMessage id="chat.stop" defaultMessage="Stop" />
      </button>
    </div>
  );
}
