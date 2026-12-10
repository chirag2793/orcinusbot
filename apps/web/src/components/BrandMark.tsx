import type * as React from "react";

/**
 * The Uggla owl head, from `assets/logo/svg/uggla-symbol-*.svg`. This is the small-size cut
 * (no facial disc, larger eyes and pupils) the logo pack prescribes below ~48 px.
 */
const HEAD =
  "M12 -30 C36 2 70 36 118 50 C134 55 142 58 150 58 C158 58 166 55 182 50 C230 36 264 2 288 -30 C302 12 307 70 302 152 C298 236 236 298 150 298 C64 298 2 236 -2 152 C-7 70 -2 12 12 -30 Z";
const BEAK = "M132 214L168 214L150 258Z";

/**
 * The Uggla logo as inline SVG, so it stays sharp at any size and takes its colours from
 * the app's theme (`--brand-ink`, `--brand-amber`, `--brand-pupil`) instead of the system's.
 * The eyes blink now and then, like the README logo, unless reduced motion is on. Decorative.
 */
export function BrandMark({ size = 28 }: { readonly size?: number }): React.ReactElement {
  return (
    <svg
      className="brand-mark"
      viewBox="-25.24 -41.24 350.48 350.48"
      width={size}
      height={size}
      aria-hidden="true"
      focusable="false"
    >
      <path className="brand-mark__ink" d={HEAD} strokeWidth="9" strokeLinejoin="round" />
      <g className="owl-eye">
        <circle className="brand-mark__amber" cx="88" cy="170" r="58" />
        <circle className="brand-mark__pupil" cx="95" cy="176" r="27" />
      </g>
      <g className="owl-eye">
        <circle className="brand-mark__amber" cx="212" cy="170" r="58" />
        <circle className="brand-mark__pupil" cx="205" cy="176" r="27" />
      </g>
      <path className="brand-mark__beak" d={BEAK} strokeWidth="8" strokeLinejoin="round" />
    </svg>
  );
}
