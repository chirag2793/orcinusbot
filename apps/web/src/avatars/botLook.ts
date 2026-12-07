import {
  AVATAR_COLOR_IDS,
  AVATAR_SHAPES,
  type AvatarColor,
  type AvatarShape,
} from "./avatar-types";

/** What a bot stores under `config.avatar`. Mood is run state, so it is never stored. */
export interface BotLook {
  readonly shape: AvatarShape;
  readonly color: AvatarColor;
}

// Abyss is a deliberate choice only: it is faint on dark backgrounds.
const FALLBACK_COLORS = AVATAR_COLOR_IDS.filter((color) => color !== "abyss");

/** The stored look, or one that is stable per name. `config` is untrusted JSON. */
export function lookOf(name: string, config?: Readonly<Record<string, unknown>>): BotLook {
  const raw = config?.["avatar"];
  const stored =
    typeof raw === "object" && raw !== null ? (raw as { shape?: unknown; color?: unknown }) : {};
  let sum = 0;
  for (let i = 0; i < name.length; i += 1) {
    sum += name.charCodeAt(i);
  }
  return {
    shape:
      AVATAR_SHAPES.find((shape) => shape === stored.shape) ??
      AVATAR_SHAPES[sum % AVATAR_SHAPES.length] ??
      "fin",
    color:
      AVATAR_COLOR_IDS.find((color) => color === stored.color) ??
      FALLBACK_COLORS[sum % FALLBACK_COLORS.length] ??
      "tide",
  };
}
