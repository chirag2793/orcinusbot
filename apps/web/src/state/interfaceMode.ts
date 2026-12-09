import * as React from "react";

/**
 * Simple is the default: what a person needs to talk to bots and get work done. Advanced adds
 * usage, the live screen list, the vault and the raw trace of each step. It adds; it never moves
 * or removes what Simple shows, and switching loses nothing.
 */
export type InterfaceMode = "simple" | "advanced";

const STORAGE_KEY = "orcinus.interface-mode";
const listeners = new Set<() => void>();
let memory: InterfaceMode = "simple";

function read(): InterfaceMode {
  try {
    const stored = globalThis.localStorage.getItem(STORAGE_KEY);
    if (stored === "advanced" || stored === "simple") {
      return stored;
    }
  } catch {
    // Storage can be unavailable (private windows, tests); the choice then lasts for the page.
  }
  return memory;
}

export function setInterfaceMode(mode: InterfaceMode): void {
  memory = mode;
  try {
    globalThis.localStorage.setItem(STORAGE_KEY, mode);
  } catch {
    // Kept in memory only.
  }
  listeners.forEach((notify) => {
    notify();
  });
}

function subscribe(notify: () => void): () => void {
  listeners.add(notify);
  return () => {
    listeners.delete(notify);
  };
}

export function useInterfaceMode(): InterfaceMode {
  return React.useSyncExternalStore(subscribe, read, () => "simple");
}

export function useAdvancedMode(): boolean {
  return useInterfaceMode() === "advanced";
}
