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

/**
 * The orca shapes from before the rename, in their old order. A bot saved with one of them
 * keeps a chosen look: it gets the owl in the same position of the new set.
 */
const LEGACY_SHAPES = [
  "pebble",
  "fin",
  "fluke",
  "wave",
  "bubble",
  "iceberg",
  "splash",
  "shell",
  "drop",
  "kelp",
  "reef",
  "pod",
] as const;

/**
 * Colours for a bot that has not chosen one: the calm ones that sit with the app's navy and
 * teal. The bright ones (coral, tide, anemone...) stay available as a deliberate choice, and so
 * does Abyss, which is faint on dark backgrounds.
 */
export const FALLBACK_COLORS: readonly AvatarColor[] = [
  "deep-blue",
  "lagoon",
  "kelp",
  "sand",
  "fog",
];

function storedShape(value: unknown): AvatarShape | undefined {
  const current = AVATAR_SHAPES.find((shape) => shape === value);
  if (current) {
    return current;
  }
  const legacy = LEGACY_SHAPES.findIndex((shape) => shape === value);
  return legacy >= 0 ? AVATAR_SHAPES[legacy] : undefined;
}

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
    shape: storedShape(stored.shape) ?? AVATAR_SHAPES[sum % AVATAR_SHAPES.length] ?? "snowy",
    color:
      AVATAR_COLOR_IDS.find((color) => color === stored.color) ??
      FALLBACK_COLORS[sum % FALLBACK_COLORS.length] ??
      "deep-blue",
  };
}
