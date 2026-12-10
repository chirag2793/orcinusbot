import * as React from "react";
import * as DialogPrimitive from "@radix-ui/react-dialog";
import { ChevronDown, ChevronUp, ExternalLink, X } from "lucide-react";
import { FormattedMessage, useIntl } from "react-intl";
import type { BackgroundTask, RunActivity, RunState } from "../../api/types";
import { SafeMarkdown } from "../../components/SafeMarkdown";
import { Badge, Banner, Button } from "../../components/ui";
import { useOrcinusApp } from "../../state/sessionStore";
import { ActivityTimeline } from "./ActivityTimeline";

export const TASK_POLL_MS = 2_000;

export function isTaskActive(state: RunState): boolean {
  return state !== "completed" && state !== "failed" && state !== "cancelled";
}

function StateLabel({
  state,
  waiting = false,
}: {
  readonly state: RunState;
  readonly waiting?: boolean;
}): React.ReactElement {
  if (waiting) {
    return <FormattedMessage id="tasks.waiting" defaultMessage="Waiting for a free slot" />;
  }
  switch (state) {
    case "completed":
      return <FormattedMessage id="tasks.completed" defaultMessage="Done" />;
    case "failed":
      return <FormattedMessage id="tasks.failed" defaultMessage="Failed" />;
    case "cancelled":
      return <FormattedMessage id="tasks.cancelled" defaultMessage="Cancelled" />;
    case "suspended_approval":
      return <FormattedMessage id="tasks.needsApproval" defaultMessage="Needs your approval" />;
    case "needs_attention":
      return <FormattedMessage id="tasks.needsAttention" defaultMessage="Needs attention" />;
    default:
      return <FormattedMessage id="tasks.running" defaultMessage="Running" />;
  }
}

function Elapsed({ task }: { readonly task: BackgroundTask }): React.ReactElement {
  const end = task.finished_at ? Date.parse(task.finished_at) : Date.now();
  const seconds = Math.max(0, Math.round((end - Date.parse(task.created_at)) / 1000));
  return seconds < 60 ? (
    <FormattedMessage id="tasks.seconds" defaultMessage="{count} sec" values={{ count: seconds }} />
  ) : (
    <FormattedMessage
      id="tasks.minutes"
      defaultMessage="{count} min"
      values={{ count: Math.floor(seconds / 60) }}
    />
  );
}

function TaskDialog({
  task,
  onClose,
  onCancel,
}: {
  readonly task: BackgroundTask;
  readonly onClose: () => void;
  readonly onCancel: (runId: string) => void;
}): React.ReactElement {
  const intl = useIntl();
  const { api } = useOrcinusApp();
  const [activity, setActivity] = React.useState<RunActivity | null>(null);
  const [error, setError] = React.useState<string | null>(null);
  const [expanded, setExpanded] = React.useState(false);
  const active = isTaskActive(task.state);

  React.useEffect(() => {
    let stopped = false;
    const load = (): void => {
      api
        .getRunActivity(task.run_id)
        .then((next) => {
          if (!stopped) {
            setActivity(next);
            setError(null);
          }
        })
        .catch((err: unknown) => {
          if (!stopped) {
            setError(err instanceof Error ? err.message : String(err));
          }
        });
    };
    load();
    const timer = active ? window.setInterval(load, TASK_POLL_MS) : null;
    return () => {
      stopped = true;
      if (timer !== null) {
        window.clearInterval(timer);
      }
    };
  }, [active, api, task.run_id]);

  const long = task.instructions.length > 220;

  return (
    <DialogPrimitive.Root
      open
      onOpenChange={(open) => {
        if (!open) {
          onClose();
        }
      }}
    >
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className="ui-dialog-overlay" />
        <DialogPrimitive.Content className="ui-dialog-content task-dialog">
          <div className="ui-dialog-header">
            <DialogPrimitive.Title className="ui-dialog-title">{task.title}</DialogPrimitive.Title>
            <Badge variant={task.state === "failed" ? "danger" : "info"}>
              <StateLabel state={task.state} />
            </Badge>
            <DialogPrimitive.Close asChild>
              <Button
                variant="ghost"
                size="sm"
                aria-label={intl.formatMessage({
                  id: "ui.confirmDialog.close",
                  defaultMessage: "Close dialog",
                })}
              >
                <X size={16} aria-hidden="true" />
              </Button>
            </DialogPrimitive.Close>
          </div>
          <DialogPrimitive.Description className="sr-only">
            <FormattedMessage
              id="tasks.dialogDescription"
              defaultMessage="Instructions and activity of this background task"
            />
          </DialogPrimitive.Description>
          <div
            className="task-dialog__body"
            // A scrollable region must be reachable by keyboard.
            // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
            tabIndex={0}
          >
            <div className="task-dialog__instructions">
              <SafeMarkdown
                content={
                  long && !expanded ? `${task.instructions.slice(0, 220)}…` : task.instructions
                }
              />
              {long ? (
                <Button
                  variant="ghost"
                  size="sm"
                  aria-expanded={expanded}
                  onClick={() => {
                    setExpanded((prev) => !prev);
                  }}
                >
                  {expanded ? (
                    <FormattedMessage id="tasks.showLess" defaultMessage="Show less" />
                  ) : (
                    <FormattedMessage id="tasks.showMore" defaultMessage="Show more" />
                  )}
                </Button>
              ) : null}
            </div>
            {task.tainted ? (
              <Badge variant="taint">
                <FormattedMessage id="approvals.taintedBadge" defaultMessage="Untrusted content" />
              </Badge>
            ) : null}
            {error !== null ? (
              <Banner variant="danger" role="alert">
                {error}
              </Banner>
            ) : null}
            {activity ? (
              <>
                <ActivityTimeline steps={activity.steps} />
                {activity.reply ? (
                  <div className="turn__body">
                    <SafeMarkdown content={activity.reply} />
                  </div>
                ) : null}
              </>
            ) : null}
            {active ? (
              <p role="status" className="task-dialog__working">
                <FormattedMessage id="tasks.working" defaultMessage="Working…" />
              </p>
            ) : null}
          </div>
          {active ? (
            <div className="ui-dialog-footer">
              <Button
                variant="secondary"
                onClick={() => {
                  onCancel(task.run_id);
                }}
              >
                <FormattedMessage id="tasks.cancelTask" defaultMessage="Cancel task" />
              </Button>
            </div>
          ) : null}
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}

export interface BackgroundTasksProps {
  readonly sessionId: string;
  /** Changes when the conversation does something that may have started a task. */
  readonly refreshKey: string;
  /** A task ended, so its outcome is now in the conversation. */
  readonly onFinished: () => void;
  readonly onTasks: (runIds: readonly string[]) => void;
  /** The bots with unfinished work in this conversation. */
  readonly onBusyBots?: (botIds: readonly string[]) => void;
  /** Opens a task's own conversation. Returns false when it is not available to open. */
  readonly onOpenSession?: (sessionId: string) => boolean;
}

/** The background tasks of one conversation: a count, a list and each task's window. */
export function BackgroundTasks({
  sessionId,
  refreshKey,
  onFinished,
  onTasks,
  onOpenSession,
  onBusyBots,
}: BackgroundTasksProps): React.ReactElement | null {
  const { api } = useOrcinusApp();
  const [tasks, setTasks] = React.useState<readonly BackgroundTask[]>([]);
  const [open, setOpen] = React.useState(false);
  const [selectedId, setSelectedId] = React.useState<string | null>(null);
  const [error, setError] = React.useState<string | null>(null);
  const [tick, setTick] = React.useState(0);
  const [pulsing, setPulsing] = React.useState(false);
  // Which tasks were still running at the last look, per conversation.
  const runningRef = React.useRef<{ session: string; ids: Set<string> }>({
    session: sessionId,
    ids: new Set(),
  });

  React.useEffect(() => {
    setTasks([]);
    setOpen(false);
    setSelectedId(null);
    setError(null);
  }, [sessionId]);

  React.useEffect(() => {
    let stopped = false;
    api
      .listSessionTasks(sessionId)
      .then((next) => {
        if (stopped || !Array.isArray(next)) {
          return;
        }
        const before =
          runningRef.current.session === sessionId ? runningRef.current.ids : new Set<string>();
        const ended = next.some((t) => !isTaskActive(t.state) && before.has(t.run_id));
        runningRef.current = {
          session: sessionId,
          ids: new Set(next.filter((t) => isTaskActive(t.state)).map((t) => t.run_id)),
        };
        setTasks(next);
        onTasks(next.map((t) => t.run_id));
        onBusyBots?.([...new Set(next.filter((t) => isTaskActive(t.state)).map((t) => t.bot_id))]);
        if (ended) {
          setPulsing(true);
          window.setTimeout(() => {
            setPulsing(false);
          }, 1_400);
          onFinished();
        }
      })
      .catch(() => {
        // The conversation works without the list; the next look tries again.
      });
    return () => {
      stopped = true;
    };
  }, [api, onBusyBots, onFinished, onTasks, refreshKey, sessionId, tick]);

  const running = tasks.filter((t) => isTaskActive(t.state)).length;

  React.useEffect(() => {
    if (running === 0) {
      return;
    }
    const timer = window.setInterval(() => {
      setTick((n) => n + 1);
    }, TASK_POLL_MS);
    return () => {
      window.clearInterval(timer);
    };
  }, [running]);

  const cancel = (runId: string): void => {
    api
      .cancelRun(runId)
      .then(() => {
        setError(null);
        setTick((n) => n + 1);
      })
      .catch((err: unknown) => {
        setError(err instanceof Error ? err.message : String(err));
      });
  };

  if (tasks.length === 0) {
    return null;
  }
  const selected = tasks.find((t) => t.run_id === selectedId) ?? null;

  return (
    <div className="tasks">
      {error !== null ? (
        <Banner variant="danger" role="alert">
          {error}
        </Banner>
      ) : null}
      {open ? (
        <section className="tasks__list" aria-labelledby="tasks-heading">
          <h2 id="tasks-heading">
            <FormattedMessage id="tasks.heading" defaultMessage="Team and background tasks" />
          </h2>
          <ul>
            {[...tasks].reverse().map((task) => (
              <li key={task.run_id}>
                <button
                  type="button"
                  className="tasks__item"
                  onClick={() => {
                    setSelectedId(task.run_id);
                    setOpen(false);
                  }}
                >
                  <span className="tasks__title">{task.title}</span>
                  <small>
                    {task.bot_name !== "" ? (
                      <>
                        <strong>{task.bot_name}</strong>
                        {" · "}
                        {task.kind === "thread" ? (
                          <FormattedMessage id="tasks.kindThread" defaultMessage="Conversation" />
                        ) : (
                          <FormattedMessage id="tasks.kindTask" defaultMessage="Task" />
                        )}
                        {" · "}
                      </>
                    ) : null}
                    <StateLabel state={task.state} waiting={task.waiting} /> ·{" "}
                    <Elapsed task={task} />
                  </small>
                  {task.failure !== null && task.failure !== undefined && task.failure !== "" ? (
                    <small className="tasks__failure">{task.failure}</small>
                  ) : null}
                  {task.reply !== null && task.reply !== undefined && task.reply !== "" ? (
                    <small className="tasks__reply">{task.reply.slice(0, 160)}</small>
                  ) : null}
                </button>
                {onOpenSession ? (
                  <Button
                    variant="ghost"
                    size="sm"
                    onClick={() => {
                      if (onOpenSession(task.task_session_id)) {
                        setOpen(false);
                      } else {
                        setSelectedId(task.run_id);
                        setOpen(false);
                      }
                    }}
                  >
                    <ExternalLink size={14} aria-hidden="true" />
                    <FormattedMessage id="tasks.open" defaultMessage="Open" />
                  </Button>
                ) : null}
                {isTaskActive(task.state) ? (
                  <Button
                    variant="ghost"
                    size="sm"
                    onClick={() => {
                      cancel(task.run_id);
                    }}
                  >
                    <FormattedMessage id="tasks.cancel" defaultMessage="Cancel" />
                  </Button>
                ) : null}
              </li>
            ))}
          </ul>
        </section>
      ) : null}
      <button
        type="button"
        className="tasks__pill"
        data-pulse={pulsing}
        aria-expanded={open}
        onClick={() => {
          setOpen((prev) => !prev);
        }}
      >
        {running > 0 ? (
          <FormattedMessage
            id="tasks.runningCount"
            defaultMessage="{count, plural, one {# task} other {# tasks}} running in the background"
            values={{ count: running }}
          />
        ) : (
          <FormattedMessage
            id="tasks.count"
            defaultMessage="{count, plural, one {# background task} other {# background tasks}}"
            values={{ count: tasks.length }}
          />
        )}
        {open ? (
          <ChevronDown size={14} aria-hidden="true" />
        ) : (
          <ChevronUp size={14} aria-hidden="true" />
        )}
      </button>
      {selected ? (
        <TaskDialog
          task={selected}
          onClose={() => {
            setSelectedId(null);
          }}
          onCancel={cancel}
        />
      ) : null}
    </div>
  );
}
