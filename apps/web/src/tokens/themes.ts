export type ThemeName = "light" | "dark" | "high-contrast";

export const THEMES: readonly ThemeName[] = ["light", "dark", "high-contrast"];

export const DEFAULT_THEME: ThemeName = "light";

export const THEME_ATTRIBUTE = "data-theme";

export interface ThemeDescriptor {
  readonly id: ThemeName;
  readonly messageId: string;
  readonly defaultLabel: string;
}

export const THEME_DESCRIPTORS: Readonly<Record<ThemeName, ThemeDescriptor>> = {
  light: {
    id: "light",
    messageId: "theme.light",
    defaultLabel: "Light",
  },
  dark: {
    id: "dark",
    messageId: "theme.dark",
    defaultLabel: "Dark",
  },
  "high-contrast": {
    id: "high-contrast",
    messageId: "theme.highContrast",
    defaultLabel: "High contrast",
  },
};

export function isThemeName(value: unknown): value is ThemeName {
  return value === "light" || value === "dark" || value === "high-contrast";
}

/**
 * Applies the selected theme via `[data-theme="..."]` on the root element (`<html>` by default).
 * Theme preference is kept in memory / DOM attribute rather than browser storage.
 */
export function applyTheme(theme: ThemeName, target?: HTMLElement): void {
  const root = target ?? (typeof document !== "undefined" ? document.documentElement : undefined);
  if (!root) {
    return;
  }
  const changing =
    root.getAttribute(THEME_ATTRIBUTE) !== null && root.getAttribute(THEME_ATTRIBUTE) !== theme;
  if (changing) {
    // Colours ease across for a moment instead of flipping.
    root.classList.add("theme-fading");
    window.setTimeout(() => {
      root.classList.remove("theme-fading");
    }, 350);
  }
  root.setAttribute(THEME_ATTRIBUTE, theme);
}

export function getAppliedTheme(target?: HTMLElement): ThemeName {
  const root = target ?? (typeof document !== "undefined" ? document.documentElement : undefined);
  if (!root) {
    return DEFAULT_THEME;
  }
  const attr = root.getAttribute(THEME_ATTRIBUTE);
  return isThemeName(attr) ? attr : DEFAULT_THEME;
}

export function getSystemPreferredTheme(): ThemeName {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return DEFAULT_THEME;
  }
  if (window.matchMedia("(prefers-contrast: more)").matches) {
    return "high-contrast";
  }
  if (window.matchMedia("(prefers-color-scheme: dark)").matches) {
    return "dark";
  }
  return "light";
}

export function prefersReducedMotion(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return false;
  }
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}
