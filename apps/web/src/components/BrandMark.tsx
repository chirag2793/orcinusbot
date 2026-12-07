import type * as React from "react";
import iconUrl from "../assets/brand-icon.png";

/** OrcinusBot app icon, copied from `assets/branding/icon.png`. Decorative. */
export function BrandMark({ size = 28 }: { readonly size?: number }): React.ReactElement {
  return <img src={iconUrl} width={size} height={size} alt="" />;
}
