export type PlatformKind = "web" | "tauri-desktop" | "tauri-mobile";

export type UnsubscribeFn = () => void;

export interface VoiceTranscriptEvent {
  readonly text: string;
  readonly isFinal: boolean;
  readonly source?: string;
  readonly autoSubmit: false;
}

export type VoiceTranscriptListener = (event: VoiceTranscriptEvent) => void;

export interface BiometricConfirmResult {
  readonly confirmed: boolean;
  readonly method: "biometric" | "unsupported";
  readonly reason?: string;
}

export interface PushRegistrationResult {
  readonly supported: boolean;
  readonly granted: boolean;
  readonly reason?: string;
}

export interface HotkeyBinding {
  readonly id: string;
  readonly accelerator: string;
  readonly description: string;
}

export interface HotkeyRegistrationResult {
  readonly supported: boolean;
  readonly registeredIds: ReadonlyArray<string>;
  readonly unsubscribe: UnsubscribeFn;
}

export interface PlatformCapabilities {
  readonly kind: PlatformKind;
  onVoiceTranscript(cb: VoiceTranscriptListener): UnsubscribeFn;
  requestBiometricConfirm(reason?: string): Promise<BiometricConfirmResult>;
  registerPushNotifications(): Promise<PushRegistrationResult>;
  registerHotkeys(bindings?: ReadonlyArray<HotkeyBinding>): Promise<HotkeyRegistrationResult>;
}

export interface TauriInternals {
  readonly invoke?: <T = unknown>(
    cmd: string,
    args?: Readonly<Record<string, unknown>>,
  ) => Promise<T>;
  readonly listen?: (
    event: string,
    handler: (payload: unknown) => void,
  ) => UnsubscribeFn | Promise<UnsubscribeFn>;
  readonly platform?: string;
  readonly isMobile?: boolean;
  readonly metadata?: {
    readonly currentWindow?: { readonly label?: string };
  };
}

declare global {
  interface Window {
    __TAURI_INTERNALS__?: TauriInternals;
  }
}

export const VOICE_TRANSCRIPT_DOM_EVENT = "orcinus:voice-transcript";
export const VOICE_TRANSCRIPT_TAURI_EVENT = "orcinus:voice-transcript";

export interface VoiceTranscriptDelivery {
  readonly nextDraft: string;
  readonly insertedText: string;
  readonly autoSubmit: false;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

/**
 * Normalizes untrusted voice transcript payloads from DOM events or Tauri IPC,
 * enforcing the invariant that `autoSubmit` is ALWAYS `false`.
 */
export function normalizeVoiceTranscriptPayload(raw: unknown): VoiceTranscriptEvent | null {
  let candidate: unknown = raw;
  if (isRecord(raw) && "payload" in raw && raw.payload !== undefined) {
    candidate = raw.payload;
  }

  if (typeof candidate === "string") {
    return {
      text: candidate,
      isFinal: true,
      autoSubmit: false,
    };
  }

  if (!isRecord(candidate) || typeof candidate.text !== "string") {
    return null;
  }

  const isFinal = typeof candidate.isFinal === "boolean" ? candidate.isFinal : true;
  const source = typeof candidate.source === "string" ? candidate.source : undefined;

  return source !== undefined
    ? {
        text: candidate.text,
        isFinal,
        source,
        autoSubmit: false,
      }
    : {
        text: candidate.text,
        isFinal,
        autoSubmit: false,
      };
}

/**
 * Inserts or appends a voice transcript into the user's current chat input draft.
 * Invariant: NEVER auto-submits (`autoSubmit` is always `false`).
 */
export function deliverVoiceTranscript(
  currentDraft: string,
  transcript: string | Pick<VoiceTranscriptEvent, "text">,
  cursorPosition?: number,
): VoiceTranscriptDelivery {
  const rawText = typeof transcript === "string" ? transcript : transcript.text;
  const cleaned = rawText.trim();

  if (cleaned.length === 0) {
    return {
      nextDraft: currentDraft,
      insertedText: "",
      autoSubmit: false,
    };
  }

  if (
    cursorPosition !== undefined &&
    Number.isInteger(cursorPosition) &&
    cursorPosition >= 0 &&
    cursorPosition <= currentDraft.length
  ) {
    const before = currentDraft.slice(0, cursorPosition);
    const after = currentDraft.slice(cursorPosition);
    const needsLeadingSpace = before.length > 0 && !/\s$/.test(before);
    const needsTrailingSpace = after.length > 0 && !/^\s/.test(after);
    const inserted = `${needsLeadingSpace ? " " : ""}${cleaned}${needsTrailingSpace ? " " : ""}`;
    return {
      nextDraft: `${before}${inserted}${after}`,
      insertedText: cleaned,
      autoSubmit: false,
    };
  }

  if (currentDraft.length === 0) {
    return {
      nextDraft: cleaned,
      insertedText: cleaned,
      autoSubmit: false,
    };
  }

  const separator = /\s$/.test(currentDraft) ? "" : " ";
  return {
    nextDraft: `${currentDraft}${separator}${cleaned}`,
    insertedText: cleaned,
    autoSubmit: false,
  };
}

function getTauriInternals(): TauriInternals | undefined {
  if (typeof window === "undefined") {
    return undefined;
  }
  return window.__TAURI_INTERNALS__;
}

/**
 * Detects the active runtime platform from Tauri IPC globals and user-agent hints.
 */
export function detectPlatformKind(): PlatformKind {
  const internals = getTauriInternals();
  if (internals === undefined) {
    return "web";
  }

  if (internals.isMobile === true) {
    return "tauri-mobile";
  }

  const platformName = internals.platform?.toLowerCase();
  if (platformName === "android" || platformName === "ios") {
    return "tauri-mobile";
  }

  if (typeof navigator !== "undefined" && /android|iphone|ipad|ipod/i.test(navigator.userAgent)) {
    return "tauri-mobile";
  }

  return "tauri-desktop";
}

function createWebCapabilities(): PlatformCapabilities {
  return {
    kind: "web",
    onVoiceTranscript(cb: VoiceTranscriptListener): UnsubscribeFn {
      if (typeof window === "undefined") {
        return () => {};
      }
      const handler = (event: Event): void => {
        const detail = event instanceof CustomEvent ? (event.detail as unknown) : undefined;
        const normalized = normalizeVoiceTranscriptPayload(detail);
        if (normalized !== null) {
          cb(normalized);
        }
      };
      window.addEventListener(VOICE_TRANSCRIPT_DOM_EVENT, handler);
      return () => {
        window.removeEventListener(VOICE_TRANSCRIPT_DOM_EVENT, handler);
      };
    },
    requestBiometricConfirm(): Promise<BiometricConfirmResult> {
      return Promise.resolve({
        confirmed: false,
        method: "unsupported",
        reason: "Biometric confirmation is unavailable in web browsers",
      });
    },
    registerPushNotifications(): Promise<PushRegistrationResult> {
      return Promise.resolve({
        supported: false,
        granted: false,
        reason: "Push notifications require native shell or explicit Web Push setup",
      });
    },
    registerHotkeys(): Promise<HotkeyRegistrationResult> {
      return Promise.resolve({
        supported: false,
        registeredIds: [],
        unsubscribe: () => {},
      });
    },
  };
}

function createTauriCapabilities(
  kind: "tauri-desktop" | "tauri-mobile",
  internals: TauriInternals,
): PlatformCapabilities {
  return {
    kind,
    onVoiceTranscript(cb: VoiceTranscriptListener): UnsubscribeFn {
      if (internals.listen === undefined) {
        return () => {};
      }
      let disposed = false;
      let unlisten: UnsubscribeFn | undefined;

      const maybePromise = internals.listen(VOICE_TRANSCRIPT_TAURI_EVENT, (rawPayload) => {
        if (disposed) {
          return;
        }
        const normalized = normalizeVoiceTranscriptPayload(rawPayload);
        if (normalized !== null) {
          cb(normalized);
        }
      });

      if (typeof maybePromise === "function") {
        unlisten = maybePromise;
      } else {
        void maybePromise.then((fn) => {
          if (disposed) {
            fn();
          } else {
            unlisten = fn;
          }
        });
      }

      return () => {
        disposed = true;
        if (unlisten !== undefined) {
          unlisten();
          unlisten = undefined;
        }
      };
    },

    async requestBiometricConfirm(reason?: string): Promise<BiometricConfirmResult> {
      if (internals.invoke === undefined) {
        return {
          confirmed: false,
          method: "unsupported",
          reason: "Tauri invoke bridge unavailable",
        };
      }
      try {
        const args = reason !== undefined ? { reason } : {};
        const confirmed = await internals.invoke("orcinus_biometric_confirm", args);
        return confirmed === true
          ? { confirmed: true, method: "biometric" }
          : {
              confirmed: false,
              method: "biometric",
              reason: "Biometric confirmation declined",
            };
      } catch {
        return {
          confirmed: false,
          method: "biometric",
          reason: "Biometric confirmation failed",
        };
      }
    },

    async registerPushNotifications(): Promise<PushRegistrationResult> {
      if (kind !== "tauri-mobile") {
        return {
          supported: false,
          granted: false,
          reason: "Push notifications are only supported on tauri-mobile",
        };
      }
      if (internals.invoke === undefined) {
        return {
          supported: false,
          granted: false,
          reason: "Tauri invoke bridge unavailable",
        };
      }
      try {
        const res = await internals.invoke<{ granted?: boolean }>("orcinus_register_push");
        return {
          supported: true,
          granted: res.granted === true,
        };
      } catch {
        return {
          supported: true,
          granted: false,
          reason: "Push notification registration failed",
        };
      }
    },

    async registerHotkeys(
      bindings: ReadonlyArray<HotkeyBinding> = [],
    ): Promise<HotkeyRegistrationResult> {
      if (kind !== "tauri-desktop" || internals.invoke === undefined) {
        return {
          supported: false,
          registeredIds: [],
          unsubscribe: () => {},
        };
      }
      if (bindings.length === 0) {
        return {
          supported: true,
          registeredIds: [],
          unsubscribe: () => {},
        };
      }
      try {
        const registeredIds = await internals.invoke<string[]>("orcinus_register_hotkeys", {
          bindings,
        });
        const safeIds = Array.isArray(registeredIds) ? registeredIds : [];
        return {
          supported: true,
          registeredIds: safeIds,
          unsubscribe: () => {
            if (internals.invoke !== undefined && safeIds.length > 0) {
              void internals.invoke("orcinus_unregister_hotkeys", { ids: safeIds }).catch(() => {
                // Ignore cleanup failure after window teardown
              });
            }
          },
        };
      } catch {
        return {
          supported: true,
          registeredIds: [],
          unsubscribe: () => {},
        };
      }
    },
  };
}

let testPlatformAdapter: PlatformCapabilities | null = null;

/**
 * Overrides the active PlatformCapabilities adapter for unit/integration tests.
 * Pass `null` to restore automatic runtime detection.
 */
export function setPlatformAdapterForTest(adapter: PlatformCapabilities | null): void {
  testPlatformAdapter = adapter;
}

/**
 * Resets any test PlatformCapabilities adapter override.
 */
export function resetPlatformAdapterForTest(): void {
  testPlatformAdapter = null;
}

/**
 * Returns the active PlatformCapabilities implementation (test override if set,
 * Tauri desktop/mobile when embedded, or web fallback).
 */
export function getPlatformCapabilities(): PlatformCapabilities {
  if (testPlatformAdapter !== null) {
    return testPlatformAdapter;
  }

  const internals = getTauriInternals();
  const kind = detectPlatformKind();
  if (internals !== undefined && (kind === "tauri-desktop" || kind === "tauri-mobile")) {
    return createTauriCapabilities(kind, internals);
  }

  return createWebCapabilities();
}
