import type * as React from "react";
import type { LucideIcon } from "lucide-react";
import type { BotRecord } from "../api/types";
import { BotAvatar } from "../features/chat/BotAvatar";

export interface EmptyStateProps {
  /** The bot whose owl is shown. Without one, the icon is. */
  readonly bot?: BotRecord | null | undefined;
  readonly icon?: LucideIcon;
  readonly title: string;
  /** One sentence on what this is and what to do about it. */
  readonly children?: React.ReactNode;
  /** The one main thing to do next, usually a button. */
  readonly action?: React.ReactNode;
}

/** What a page shows when it has nothing yet: a face, a sentence, and one button. */
export function EmptyState({
  bot,
  icon: Icon,
  title,
  children,
  action,
}: EmptyStateProps): React.ReactElement {
  return (
    <div className="empty-state">
      <div className="empty-state__face" aria-hidden="true">
        {bot ? (
          <BotAvatar name={bot.name} config={bot.config} size={56} />
        ) : Icon ? (
          <Icon size={28} />
        ) : null}
      </div>
      <h2 className="empty-state__title">{title}</h2>
      {children ? <p className="empty-state__text">{children}</p> : null}
      {action ? <div className="empty-state__action">{action}</div> : null}
    </div>
  );
}
