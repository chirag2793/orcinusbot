import * as React from "react";
import { ArrowUp, Monitor, Settings2, Square } from "lucide-react";
import { FormattedMessage, useIntl } from "react-intl";
import { ApiError } from "../../api/client";
import { ActivityTimeline } from "../tasks/ActivityTimeline";
import { BackgroundTasks } from "../tasks/BackgroundTasks";
import {
  createInitialAgentEventState,
  reduceAgentEvent,
  selectToolCalls,
  type AgentEventStoreState,
  type RunStreamState,
  type ToolCallEntry,
} from "../../api/eventReducer";
import type { ActivityStep, MessageView, RunActivity } from "../../api/types";
import { SafeMarkdown } from "../../components/SafeMarkdown";
import { Badge, Banner, Button } from "../../components/ui";
import { formatExplicitTimestamp } from "../../i18n";
import { deliverVoiceTranscript, getPlatformCapabilities } from "../../platform";
import { useOrcinusApp } from "../../state/sessionStore";
import { APPROVER_ROLES } from "../approvals/usePendingApprovals";
import type { AvatarMood } from "../../avatars/avatar-types";
import { BotAvatar } from "./BotAvatar";
import { InlineApprovals } from "./InlineApprovals";
import { getBotModel, useWorkspace } from "./workspace";

const LazyComputerPanel = React.lazy(() =>
  import("../liveview/LiveViewPanel").then((m) => ({ default: m.LiveViewPanel })),
);

const ITEM_HEIGHT_ESTIMATE = 72;
const DEFAULT_VIEWPORT_HEIGHT = 600;
const WINDOW_OVERSCAN = 6;

function getMessageTimestamp(
  msg: MessageView,
  capturedTimestamps: ReadonlyMap<string, string>,
): string {
  return msg.created_at ?? capturedTimestamps.get(msg.id) ?? new Date().toISOString();
}

function isRunActive(state: RunStreamState["state"]): boolean {
  return (
    state === "queued" ||
    state === "running" ||
    state === "paused_lease" ||
    state === "suspended_approval"
  );
}

function moodFor(state: RunStreamState["state"] | null): AvatarMood {
  switch (state) {
    case "queued":
      return "thinking";
    case "running":
      return "working";
    case "suspended_approval":
      return "needs-approval";
    case "needs_attention":
    case "failed":
      return "error";
    default:
      return "idle";
  }
}

/** One reply, from the live stream or from what the server stored. */
interface RunTurn {
  readonly runId: string;
  readonly state: RunStreamState["state"];
  readonly steps: readonly ActivityStep[];
  readonly reply: string;
  readonly tainted: boolean;
  readonly error: string | null;
}

/** Text after the last tool call is the reply; earlier text stays in its place. */
function liveTurn(run: RunStreamState, toolCalls: readonly ToolCallEntry[]): RunTurn {
  const byId = new Map(toolCalls.map((entry) => [entry.callId, entry]));
  const last = run.segments.at(-1);
  const reply = last?.kind === "note" ? last.text : "";
  const earlier = last?.kind === "note" ? run.segments.slice(0, -1) : run.segments;
  const steps = earlier.flatMap<ActivityStep>((segment) => {
    if (segment.kind === "note") {
      return [{ kind: "note", text: segment.text }];
    }
    const entry = byId.get(segment.callId);
    return entry
      ? [
          {
            kind: "tool",
            call_id: entry.callId,
            tool: entry.tool,
            args_redacted: entry.argsRedacted,
            summary_redacted: entry.summaryRedacted,
            tainted: entry.tainted,
            status: entry.status,
          },
        ]
      : [];
  });
  return {
    runId: run.runId,
    state: run.state,
    steps,
    reply,
    tainted: run.tainted,
    error: run.error,
  };
}

type TimelineItem =
  | {
      readonly kind: "message";
      readonly key: string;
      readonly message: MessageView;
      readonly timestamp: string;
    }
  | {
      readonly kind: "run";
      readonly key: string;
      readonly run: RunTurn;
      readonly timestamp: string;
    };

function Timestamp({
  iso,
  timeZone,
}: {
  readonly iso: string;
  readonly timeZone: string;
}): React.ReactElement {
  return (
    <time className="chat-time" dateTime={iso}>
      {formatExplicitTimestamp(iso, timeZone)}
    </time>
  );
}

function TaintBadge(): React.ReactElement {
  return (
    <Badge variant="taint">
      <FormattedMessage id="approvals.taintedBadge" defaultMessage="Tainted input" />
    </Badge>
  );
}

const TimelineMessageRow = React.memo(function TimelineMessageRow({
  item,
  timeZone,
}: {
  readonly item: Extract<TimelineItem, { kind: "message" }>;
  readonly timeZone: string;
}): React.ReactElement {
  const { message, timestamp } = item;
  return (
    <article
      data-timeline-item="true"
      data-message-id={message.id}
      className={`turn turn--${message.role}`}
    >
      <span className="sr-only">{message.role}</span>
      <div className="turn__body">
        <SafeMarkdown content={message.content} />
      </div>
      <div className="turn__meta">
        {message.tainted ? <TaintBadge /> : null}
        <Timestamp iso={timestamp} timeZone={timeZone} />
      </div>
    </article>
  );
});

function RunStatus({ state }: { readonly state: RunStreamState["state"] }): React.ReactElement {
  switch (state) {
    case "completed":
      return <></>;
    case "cancelled":
      return <FormattedMessage id="chat.runCancelled" defaultMessage="Cancelled" />;
    case "failed":
      return <FormattedMessage id="chat.runFailed" defaultMessage="Failed" />;
    case "suspended_approval":
      return <FormattedMessage id="chat.runWaiting" defaultMessage="Waiting for approval" />;
    case "paused_lease":
      return (
        <FormattedMessage id="chat.runPaused" defaultMessage="Paused while you have control" />
      );
    default:
      return <FormattedMessage id="chat.runWorking" defaultMessage="Working…" />;
  }
}

const TimelineRunRow = React.memo(function TimelineRunRow({
  item,
  timeZone,
}: {
  readonly item: Extract<TimelineItem, { kind: "run" }>;
  readonly timeZone: string;
}): React.ReactElement {
  const { run, timestamp } = item;
  return (
    <article data-timeline-item="true" data-run-id={run.runId} className="turn turn--assistant">
      <span className="sr-only">assistant</span>
      <ActivityTimeline steps={run.steps} />
      {run.reply.length > 0 ? (
        <div className="turn__body">
          <SafeMarkdown content={run.reply} />
        </div>
      ) : null}
      <div className="turn__meta">
        {run.tainted ? <TaintBadge /> : null}
        <span className="turn__state">
          <RunStatus state={run.state} />
        </span>
        <Timestamp iso={timestamp} timeZone={timeZone} />
      </div>
      {run.error !== null ? (
        <Banner variant="danger" role="alert">
          {run.error}
        </Banner>
      ) : null}
    </article>
  );
});

export function BotsAndChatView(): React.ReactElement {
  const intl = useIntl();
  const { api, ws, wsState: appWsState, timeZone, hasRole } = useOrcinusApp();
  const {
    selectedBot,
    selectedSession,
    errorMessage,
    auditFeedback,
    dialog,
    setDialog,
    setError,
    createSession,
  } = useWorkspace();
  const selectedSessionId = selectedSession?.id ?? null;

  const [wsState, setWsState] = React.useState(appWsState);
  React.useEffect(() => {
    setWsState(appWsState);
  }, [appWsState]);

  const [showComputer, setShowComputer] = React.useState(false);
  const [messages, setMessages] = React.useState<MessageView[]>([]);
  const [storedRuns, setStoredRuns] = React.useState<{
    readonly session: string;
    readonly runs: readonly RunActivity[];
  }>({ session: "", runs: [] });
  const [reloadKey, setReloadKey] = React.useState(0);
  const [taskRunIds, setTaskRunIds] = React.useState<readonly string[]>([]);
  const capturedTimestampsRef = React.useRef<Map<string, string>>(new Map());
  const runTimestampsRef = React.useRef<Map<string, string>>(new Map());
  const sentRef = React.useRef<Map<string, string>>(new Map());

  const [eventState, setEventState] = React.useState<AgentEventStoreState>(() =>
    createInitialAgentEventState(),
  );
  const [draft, setDraft] = React.useState("");
  const [isSending, setIsSending] = React.useState(false);
  const [voiceNotice, setVoiceNotice] = React.useState(false);
  const composerRef = React.useRef<HTMLTextAreaElement | null>(null);

  const [timelineEl, setTimelineEl] = React.useState<HTMLDivElement | null>(null);
  const [scrollTop, setScrollTop] = React.useState(0);
  const [viewportHeight, setViewportHeight] = React.useState(DEFAULT_VIEWPORT_HEIGHT);
  const [pinnedToBottom, setPinnedToBottom] = React.useState(true);

  // Connect WS & subscribe to incoming frames
  React.useEffect(() => {
    const unsubState = ws.onStateChange((next) => {
      setWsState(next);
    });
    ws.connect();
    setWsState(ws.connectionState);
    const unsubFrame = ws.onFrame((frame) => {
      if ("delta" in frame || "tool_call" in frame || "run_state" in frame) {
        const runId =
          "delta" in frame
            ? frame.delta.run_id
            : "tool_call" in frame
              ? frame.tool_call.run_id
              : frame.run_state.run_id;
        if (!runTimestampsRef.current.has(runId)) {
          runTimestampsRef.current.set(runId, new Date().toISOString());
        }
      }
      setEventState((prev) => reduceAgentEvent(prev, frame));
    });
    return () => {
      unsubState();
      unsubFrame();
    };
  }, [ws]);

  // Subscribe WS for selectedSessionId
  React.useEffect(() => {
    // Keep only what was just sent to the session being opened.
    setMessages((prev) => prev.filter((m) => sentRef.current.get(m.id) === selectedSessionId));
    setTaskRunIds([]);
    if (!selectedSessionId) {
      return;
    }
    ws.subscribe(selectedSessionId);
    return () => {
      ws.unsubscribe(selectedSessionId);
    };
  }, [selectedSessionId, ws]);

  // Load stored messages and activity; again when a background task reports back
  React.useEffect(() => {
    if (!selectedSessionId) {
      return;
    }
    let cancelled = false;

    void api
      .listMessages(selectedSessionId)
      .then((loaded) => {
        if (cancelled) {
          return;
        }
        const nowIso = new Date().toISOString();
        for (const msg of loaded) {
          if (!capturedTimestampsRef.current.has(msg.id)) {
            capturedTimestampsRef.current.set(msg.id, nowIso);
          }
        }
        setMessages((prev) => [
          ...loaded,
          ...prev.filter((m) => !loaded.some((l) => l.id === m.id)),
        ]);
        setPinnedToBottom(true);
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setError(err instanceof Error ? err.message : "Failed to load messages");
        }
      });

    void api
      .listSessionRuns(selectedSessionId)
      .then((runs) => {
        if (!cancelled && Array.isArray(runs)) {
          setStoredRuns({ session: selectedSessionId, runs });
        }
      })
      .catch(() => {
        // Messages still show; only the stored activity is missing.
      });

    return () => {
      cancelled = true;
    };
  }, [api, reloadKey, selectedSessionId, setError]);

  const handleTaskFinished = React.useCallback(() => {
    setReloadKey((n) => n + 1);
  }, []);

  // Subscribe to voice transcript events (never auto-sends)
  React.useEffect(() => {
    const platform = getPlatformCapabilities();
    return platform.onVoiceTranscript((event) => {
      const cursor = composerRef.current?.selectionStart ?? undefined;
      setDraft((prev) => deliverVoiceTranscript(prev, event, cursor).nextDraft);
      setVoiceNotice(true);
    });
  }, []);

  // Measure timeline viewport height when available
  React.useEffect(() => {
    if (!timelineEl) {
      return;
    }
    const updateHeight = (): void => {
      if (timelineEl.clientHeight > 0) {
        setViewportHeight(timelineEl.clientHeight);
      }
    };
    updateHeight();
    if (typeof ResizeObserver === "undefined") {
      return;
    }
    const observer = new ResizeObserver(updateHeight);
    observer.observe(timelineEl);
    return () => {
      observer.disconnect();
    };
  }, [timelineEl]);

  const handleSendMessage = async (event: React.SyntheticEvent): Promise<void> => {
    event.preventDefault();
    const trimmed = draft.trim();
    if (!trimmed || !selectedBot || isSending) {
      return;
    }
    setIsSending(true);
    setError(null);
    setVoiceNotice(false);
    try {
      // The first message of a new chat names it.
      const sessionId = selectedSessionId ?? (await createSession(trimmed.slice(0, 48)))?.id;
      if (!sessionId) {
        return;
      }
      const resp = await api.postMessage(sessionId, {
        content: trimmed,
        model: getBotModel(selectedBot),
      });
      const nowIso = new Date().toISOString();
      capturedTimestampsRef.current.set(resp.message_id, nowIso);
      runTimestampsRef.current.set(resp.run_id, nowIso);
      sentRef.current.set(resp.message_id, sessionId);
      setMessages((prev) =>
        prev.some((m) => m.id === resp.message_id)
          ? prev
          : [
              ...prev,
              {
                id: resp.message_id,
                seq: resp.seq,
                role: "user",
                content: trimmed,
                tainted: false,
              },
            ],
      );
      setDraft("");
      setPinnedToBottom(true);
    } catch (err: unknown) {
      setError(
        err instanceof ApiError || err instanceof Error ? err.message : "Failed to send message",
      );
    } finally {
      setIsSending(false);
    }
  };

  const handleCancelRun = React.useCallback(
    (runId: string) => {
      ws.send({ type: "cancel", run_id: runId });
      void api.cancelRun(runId).catch((err: unknown) => {
        setError(err instanceof Error ? err.message : "Failed to cancel run");
      });
    },
    [api, setError, ws],
  );

  // Build unified timeline items (persisted messages + live streamed runs)
  const sessionEvents = selectedSessionId ? eventState.sessions[selectedSessionId] : undefined;

  const timelineItems = React.useMemo<readonly TimelineItem[]>(() => {
    const live = (sessionEvents?.runOrder ?? []).flatMap((id) => sessionEvents?.runs[id] ?? []);
    const stored = storedRuns.session === selectedSessionId ? storedRuns.runs : [];
    const storedById = new Map(stored.map((r) => [r.run_id, r]));
    const liveIds = new Set(live.map((r) => r.runId));

    const turns: { turn: RunTurn; timestamp: string }[] = live.map((run) => ({
      turn: liveTurn(run, selectToolCalls(eventState, selectedSessionId ?? "", run.runId)),
      timestamp:
        storedById.get(run.runId)?.created_at ??
        runTimestampsRef.current.get(run.runId) ??
        new Date().toISOString(),
    }));
    // Steps of replies the live stream no longer holds, for instance after a restart.
    for (const run of stored) {
      if (!liveIds.has(run.run_id) && run.steps.length > 0) {
        turns.push({
          turn: {
            runId: run.run_id,
            state: run.state,
            steps: run.steps,
            reply: run.reply ?? "",
            tainted: run.tainted,
            error: null,
          },
          timestamp: run.created_at,
        });
      }
    }

    // A stored reply that is also shown as part of a run would show twice.
    const shown = new Set(turns.map((t) => t.turn.reply).filter((text) => text.length > 0));
    for (const run of live) {
      if (run.text.length > 0) {
        shown.add(run.text);
      }
    }
    const items: TimelineItem[] = messages
      // Tool results are shown inside the run that produced them.
      .filter((m) => m.role !== "tool" && (m.role !== "assistant" || !shown.has(m.content)))
      .map((message) => ({
        kind: "message",
        key: `msg-${message.id}`,
        message,
        timestamp: getMessageTimestamp(message, capturedTimestampsRef.current),
      }));

    for (const { turn, timestamp } of turns) {
      items.push({ kind: "run", key: `run-${turn.runId}`, run: turn, timestamp });
    }
    return items.sort((a, b) => Date.parse(a.timestamp) - Date.parse(b.timestamp));
  }, [eventState, messages, selectedSessionId, sessionEvents, storedRuns]);

  // Follow new output while pinned to the bottom
  React.useEffect(() => {
    if (timelineEl && pinnedToBottom && timelineEl.scrollHeight > timelineEl.clientHeight) {
      timelineEl.scrollTop = timelineEl.scrollHeight;
    }
  }, [pinnedToBottom, timelineEl, timelineItems]);

  const runStateKey = timelineItems
    .map((item) => (item.kind === "run" ? `${item.run.runId}:${item.run.state}` : ""))
    .join("");
  // A task is started by a tool call, so a new call is a reason to look again.
  const toolCallCount = timelineItems.reduce(
    (n, item) => n + (item.kind === "run" ? item.run.steps.length : 0),
    0,
  );
  const activeRunId = timelineItems.reduce<string | null>(
    (found, item) => (item.kind === "run" && isRunActive(item.run.state) ? item.run.runId : found),
    null,
  );

  const lastRunState = timelineItems.reduce<RunStreamState["state"] | null>(
    (found, item) => (item.kind === "run" ? item.run.state : found),
    null,
  );
  const avatarMood = moodFor(lastRunState);

  // Compute virtualised window
  const totalCount = timelineItems.length;
  const effectiveViewportHeight = viewportHeight > 0 ? viewportHeight : DEFAULT_VIEWPORT_HEIGHT;
  const visibleCount = Math.max(1, Math.ceil(effectiveViewportHeight / ITEM_HEIGHT_ESTIMATE));

  let startIndex = 0;
  let endIndex = totalCount;
  if (totalCount > 0) {
    if (pinnedToBottom) {
      endIndex = totalCount;
      startIndex = Math.max(0, totalCount - visibleCount - WINDOW_OVERSCAN);
    } else {
      const rawStart = Math.max(0, Math.floor(scrollTop / ITEM_HEIGHT_ESTIMATE));
      startIndex = Math.max(0, rawStart - WINDOW_OVERSCAN);
      endIndex = Math.min(totalCount, rawStart + visibleCount + WINDOW_OVERSCAN * 2);
    }
  }

  const topSpacerHeight = startIndex * ITEM_HEIGHT_ESTIMATE;
  const bottomSpacerHeight = Math.max(0, (totalCount - endIndex) * ITEM_HEIGHT_ESTIMATE);
  const visibleItems = timelineItems.slice(startIndex, endIndex);

  const handleTimelineScroll = (event: React.UIEvent<HTMLDivElement>): void => {
    const el = event.currentTarget;
    const nextScrollTop = el.scrollTop;
    setScrollTop(nextScrollTop);
    if (el.scrollHeight > el.clientHeight) {
      const nearBottom = nextScrollTop + el.clientHeight >= el.scrollHeight - 40;
      setPinnedToBottom(nearBottom);
    } else {
      setPinnedToBottom(false);
    }
  };

  const empty = totalCount === 0;
  const botName = selectedBot?.name ?? "";

  return (
    <div className="chat" data-computer={showComputer ? "open" : "closed"}>
      <section
        aria-label={intl.formatMessage({ id: "chat.title", defaultMessage: "Chat" })}
        className={`chat-main${empty ? " chat-main--empty" : ""}`}
      >
        <header className="chat-head">
          {!empty && selectedBot ? (
            <div className="chat-head__title">
              <BotAvatar name={botName} config={selectedBot.config} mood={avatarMood} />
              <h1>{botName}</h1>
              <span>{getBotModel(selectedBot)}</span>
            </div>
          ) : (
            <div />
          )}
          <div className="chat-head__actions">
            {selectedBot ? (
              <button
                type="button"
                className="icon-button"
                aria-label={intl.formatMessage({
                  id: "bots.configure",
                  defaultMessage: "Configure bot",
                })}
                onClick={() => {
                  setDialog("configure");
                }}
              >
                <Settings2 size={18} aria-hidden="true" />
              </button>
            ) : null}
            {hasRole(APPROVER_ROLES) ? (
              <button
                type="button"
                className="icon-button"
                data-active={showComputer}
                aria-label={intl.formatMessage(
                  showComputer
                    ? { id: "chat.hideComputer", defaultMessage: "Hide computer" }
                    : { id: "chat.showComputer", defaultMessage: "Show computer" },
                )}
                onClick={() => {
                  setShowComputer((prev) => !prev);
                }}
              >
                <Monitor size={18} aria-hidden="true" />
              </button>
            ) : null}
          </div>
        </header>

        {wsState === "reconnecting" ? (
          <Banner variant="warning" role="status">
            <FormattedMessage
              id="chat.reconnectingBanner"
              defaultMessage="Reconnecting to real-time stream..."
            />
          </Banner>
        ) : null}
        {auditFeedback ? (
          <Banner variant="info" role="status">
            {auditFeedback}
          </Banner>
        ) : null}
        {errorMessage && dialog === null ? (
          <Banner variant="danger" role="alert">
            {errorMessage}
          </Banner>
        ) : null}

        {empty ? (
          <h1 className="chat-hero">
            <FormattedMessage id="chat.hero" defaultMessage="Start a conversation" />
          </h1>
        ) : (
          <div
            ref={setTimelineEl}
            role="log"
            aria-live="polite"
            aria-label={intl.formatMessage({
              id: "chat.timelineLabel",
              defaultMessage: "Chat timeline",
            })}
            // A scrollable log must be reachable by keyboard.
            // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
            tabIndex={0}
            data-total-count={totalCount}
            data-window-start={startIndex}
            data-window-end={endIndex}
            onScroll={handleTimelineScroll}
            className="chat-timeline"
          >
            <div className="chat-column">
              {topSpacerHeight > 0 ? (
                <div aria-hidden="true" style={{ height: `${String(topSpacerHeight)}px` }} />
              ) : null}
              {visibleItems.map((item) =>
                item.kind === "message" ? (
                  <TimelineMessageRow key={item.key} item={item} timeZone={timeZone} />
                ) : (
                  <TimelineRunRow key={item.key} item={item} timeZone={timeZone} />
                ),
              )}
              {bottomSpacerHeight > 0 ? (
                <div aria-hidden="true" style={{ height: `${String(bottomSpacerHeight)}px` }} />
              ) : null}
            </div>
          </div>
        )}

        <div className="chat-column chat-dock">
          {!pinnedToBottom && !empty ? (
            <Button
              variant="secondary"
              size="sm"
              onClick={() => {
                setPinnedToBottom(true);
              }}
            >
              <FormattedMessage id="chat.jumpToLatest" defaultMessage="Jump to latest" />
            </Button>
          ) : null}
          {sessionEvents?.errors.map((e) => (
            <Banner key={`${e.runId}-${String(e.eventSeq)}`} variant="danger" role="alert">
              {e.message}
            </Banner>
          ))}
          {selectedSessionId ? (
            <>
              <InlineApprovals
                sessionId={selectedSessionId}
                refreshKey={runStateKey}
                extraRunIds={taskRunIds}
              />
              <BackgroundTasks
                sessionId={selectedSessionId}
                refreshKey={`${runStateKey}:${String(toolCallCount)}`}
                onFinished={handleTaskFinished}
                onTasks={setTaskRunIds}
              />
            </>
          ) : null}
          {voiceNotice ? (
            <Banner variant="info" role="status">
              <FormattedMessage
                id="chat.voiceTranscriptInserted"
                defaultMessage="Voice transcript inserted into draft. Review before sending."
              />
            </Banner>
          ) : null}

          <form className="composer" onSubmit={(e) => void handleSendMessage(e)}>
            <textarea
              ref={composerRef}
              rows={2}
              value={draft}
              aria-label={intl.formatMessage({
                id: "chat.inputLabel",
                defaultMessage: "Message input",
              })}
              placeholder={intl.formatMessage(
                { id: "chat.inputPlaceholder", defaultMessage: "Send a message to {botName}..." },
                { botName: selectedBot?.name ?? "bot" },
              )}
              disabled={!selectedBot || isSending}
              onChange={(e) => {
                setDraft(e.target.value);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                  e.preventDefault();
                  e.currentTarget.form?.requestSubmit();
                }
              }}
            />
            <div className="composer__row">
              <span className="composer__chip">
                {selectedBot ? `${botName} · ${getBotModel(selectedBot)}` : null}
              </span>
              <div className="composer__buttons">
                {activeRunId ? (
                  <button
                    type="button"
                    className="round-button"
                    aria-label={intl.formatMessage({
                      id: "chat.cancelRun",
                      defaultMessage: "Cancel run",
                    })}
                    onClick={() => {
                      handleCancelRun(activeRunId);
                    }}
                  >
                    <Square size={14} aria-hidden="true" />
                  </button>
                ) : null}
                <button
                  type="submit"
                  className="round-button"
                  aria-label={intl.formatMessage({ id: "chat.send", defaultMessage: "Send" })}
                  disabled={!selectedBot || isSending || draft.trim().length === 0}
                >
                  <ArrowUp size={18} aria-hidden="true" />
                </button>
              </div>
            </div>
          </form>
        </div>
      </section>

      {showComputer ? (
        <aside
          className="chat-computer"
          aria-label={intl.formatMessage({ id: "chat.computerLabel", defaultMessage: "Computer" })}
        >
          <React.Suspense
            fallback={
              <p role="status">
                <FormattedMessage id="common.loading" defaultMessage="Loading..." />
              </p>
            }
          >
            <LazyComputerPanel
              key={selectedBot?.id ?? "none"}
              embedded
              {...(selectedBot ? { sandboxId: selectedBot.id } : {})}
            />
          </React.Suspense>
        </aside>
      ) : null}
    </div>
  );
}
