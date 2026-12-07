import type * as React from "react";

/** Initial on a sea-coloured tile; the shade is stable per name. */
export function BotAvatar({
  name,
  large = false,
}: {
  readonly name: string;
  readonly large?: boolean;
}): React.ReactElement {
  let sum = 0;
  for (let i = 0; i < name.length; i += 1) {
    sum += name.charCodeAt(i);
  }
  const shade = sum % 4;
  return (
    <span
      className={`bot-avatar bot-avatar--${String(shade)}${large ? " bot-avatar--lg" : ""}`}
      aria-hidden="true"
    >
      {name.trim().charAt(0).toUpperCase() || "?"}
    </span>
  );
}
