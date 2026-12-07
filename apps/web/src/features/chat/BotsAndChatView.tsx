import * as React from "react";
import { ArrowUp, Monitor, Settings2, Square, Wrench, Trash2 } from "lucide-react";
import { FormattedMessage, useIntl } from "react-intl";
import { ApiError } from "../../api/client";
import {
  createInitialAgentEventState,
  reduceAgentEvent,
  selectToolCalls,
  type AgentEventStoreState,
  type RunStreamState,
  type ToolCallEntry,
} from "../../api/eventReducer";
import type { MessageView } from "../../api/types";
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
  const maybe = msg as MessageView & { readonly created_at?: unknown };
  if (typeof maybe.created_at === "string") {
    return maybe.created_at;
  }
  return capturedTimestamps.get(msg.id) ?? new Date().toISOString();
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
      readonly run: RunStreamState;
      readonly toolCalls: readonly ToolCallEntry[];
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
  const { run, toolCalls, timestamp } = item;
  return (
    <article data-timeline-item="true" data-run-id={run.runId} className="turn turn--assistant">
      <span className="sr-only">assistant</span>
      {toolCalls.map((entry) => (
        <details key={entry.callId} className="tool-line">
          <summary>
            <Wrench size={14} aria-hidden="true" /> <span>{entry.tool}</span>{" "}
            <span className="tool-line__status">{entry.status}</span>{" "}
            {entry.tainted ? <TaintBadge /> : null}
          </summary>
          <div className="tool-line__detail">
            <div>
              <strong>
                <FormattedMessage id="chat.toolArgsLabel" defaultMessage="Args (redacted):" />
              </strong>{" "}
              <code>{entry.argsRedacted}</code>
            </div>
            {entry.summaryRedacted !== null ? (
              <div>
                <strong>
                  <FormattedMessage id="chat.toolResultLabel" defaultMessage="Result (redacted):" />
                </strong>{" "}
                <code>{entry.summaryRedacted}</code>
              </div>
            ) : null}
          </div>
        </details>
      ))}
      {run.text.length > 0 ? (
        <div className="turn__body">
          <SafeMarkdown content={run.text} />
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
    bots,
    selectedBot,
    selectedSession,
    loading,
    errorMessage,
    auditFeedback,
    dialog,
    setDialog,
    setError,
    selectBot,
    createSession,
  } = useWorkspace();
  const selectedSessionId = selectedSession?.id ?? null;

  const [wsState, setWsState] = React.useState(appWsState);
  React.useEffect(() => {
    setWsState(appWsState);
  }, [appWsState]);

  const [showComputer, setShowComputer] = React.useState(false);
  const [messages, setMessages] = React.useState<MessageView[]>([]);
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

  // Load messages & subscribe WS for selectedSessionId
  React.useEffect(() => {
    // Keep only what was just sent to the session being opened.
    setMessages((prev) => prev.filter((m) => sentRef.current.get(m.id) === selectedSessionId));
    if (!selectedSessionId) {
      return;
    }
    let cancelled = false;
    ws.subscribe(selectedSessionId);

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

    return () => {
      cancelled = true;
      ws.unsubscribe(selectedSessionId);
    };
  }, [api, selectedSessionId, setError, ws]);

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
    const runs = (sessionEvents?.runOrder ?? []).flatMap((id) => sessionEvents?.runs[id] ?? []);
    // A stored reply that is also in the live stream would show twice.
    const streamed = new Set(runs.map((r) => r.text).filter((text) => text.length > 0));
    const items: TimelineItem[] = messages
      .filter((m) => m.role !== "assistant" || !streamed.has(m.content))
      .map((message) => ({
        kind: "message",
        key: `msg-${message.id}`,
        message,
        timestamp: getMessageTimestamp(message, capturedTimestampsRef.current),
      }));

    for (const run of runs) {
      items.push({
        kind: "run",
        key: `run-${run.runId}`,
        run,
        toolCalls: selectToolCalls(eventState, selectedSessionId ?? "", run.runId),
        timestamp: runTimestampsRef.current.get(run.runId) ?? new Date().toISOString(),
      });
    }
    return items;
  }, [eventState, messages, selectedSessionId, sessionEvents]);

  // Follow new output while pinned to the bottom
  React.useEffect(() => {
    if (timelineEl && pinnedToBottom && timelineEl.scrollHeight > timelineEl.clientHeight) {
      timelineEl.scrollTop = timelineEl.scrollHeight;
    }
  }, [pinnedToBottom, timelineEl, timelineItems]);

  const runStateKey = timelineItems
    .map((item) => (item.kind === "run" ? `${item.run.runId}:${item.run.state}` : ""))
    .join("");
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
            <InlineApprovals sessionId={selectedSessionId} refreshKey={runStateKey} />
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

        {empty ? (
          <div className="chat-column chat-bots">
            <h2>
              <FormattedMessage id="chat.yourBots" defaultMessage="Your bots" />
            </h2>
            {loading ? (
              <p>
                <FormattedMessage id="common.loading" defaultMessage="Loading..." />
              </p>
            ) : bots.length === 0 ? (
              <p>
                <FormattedMessage
                  id="bots.empty"
                  defaultMessage="No bots configured yet. Create a bot to start chatting."
                />
              </p>
            ) : (
              <ul>
                {bots.map((bot) => (
                  <li key={bot.id} className="bot-card-item">
                    <button
                      type="button"
                      className="bot-card"
                      aria-pressed={bot.id === selectedBot?.id}
                      onClick={() => {
                        selectBot(bot.id);
                      }}
                    >
                      <BotAvatar name={bot.name} config={bot.config} size={36} />
                      <span>
                        <strong>{bot.name}</strong>
                        <small>{getBotModel(bot)}</small>
                      </span>
                    </button>
                    <button
                      type="button"
                      className="icon-button bot-card-item__delete"
                      aria-label={intl.formatMessage(
                        { id: "bots.deleteNamed", defaultMessage: "Delete {botName}" },
                        { botName: bot.name },
                      )}
                      onClick={() => {
                        selectBot(bot.id);
                        setDialog("delete");
                      }}
                    >
                      <Trash2 size={16} aria-hidden="true" />
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        ) : null}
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
            <LazyComputerPanel embedded />
          </React.Suspense>
        </aside>
      ) : null}
    </div>
  );
}
