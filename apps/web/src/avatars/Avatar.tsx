/**
 * Uggla bot avatar. Dependency-free apart from React.
 *
 *   import { Avatar } from "./Avatar";
 *   import "./Avatar.css";
 *
 *   <Avatar shape="snowy" color="tide" size={48} mood="idle" title="Harbor" />
 *
 * A bot stores just { shape, color, mood }.
 * Serve avatars-sprite.svg at /avatars-sprite.svg, or pass `spriteUrl`.
 */
import type { CSSProperties } from "react";
import {
  AVATAR_COLORS,
  AVATAR_SHAPE_META,
  type AvatarColor,
  type AvatarMood,
  type AvatarShape,
} from "./avatar-types";

export type { AvatarColor, AvatarMood, AvatarShape, BotAvatar } from "./avatar-types";
export {
  AVATAR_COLORS,
  AVATAR_DEFAULT,
  AVATAR_MOODS,
  AVATAR_SHAPES,
  AVATAR_SHAPE_META,
} from "./avatar-types";

export const DEFAULT_SPRITE_URL = "/avatars-sprite.svg";
const NAVY = "#0B2239";
const LIGHT_RIM = "rgba(244,241,234,.85)";

export type AvatarProps = {
  shape: AvatarShape;
  color: AvatarColor;
  size?: number;
  mood?: AvatarMood;
  /** Accessible name, usually the bot's name. Falls back to "<Shape> owl, <Color>". */
  title?: string;
  /** Where the sprite lives. Default "/avatars-sprite.svg". */
  spriteUrl?: string;
  /** Force the light rim on or off. Default: on only for Abyss. */
  rim?: boolean;
  className?: string;
};

const cx = (...p: Array<string | false | undefined>) => p.filter(Boolean).join(" ");

export function Avatar({
  shape,
  color,
  size = 48,
  mood = "idle",
  title,
  spriteUrl = DEFAULT_SPRITE_URL,
  rim,
  className,
}: AvatarProps) {
  const pal = AVATAR_COLORS[color];
  const shapeName = AVATAR_SHAPE_META.find((s) => s.id === shape)?.name ?? shape;
  const label = title ?? `${shapeName} owl, ${pal.name}`;

  // Strokes are in 64-unit space: keep the visible line about 1px at every size.
  const stroke = Math.max(2.2, 128 / size);
  const vars: Record<string, string | number> = {};
  if (pal.outline) {
    vars["--ug-rim-color"] = NAVY;
    vars["--ug-rim"] = stroke;
    vars["--ug-line-color"] = NAVY;
    vars["--ug-line"] = Math.min(2.4, Math.max(0.9, 48 / size));
  } else if (rim ?? pal.rim) {
    vars["--ug-rim-color"] = LIGHT_RIM;
    vars["--ug-rim"] = stroke;
  }

  const style = { width: size, height: size, color: pal.hex, ...vars } as CSSProperties;

  return (
    <span
      className={cx("ug-avatar", className)}
      data-mood={mood}
      data-shape={shape}
      data-color={color}
      style={{ width: size, height: size }}
    >
      <svg width={size} height={size} viewBox="0 0 64 64" role="img" aria-label={label} style={style}>
        <use href={`${spriteUrl}#ug-${shape}`} />
      </svg>
    </span>
  );
}

export default Avatar;
