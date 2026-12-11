import * as React from "react";
import { FormattedMessage, useIntl } from "react-intl";
import type { BotRecord, MemoryItem } from "../../api/types";
import { Badge, Banner, Button, Card, ConfirmDialog, Textarea } from "../../components/ui";
import { formatExplicitTimestamp } from "../../i18n";
import { useUgglaApp } from "../../state/sessionStore";
import { BotPicker } from "./BotPicker";

const MAX_MEMORY_BYTES = 2048;

function describe(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

function tooLong(text: string): boolean {
  return new TextEncoder().encode(text).length > MAX_MEMORY_BYTES;
}

/** What each bot remembers: read it, correct it, remove it, and approve what it picked up from
 *  untrusted content before it is allowed to shape later answers. */
export function MemoryView({
  bot: fixedBot,
}: {
  /** Set when the view sits inside one bot's own panel: that bot is used and no picker shows. */
  readonly bot?: BotRecord | undefined;
} = {}): React.ReactElement {
  const { api } = useUgglaApp();
  const intl = useIntl();
  const [picked, setPicked] = React.useState<BotRecord | null>(null);
  const bot = fixedBot ?? picked;
  const Root = fixedBot ? "section" : "main";
  const Heading = fixedBot ? "h3" : "h1";
  const [items, setItems] = React.useState<readonly MemoryItem[] | null>(null);
  const [error, setError] = React.useState<string | null>(null);
  const [reload, setReload] = React.useState(0);
  const [draft, setDraft] = React.useState("");
  const [editing, setEditing] = React.useState<{ id: string; text: string } | null>(null);
  const [removing, setRemoving] = React.useState<MemoryItem | null>(null);

  const botId = bot?.id ?? null;
  React.useEffect(() => {
    if (botId === null) {
      return;
    }
    let stopped = false;
    api
      .listMemories(botId)
      .then((next) => {
        if (!stopped) {
          setItems(next);
          setError(null);
        }
      })
      .catch((err: unknown) => {
        if (!stopped) {
          setError(describe(err));
        }
      });
    return () => {
      stopped = true;
    };
  }, [api, botId, reload]);

  const refresh = (): void => {
    setReload((n) => n + 1);
  };
  const act = (work: Promise<unknown>): void => {
    work.then(refresh).catch((err: unknown) => {
      setError(describe(err));
    });
  };

  const tooLongError = (text: string): { error: string } | Record<string, never> =>
    tooLong(text)
      ? {
          error: intl.formatMessage({
            id: "memory.tooLong",
            defaultMessage: "A memory is at most 2048 bytes.",
          }),
        }
      : {};

  const pending = (items ?? []).filter((m) => m.status === "pending");
  const active = (items ?? []).filter((m) => m.status === "active");

  const row = (memory: MemoryItem): React.ReactElement => {
    const isEditing = editing?.id === memory.id;
    return (
      <li key={memory.id} className="stack">
        <Card>
          {isEditing ? (
            <div className="stack">
              <Textarea
                label={intl.formatMessage({
                  id: "memory.editLabel",
                  defaultMessage: "Edit memory",
                })}
                value={editing.text}
                onChange={(event) => {
                  setEditing({ id: memory.id, text: event.target.value });
                }}
                {...tooLongError(editing.text)}
              />
              <div>
                <Button
                  size="sm"
                  disabled={editing.text.trim() === "" || tooLong(editing.text)}
                  onClick={() => {
                    act(api.editMemory(memory.id, editing.text.trim()));
                    setEditing(null);
                  }}
                >
                  <FormattedMessage id="memory.save" defaultMessage="Save" />
                </Button>{" "}
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => {
                    setEditing(null);
                  }}
                >
                  <FormattedMessage id="memory.cancel" defaultMessage="Cancel" />
                </Button>
              </div>
            </div>
          ) : (
            <div className="stack">
              <p>{memory.content}</p>
              <small>
                {formatExplicitTimestamp(memory.created_at, "UTC")}{" "}
                {memory.tainted_source ? (
                  <Badge variant="taint">
                    <FormattedMessage
                      id="memory.tainted"
                      defaultMessage="Learned from untrusted content"
                    />
                  </Badge>
                ) : null}
                {memory.status === "pending" ? (
                  <Badge variant="warning">
                    <FormattedMessage
                      id="memory.pending"
                      defaultMessage="Waiting for your approval"
                    />
                  </Badge>
                ) : null}
              </small>
              <div>
                {memory.status === "pending" ? (
                  <>
                    <Button
                      size="sm"
                      onClick={() => {
                        act(api.approveMemory(memory.id));
                      }}
                    >
                      <FormattedMessage id="memory.approve" defaultMessage="Approve" />
                    </Button>{" "}
                  </>
                ) : null}
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={() => {
                    setEditing({ id: memory.id, text: memory.content });
                  }}
                >
                  <FormattedMessage id="memory.edit" defaultMessage="Edit" />
                </Button>{" "}
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => {
                    setRemoving(memory);
                  }}
                >
                  <FormattedMessage id="memory.delete" defaultMessage="Delete" />
                </Button>
              </div>
            </div>
          )}
        </Card>
      </li>
    );
  };

  return (
    <Root className="stack" aria-labelledby="memory-title">
      <header className="stack">
        <Heading id="memory-title">
          <FormattedMessage id="memory.title" defaultMessage="Memory" />
        </Heading>
        <p className="ui-card__description">
          <FormattedMessage
            id="memory.description"
            defaultMessage="What each bot remembers about you and your work. Correct or remove anything; nothing learned from untrusted content is used until you approve it."
          />
        </p>
      </header>
      {error !== null ? (
        <Banner variant="danger" role="alert">
          {error}
        </Banner>
      ) : null}
      <div className={fixedBot ? "stack" : "pages"}>
        {fixedBot ? null : (
          <BotPicker
            selectedId={botId}
            onSelect={(next) => {
              setItems(null);
              setPicked(next);
            }}
          />
        )}
        <div className="stack">
          {bot !== null ? (
            <Card>
              <div className="stack">
                <Textarea
                  label={intl.formatMessage(
                    {
                      id: "memory.addLabel",
                      defaultMessage: "Teach {botName} something to remember",
                    },
                    { botName: bot.name },
                  )}
                  value={draft}
                  onChange={(event) => {
                    setDraft(event.target.value);
                  }}
                  {...tooLongError(draft)}
                />
                <div>
                  <Button
                    size="sm"
                    disabled={draft.trim() === "" || tooLong(draft)}
                    onClick={() => {
                      act(api.addMemory(bot.id, draft.trim()));
                      setDraft("");
                    }}
                  >
                    <FormattedMessage id="memory.add" defaultMessage="Remember this" />
                  </Button>
                </div>
              </div>
            </Card>
          ) : null}
          {items !== null && items.length === 0 ? (
            <p>
              <FormattedMessage
                id="memory.empty"
                defaultMessage="Nothing remembered yet. Tell the bot something above, or it will pick things up as you work together."
              />
            </p>
          ) : null}
          {pending.length > 0 ? (
            <section className="stack" aria-label="Pending">
              <h2>
                <FormattedMessage id="memory.pendingTitle" defaultMessage="Needs your approval" />
              </h2>
              <ul className="stack">{pending.map(row)}</ul>
            </section>
          ) : null}
          {active.length > 0 ? (
            <section className="stack" aria-label="Remembered">
              <h2>
                <FormattedMessage id="memory.activeTitle" defaultMessage="Remembered" />
              </h2>
              <ul className="stack">{active.map(row)}</ul>
            </section>
          ) : null}
        </div>
      </div>
      <ConfirmDialog
        open={removing !== null}
        onOpenChange={(open) => {
          if (!open) {
            setRemoving(null);
          }
        }}
        title={intl.formatMessage({
          id: "memory.deleteTitle",
          defaultMessage: "Forget this?",
        })}
        description={removing?.content ?? ""}
        confirmLabel={intl.formatMessage({ id: "memory.delete", defaultMessage: "Delete" })}
        onConfirm={() => {
          if (removing !== null) {
            act(api.deleteMemory(removing.id));
          }
          setRemoving(null);
        }}
      />
    </Root>
  );
}
