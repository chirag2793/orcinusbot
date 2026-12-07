import * as React from "react";
import { Bot, SquarePen } from "lucide-react";
import { FormattedMessage, useIntl } from "react-intl";
import { BotAvatar } from "./BotAvatar";
import { useWorkspace } from "./workspace";

/** Sidebar list of conversations across all bots. */
export function ConversationList({ onOpen }: { readonly onOpen?: () => void }): React.ReactElement {
  const intl = useIntl();
  const { bots, sessions, selectedSession, selectSession, startNewChat, setDialog } =
    useWorkspace();
  const [query, setQuery] = React.useState("");
  const untitled = intl.formatMessage({ id: "chat.untitled", defaultMessage: "Untitled chat" });

  const rows = sessions
    .map((s) => ({
      session: s,
      title: s.title ?? untitled,
      bot: bots.find((b) => b.id === s.bot_id)?.name ?? "",
      config: bots.find((b) => b.id === s.bot_id)?.config,
    }))
    .filter((r) => `${r.title} ${r.bot}`.toLowerCase().includes(query.trim().toLowerCase()));

  return (
    <div className="side-chats">
      <div className="side-actions">
        <button
          type="button"
          className="side-action"
          onClick={() => {
            startNewChat();
            onOpen?.();
          }}
        >
          <SquarePen size={16} aria-hidden="true" />
          <FormattedMessage id="chat.newChat" defaultMessage="New chat" />
        </button>
        <button
          type="button"
          className="side-action"
          onClick={() => {
            setDialog("create");
          }}
        >
          <Bot size={16} aria-hidden="true" />
          <FormattedMessage id="bots.create" defaultMessage="Create bot" />
        </button>
      </div>

      <input
        type="search"
        className="side-search"
        value={query}
        aria-label={intl.formatMessage({
          id: "chat.search",
          defaultMessage: "Search conversations",
        })}
        placeholder={intl.formatMessage({
          id: "chat.searchPlaceholder",
          defaultMessage: "Search…",
        })}
        onChange={(e) => {
          setQuery(e.target.value);
        }}
      />

      <ul
        className="side-list"
        aria-label={intl.formatMessage({
          id: "chat.conversations",
          defaultMessage: "Conversations",
        })}
      >
        {rows.map((row) => (
          <li key={row.session.id}>
            <button
              type="button"
              className="side-chat"
              aria-current={row.session.id === selectedSession?.id ? "true" : undefined}
              onClick={() => {
                selectSession(row.session);
                onOpen?.();
              }}
            >
              <BotAvatar name={row.bot} config={row.config} />
              <span className="side-chat__text">
                <span className="side-chat__bot">{row.bot}</span>
                <span className="side-chat__title">{row.title}</span>
              </span>
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}
