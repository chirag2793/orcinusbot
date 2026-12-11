import type * as React from "react";
import { useIntl } from "react-intl";
import type { BotRecord } from "../../api/types";
import { BotAvatar } from "./BotAvatar";

/** What has been typed after a leading `@`, when the caret is in it. The server sends a message
 *  that starts with `@Name` to that bot, so only a mention at the start is offered. */
export interface MentionQuery {
  readonly query: string;
  /** Where the `@` is in the draft. */
  readonly start: number;
}

export function mentionQuery(text: string, caret: number): MentionQuery | null {
  const head = text.slice(0, caret);
  const trimmed = head.trimStart();
  if (!trimmed.startsWith("@") || trimmed.includes("\n")) {
    return null;
  }
  return { query: trimmed.slice(1), start: head.length - trimmed.length };
}

/** The bots whose names start with what was typed, other than the one in this conversation. */
export function mentionMatches(
  bots: readonly BotRecord[],
  ownBotId: string | undefined,
  query: string,
): readonly BotRecord[] {
  const typed = query.toLowerCase();
  return bots.filter((b) => b.id !== ownBotId && b.name.trim().toLowerCase().startsWith(typed));
}

/** The draft with the typed mention completed to the bot's name, and where the caret goes. */
export function completeMention(
  draft: string,
  mention: MentionQuery,
  caret: number,
  bot: BotRecord,
): { readonly draft: string; readonly caret: number } {
  const before = draft.slice(0, mention.start);
  const after = draft.slice(caret).replace(/^\s+/, "");
  const inserted = `@${bot.name.trim()} `;
  return { draft: `${before}${inserted}${after}`, caret: before.length + inserted.length };
}

export function MentionMenu({
  id,
  bots,
  activeIndex,
  onPick,
}: {
  readonly id: string;
  readonly bots: readonly BotRecord[];
  readonly activeIndex: number;
  readonly onPick: (bot: BotRecord) => void;
}): React.ReactElement {
  const intl = useIntl();
  return (
    <div
      id={id}
      role="listbox"
      className="mention-menu"
      aria-label={intl.formatMessage({
        id: "chat.mentionLabel",
        defaultMessage: "Bots you can mention",
      })}
    >
      {bots.map((bot, index) => (
        <div
          key={bot.id}
          id={`${id}-${String(index)}`}
          role="option"
          tabIndex={-1}
          aria-selected={index === activeIndex}
          className="mention-menu__item"
          // The box keeps focus; a mouse press must not take it away.
          onMouseDown={(event) => {
            event.preventDefault();
            onPick(bot);
          }}
        >
          <BotAvatar name={bot.name} config={bot.config} size={24} />
          <span>{bot.name}</span>
        </div>
      ))}
    </div>
  );
}
