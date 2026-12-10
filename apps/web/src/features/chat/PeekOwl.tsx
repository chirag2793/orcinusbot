import * as React from "react";

const HEAD =
  "M12 -30 C36 2 70 36 118 50 C134 55 142 58 150 58 C158 58 166 55 182 50 C230 36 264 2 288 -30 C302 12 307 70 302 152 C298 236 236 298 150 298 C64 298 2 236 -2 152 C-7 70 -2 12 12 -30 Z";
const BEAK = "M132 214L168 214L150 258Z";

/** How long the owl keeps watching the text after the last keystroke. */
const TYPING_SETTLE_MS = 700;

/**
 * The Uggla owl peeking in from the right edge of the message box while there is a draft.
 * It blinks now and then and glances towards the text while you type. Decorative: hidden
 * from assistive technology. With reduced motion it simply appears and disappears.
 */
export function PeekOwl({ draft }: { readonly draft: string }): React.ReactElement {
  const [typing, setTyping] = React.useState(false);
  const first = React.useRef(true);

  React.useEffect(() => {
    // Not on mount: a restored draft should not look like typing.
    if (first.current) {
      first.current = false;
      return undefined;
    }
    if (draft.length === 0) {
      setTyping(false);
      return undefined;
    }
    setTyping(true);
    const timer = window.setTimeout(() => {
      setTyping(false);
    }, TYPING_SETTLE_MS);
    return () => {
      window.clearTimeout(timer);
    };
  }, [draft]);

  return (
    <span
      className="composer__peek"
      data-visible={draft.length > 0}
      data-typing={typing}
      aria-hidden="true"
    >
      <span className="peek-owl">
        <svg viewBox="-25.24 -41.24 350.48 350.48" focusable="false">
          <path className="brand-mark__ink" d={HEAD} strokeWidth="9" strokeLinejoin="round" />
          <g className="owl-eye">
            <circle className="brand-mark__amber" cx="88" cy="170" r="58" />
            <circle className="brand-mark__pupil peek-owl__pupil" cx="95" cy="176" r="27" />
          </g>
          <g className="owl-eye">
            <circle className="brand-mark__amber" cx="212" cy="170" r="58" />
            <circle className="brand-mark__pupil peek-owl__pupil" cx="205" cy="176" r="27" />
          </g>
          <path className="brand-mark__beak" d={BEAK} strokeWidth="8" strokeLinejoin="round" />
        </svg>
      </span>
    </span>
  );
}
