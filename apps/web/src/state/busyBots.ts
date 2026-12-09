import * as React from "react";

/**
 * Which bots are working right now. Kept outside React state on purpose: the chat reports it
 * on every run start and stop, and only the sidebar needs to redraw for it.
 */
const bySource = new Map<string, readonly string[]>();
const listeners = new Set<() => void>();
let snapshot: ReadonlySet<string> = new Set();

function rebuild(): void {
  snapshot = new Set([...bySource.values()].flat());
  for (const listener of listeners) {
    listener();
  }
}

/** Each source (the open chat, its tasks) replaces its own list of busy bots. */
export function reportBusy(source: string, botIds: readonly string[]): void {
  const before = bySource.get(source) ?? [];
  if (before.length === botIds.length && before.every((id, i) => id === botIds[i])) {
    return;
  }
  if (botIds.length === 0) {
    bySource.delete(source);
  } else {
    bySource.set(source, botIds);
  }
  rebuild();
}

export function useBusyBotIds(): ReadonlySet<string> {
  return React.useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    () => snapshot,
    () => snapshot,
  );
}
