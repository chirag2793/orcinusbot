/**
 * Spec 017: tell the person when a long job finishes, fails or needs them, so they can walk
 * away. Uses the browser's own notifications, only after the person turned them on in
 * Settings and the browser granted permission, and only while the tab is in the background.
 */

const SETTING_KEY = "uggla.notifyJobs";

function storage(): Storage | null {
  try {
    return typeof window !== "undefined" ? window.localStorage : null;
  } catch {
    return null;
  }
}

export function notificationsSupported(): boolean {
  return typeof window !== "undefined" && "Notification" in window;
}

export function jobNotificationsEnabled(): boolean {
  return storage()?.getItem(SETTING_KEY) === "on";
}

/** Turns job notifications on (asking the browser first) or off. Returns the new state. */
export async function setJobNotifications(on: boolean): Promise<boolean> {
  if (!on) {
    storage()?.removeItem(SETTING_KEY);
    return false;
  }
  if (!notificationsSupported()) {
    return false;
  }
  const permission =
    Notification.permission === "default"
      ? await Notification.requestPermission()
      : Notification.permission;
  if (permission !== "granted") {
    storage()?.removeItem(SETTING_KEY);
    return false;
  }
  storage()?.setItem(SETTING_KEY, "on");
  return true;
}

export type JobEvent = "finished" | "failed" | "needs_approval";

/** Shows one notification for a job, when enabled and the page is not in front. */
export function notifyJob(event: JobEvent, title: string, tag: string): void {
  if (!jobNotificationsEnabled() || !notificationsSupported()) {
    return;
  }
  if (Notification.permission !== "granted" || document.visibilityState === "visible") {
    return;
  }
  const heading =
    event === "finished"
      ? "Job finished"
      : event === "failed"
        ? "Job stopped"
        : "A job needs your approval";
  try {
    // The tag replaces an earlier notification for the same job instead of stacking.
    new Notification(heading, { body: title.slice(0, 140), tag: `uggla-${tag}-${event}` });
  } catch {
    // Some browsers only allow notifications from a service worker; the in-app list still shows it.
  }
}
