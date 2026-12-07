/**
 * OrcinusBot avatar. No runtime dependencies besides React.
 *
 *   import { Avatar } from "./Avatar";
 *   import "./Avatar.css"; // mood animations (optional)
 *
 *   <Avatar shape="fin" color="tide" size={48} mood="idle" title="Harbor" />
 *
 * Each bot stores just `{ shape, color, mood }`.
 * Host `avatars-sprite.svg` at `/avatars-sprite.svg`, or pass `spriteUrl`.
 */
import type { CSSProperties } from "react";
import {
  AVATAR_COLORS,
  AVATAR_SHAPE_META,
  type AvatarColor,
  type AvatarMood,
  type AvatarShape,
} from "./avatar-types";

export type { AvatarColor, AvatarMood, AvatarShape };
export { AVATAR_COLORS, AVATAR_SHAPES, AVATAR_MOODS, AVATAR_DEFAULT } from "./avatar-types";

export const DEFAULT_SPRITE_URL = "/avatars-sprite.svg";

export type AvatarProps = {
  shape: AvatarShape;
  color: AvatarColor;
  size?: number;
  mood?: AvatarMood;
  /** Accessible name, e.g. the bot's name. Also used as a native tooltip. */
  title?: string;
  /** Override the sprite URL. Default: /avatars-sprite.svg */
  spriteUrl?: string;
  className?: string;
};

function cx(...parts: Array<string | false | undefined>): string {
  return parts.filter(Boolean).join(" ");
}

export function Avatar({
  shape,
  color,
  size = 48,
  mood = "idle",
  title,
  spriteUrl = DEFAULT_SPRITE_URL,
  className,
}: AvatarProps) {
  const pal = AVATAR_COLORS[color];
  const meta = AVATAR_SHAPE_META.find((s) => s.id === shape);
  const shapeName = meta?.name ?? shape;
  const label = title ?? `${shapeName}, ${pal.name}`;

  const svgStyle: CSSProperties = {
    width: size,
    height: size,
    color: pal.hex,
    // Auto-enable the eye-patch outline on Sand, Amber, and Fog.
    ...(pal.patchOutline ? ({ ["--patch-outline"]: "1.1" } as CSSProperties) : {}),
  };

  return (
    <span
      className={cx("orc-avatar", `orc-avatar--${mood}`, className)}
      data-mood={mood}
      data-shape={shape}
      data-color={color}
      style={{ width: size, height: size, color: pal.hex }}
    >
      <svg
        width={size}
        height={size}
        viewBox="0 0 64 64"
        role="img"
        aria-label={label}
        style={svgStyle}
      >
        {title ? <title>{title}</title> : null}
        <use href={`${spriteUrl}#orc-${shape}`} />
      </svg>
    </span>
  );
}

export default Avatar;
