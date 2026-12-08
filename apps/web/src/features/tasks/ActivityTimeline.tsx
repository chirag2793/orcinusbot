import type * as React from "react";
import { Wrench } from "lucide-react";
import { FormattedMessage } from "react-intl";
import type { ActivityStep } from "../../api/types";
import { SafeMarkdown } from "../../components/SafeMarkdown";
import { Badge } from "../../components/ui";

/** A plain sentence for a step, chosen from the tool's name, never from model text. */
function StepLabel({ tool }: { readonly tool: string }): React.ReactElement {
  switch (tool) {
    case "shell_exec":
      return <FormattedMessage id="activity.command" defaultMessage="Running a command" />;
    case "read_file":
      return <FormattedMessage id="activity.read" defaultMessage="Reviewing files" />;
    case "write_file":
      return <FormattedMessage id="activity.write" defaultMessage="Updating files" />;
    case "web_search":
      return <FormattedMessage id="activity.search" defaultMessage="Searching the web" />;
    case "memory_remember":
      return <FormattedMessage id="activity.remember" defaultMessage="Saving to memory" />;
    case "start_background_task":
      return (
        <FormattedMessage id="activity.startTask" defaultMessage="Starting a background task" />
      );
    default:
      return tool.includes(":") ? (
        <FormattedMessage
          id="activity.connector"
          defaultMessage="Using {app}"
          values={{ app: tool.slice(0, tool.indexOf(":")) }}
        />
      ) : (
        <FormattedMessage id="activity.tool" defaultMessage="Using a tool" />
      );
  }
}

/** What a run said and did, in order. */
export function ActivityTimeline({
  steps,
}: {
  readonly steps: readonly ActivityStep[];
}): React.ReactElement {
  return (
    <>
      {steps.map((step, index) =>
        step.kind === "note" ? (
          <div key={`note-${String(index)}`} className="turn__body">
            <SafeMarkdown content={step.text ?? ""} />
          </div>
        ) : (
          <details key={step.call_id ?? String(index)} className="tool-line">
            <summary>
              <Wrench size={14} aria-hidden="true" />{" "}
              <span>
                <StepLabel tool={step.tool ?? ""} />
              </span>{" "}
              <code>{step.tool}</code> <span className="tool-line__status">{step.status}</span>{" "}
              {step.tainted ? (
                <Badge variant="taint">
                  <FormattedMessage id="approvals.taintedBadge" defaultMessage="Tainted input" />
                </Badge>
              ) : null}
            </summary>
            <div className="tool-line__detail">
              <div>
                <strong>
                  <FormattedMessage id="chat.toolArgsLabel" defaultMessage="Args (redacted):" />
                </strong>{" "}
                <code>{step.args_redacted}</code>
              </div>
              {typeof step.summary_redacted === "string" ? (
                <div>
                  <strong>
                    <FormattedMessage
                      id="chat.toolResultLabel"
                      defaultMessage="Result (redacted):"
                    />
                  </strong>{" "}
                  <code>{step.summary_redacted}</code>
                </div>
              ) : null}
            </div>
          </details>
        ),
      )}
    </>
  );
}
