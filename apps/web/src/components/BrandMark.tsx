import type * as React from "react";

/** OrcinusBot mark: a dorsal fin breaking a wave. Original artwork. */
export function BrandMark({ size = 28 }: { readonly size?: number }): React.ReactElement {
  return (
    <svg width={size} height={size} viewBox="0 0 32 32" aria-hidden="true" focusable="false">
      <circle cx="16" cy="16" r="16" fill="#12405a" />
      <path d="M9 21c3-8 7-12 13-13-2 4-2 8 0 13z" fill="#ffffff" />
      <path
        d="M4 22c3-2 5-2 8 0s5 2 8 0 5-2 8 0"
        fill="none"
        stroke="#4cc4dc"
        strokeWidth="2.4"
        strokeLinecap="round"
      />
    </svg>
  );
}
