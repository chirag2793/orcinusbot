import type * as React from "react";
import { Avatar } from "../../avatars/Avatar";
import "../../avatars/Avatar.css";
import spriteUrl from "../../avatars/avatars-sprite.svg?url";
import type { AvatarMood } from "../../avatars/avatar-types";
import { lookOf } from "../../avatars/botLook";

/** Decorative: the bot's name is always written next to it. */
export function BotAvatar({
  name,
  config,
  size = 28,
  mood = "idle",
}: {
  readonly name: string;
  readonly config?: Readonly<Record<string, unknown>> | undefined;
  readonly size?: number;
  readonly mood?: AvatarMood;
}): React.ReactElement {
  const look = lookOf(name, config);
  return (
    <span className="bot-avatar" aria-hidden="true">
      <Avatar shape={look.shape} color={look.color} size={size} mood={mood} spriteUrl={spriteUrl} />
    </span>
  );
}
