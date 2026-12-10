import * as React from "react";
import {
  ChevronRight,
  Circle,
  CircleCheck,
  CircleDot,
  LoaderCircle,
  ShieldAlert,
  Undo2,
  Wrench,
} from "lucide-react";
import { FormattedMessage, useIntl } from "react-intl";
import type { ActivityStep } from "../../api/types";
import { SafeMarkdown } from "../../components/SafeMarkdown";
import { Badge, Button } from "../../components/ui";
import { useUgglaApp } from "../../state/sessionStore";
import { useAdvancedMode } from "../../state/interfaceMode";

/** A plain sentence for a step, chosen from the tool's name, never from model text. */
export function StepLabel({ tool }: { readonly tool: string }): React.ReactElement {
  switch (tool) {
    case "shell_exec":
      return <FormattedMessage id="activity.command" defaultMessage="Running a command" />;
    case "read_file":
      return <FormattedMessage id="activity.read" defaultMessage="Reviewing files" />;
    case "write_file":
      return <FormattedMessage id="activity.write" defaultMessage="Updating files" />;
    case "local_files_list":
      return <FormattedMessage id="activity.localList" defaultMessage="Looking in your folder" />;
    case "local_files_read":
      return <FormattedMessage id="activity.localRead" defaultMessage="Reading your files" />;
    case "local_files_write":
      return <FormattedMessage id="activity.localWrite" defaultMessage="Changing your files" />;
    case "local_files_delete":
      return (
        <FormattedMessage id="activity.localDelete" defaultMessage="Deleting a file of yours" />
      );
    case "web_search":
      return <FormattedMessage id="activity.search" defaultMessage="Searching the web" />;
    case "memory_remember":
      return <FormattedMessage id="activity.remember" defaultMessage="Saving to memory" />;
    case "update_plan":
      return <FormattedMessage id="activity.plan" defaultMessage="Updating its task list" />;
    case "list_bots":
      return <FormattedMessage id="activity.listBots" defaultMessage="Looking at the team" />;
    case "delegate_to_bot":
      return (
        <FormattedMessage id="activity.delegate" defaultMessage="Handing work to another bot" />
      );
    case "message_bot":
      return <FormattedMessage id="activity.messageBot" defaultMessage="Messaging another bot" />;
    case "create_bot":
      return <FormattedMessage id="activity.createBot" defaultMessage="Creating a bot" />;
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

interface PlanRow {
  readonly text: string;
  readonly status: "pending" | "in_progress" | "done";
}

/** The items of an `update_plan` call, or null when the arguments are not a plan. */
function readPlan(argsRedacted: string | undefined): readonly PlanRow[] | null {
  if (!argsRedacted) {
    return null;
  }
  try {
    const parsed = JSON.parse(argsRedacted) as { items?: unknown };
    if (!Array.isArray(parsed.items)) {
      return null;
    }
    const rows: PlanRow[] = [];
    for (const item of parsed.items as readonly Record<string, unknown>[]) {
      const status = item["status"];
      if (
        typeof item["text"] !== "string" ||
        (status !== "pending" && status !== "in_progress" && status !== "done")
      ) {
        return null;
      }
      rows.push({ text: item["text"], status });
    }
    return rows;
  } catch {
    return null;
  }
}

function PlanChecklist({ rows }: { readonly rows: readonly PlanRow[] }): React.ReactElement {
  return (
    <ul className="plan" aria-label="Task list">
      {rows.map((row, index) => (
        <li key={`${String(index)}-${row.text}`} className={`plan__item plan__item--${row.status}`}>
          {row.status === "done" ? (
            <CircleCheck size={14} aria-hidden="true" />
          ) : row.status === "in_progress" ? (
            <CircleDot size={14} aria-hidden="true" />
          ) : (
            <Circle size={14} aria-hidden="true" />
          )}{" "}
          <span>{row.text}</span>
        </li>
      ))}
    </ul>
  );
}

const UNDO_ID = /undo_id: ([0-9a-f-]{36})/;

/** Puts a file back as it was before the bot's write, instead of asking before every write. */
function UndoButton({
  botId,
  undoId,
}: {
  readonly botId: string;
  readonly undoId: string;
}): React.ReactElement {
  const { api } = useUgglaApp();
  const [state, setState] = React.useState<"idle" | "busy" | "done" | "failed">("idle");
  if (state === "done") {
    return (
      <span className="tool-line__status">
        <FormattedMessage id="chat.undone" defaultMessage="Undone" />
      </span>
    );
  }
  return (
    <>
      <Button
        variant="ghost"
        size="sm"
        disabled={state === "busy"}
        onClick={() => {
          setState("busy");
          api
            .undoWrite(botId, undoId)
            .then(() => {
              setState("done");
            })
            .catch(() => {
              setState("failed");
            });
        }}
      >
        <Undo2 size={14} aria-hidden="true" />
        <FormattedMessage id="chat.undo" defaultMessage="Undo" />
      </Button>
      {state === "failed" ? (
        <span role="alert" className="tool-line__status">
          <FormattedMessage id="chat.undoFailed" defaultMessage="Couldn't undo this write." />
        </span>
      ) : null}
    </>
  );
}

/**
 * A step that read outside content. The reply as a whole still carries the full badge, so each
 * step only needs a small mark, named for screen readers and on hover.
 */
function TaintMark(): React.ReactElement {
  const intl = useIntl();
  const label = intl.formatMessage({
    id: "approvals.taintedBadge",
    defaultMessage: "Untrusted content",
  });
  return (
    <span className="tool-line__taint" role="img" aria-label={label} title={label}>
      <ShieldAlert size={13} aria-hidden="true" />
    </span>
  );
}

/** One step in Simple mode: a tick or a spinner, what it was, and Undo for a file write. */
function SimpleStep({
  step,
  undo,
}: {
  readonly step: ActivityStep;
  readonly undo: React.ReactNode;
}): React.ReactElement {
  return (
    <div className="tool-line tool-line--simple" data-status={step.status}>
      <StepIcon done={step.status !== "pending"} />
      <span>
        <StepLabel tool={step.tool ?? ""} />
      </span>
      <span className="sr-only">{step.status}</span>
      {step.tainted ? <TaintMark /> : null}
      {undo}
    </div>
  );
}

function StepIcon({ done }: { readonly done: boolean }): React.ReactElement {
  return done ? (
    <CircleCheck size={14} aria-hidden="true" className="tool-line__icon" />
  ) : (
    <LoaderCircle size={14} aria-hidden="true" className="tool-line__icon tool-line__spin" />
  );
}

type StepPart =
  | { readonly kind: "group"; readonly steps: readonly ActivityStep[] }
  | { readonly kind: "single"; readonly step: ActivityStep };

/** Tool steps in a row become one group; notes and task lists stand on their own. */
function groupSteps(steps: readonly ActivityStep[]): readonly StepPart[] {
  const parts: StepPart[] = [];
  let group: ActivityStep[] = [];
  const flush = (): void => {
    if (group.length > 0) {
      parts.push({ kind: "group", steps: group });
      group = [];
    }
  };
  for (const step of steps) {
    const isPlan = step.tool === "update_plan" && readPlan(step.args_redacted) !== null;
    if (step.kind === "note" || isPlan) {
      flush();
      parts.push({ kind: "single", step });
    } else {
      group.push(step);
    }
  }
  flush();
  return parts;
}

/**
 * Several steps in a row, folded into one line: the kinds of work, how many, and whether any
 * read untrusted content. While it works, the line names the step under way.
 */
function StepGroup({
  steps,
  children,
}: {
  readonly steps: readonly ActivityStep[];
  readonly children: React.ReactNode;
}): React.ReactElement {
  const working = steps.find((step) => step.status === "pending");
  const kinds = [...new Set(steps.map((step) => step.tool ?? ""))];
  return (
    <details className="tool-group" data-status={working ? "pending" : "completed"}>
      <summary className="tool-line tool-line--simple">
        <StepIcon done={!working} />
        <span className="tool-group__label">
          {working ? (
            <StepLabel tool={working.tool ?? ""} />
          ) : (
            kinds.map((tool, i) => (
              <React.Fragment key={tool}>
                {i > 0 ? " · " : null}
                <StepLabel tool={tool} />
              </React.Fragment>
            ))
          )}
        </span>
        <span className="tool-group__count">
          <FormattedMessage
            id="activity.stepCount"
            defaultMessage="{count, plural, one {# step} other {# steps}}"
            values={{ count: steps.length }}
          />
        </span>
        {steps.some((step) => step.tainted) ? <TaintMark /> : null}
        <ChevronRight size={14} aria-hidden="true" className="tool-group__chevron" />
      </summary>
      <div className="tool-group__steps">{children}</div>
    </details>
  );
}

/** What a run said and did, in order. */
export function ActivityTimeline({
  steps,
  botId,
}: {
  readonly steps: readonly ActivityStep[];
  /** The bot whose computer these steps ran on; lets a file write be undone. */
  readonly botId?: string;
}): React.ReactElement {
  const advanced = useAdvancedMode();
  const undoOf = (step: ActivityStep, bot: string | undefined): React.ReactNode => {
    const id = step.tool === "write_file" ? UNDO_ID.exec(step.summary_redacted ?? "")?.[1] : null;
    return bot && id ? <UndoButton botId={bot} undoId={id} /> : null;
  };
  if (!advanced) {
    return (
      <>
        {groupSteps(steps).map((part, index) => {
          if (part.kind === "group") {
            return part.steps.length === 1 && part.steps[0] ? (
              <SimpleStep
                key={part.steps[0].call_id ?? String(index)}
                step={part.steps[0]}
                undo={undoOf(part.steps[0], botId)}
              />
            ) : (
              <StepGroup key={part.steps[0]?.call_id ?? String(index)} steps={part.steps}>
                {part.steps.map((step, i) => (
                  <SimpleStep
                    key={step.call_id ?? String(i)}
                    step={step}
                    undo={undoOf(step, botId)}
                  />
                ))}
              </StepGroup>
            );
          }
          const step = part.step;
          const plan = step.tool === "update_plan" ? readPlan(step.args_redacted) : null;
          if (plan) {
            return <PlanChecklist key={step.call_id ?? String(index)} rows={plan} />;
          }
          return (
            <div key={`note-${String(index)}`} className="turn__body">
              <SafeMarkdown content={step.text ?? ""} />
            </div>
          );
        })}
      </>
    );
  }
  return (
    <>
      {steps.map((step, index) => {
        const plan = step.tool === "update_plan" ? readPlan(step.args_redacted) : null;
        if (plan) {
          return <PlanChecklist key={step.call_id ?? String(index)} rows={plan} />;
        }
        return step.kind === "note" ? (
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
                  <FormattedMessage
                    id="approvals.taintedBadge"
                    defaultMessage="Untrusted content"
                  />
                </Badge>
              ) : null}
            </summary>
            <div className="tool-line__detail">
              {undoOf(step, botId)}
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
        );
      })}
    </>
  );
}
