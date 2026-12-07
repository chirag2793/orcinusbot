import { afterEach, describe, expect, it, vi } from "vitest";
import {
  deliverVoiceTranscript,
  detectPlatformKind,
  getPlatformCapabilities,
  normalizeVoiceTranscriptPayload,
  resetPlatformAdapterForTest,
  setPlatformAdapterForTest,
  VOICE_TRANSCRIPT_DOM_EVENT,
  VOICE_TRANSCRIPT_TAURI_EVENT,
  type PlatformCapabilities,
  type TauriInternals,
  type VoiceTranscriptEvent,
} from "./platform.ts";

describe("platform capabilities", () => {
  afterEach(() => {
    resetPlatformAdapterForTest();
    delete window.__TAURI_INTERNALS__;
  });

  describe("web fallback", () => {
    it("detects web platform and provides clean fallback capabilities", async () => {
      expect(detectPlatformKind()).toBe("web");

      const platform = getPlatformCapabilities();
      expect(platform.kind).toBe("web");

      const bio = await platform.requestBiometricConfirm("Approve vault fill");
      expect(bio.confirmed).toBe(false);
      expect(bio.method).toBe("unsupported");
      expect(typeof bio.reason).toBe("string");

      const push = await platform.registerPushNotifications();
      expect(push.supported).toBe(false);
      expect(push.granted).toBe(false);

      const hotkeys = await platform.registerHotkeys([
        { id: "ptt", accelerator: "CommandOrControl+Shift+V", description: "Push to talk" },
      ]);
      expect(hotkeys.supported).toBe(false);
      expect(hotkeys.registeredIds).toEqual([]);
      hotkeys.unsubscribe();
    });

    it("receives web DOM voice transcripts with autoSubmit forced to false and unsubscribes cleanly", () => {
      const platform = getPlatformCapabilities();
      const received: VoiceTranscriptEvent[] = [];

      const unsubscribe = platform.onVoiceTranscript((evt) => {
        received.push(evt);
      });

      window.dispatchEvent(
        new CustomEvent(VOICE_TRANSCRIPT_DOM_EVENT, {
          detail: { text: "Check routine logs", isFinal: true, autoSubmit: true },
        }),
      );

      expect(received).toEqual([
        {
          text: "Check routine logs",
          isFinal: true,
          autoSubmit: false,
        },
      ]);

      unsubscribe();

      window.dispatchEvent(
        new CustomEvent(VOICE_TRANSCRIPT_DOM_EVENT, {
          detail: { text: "Ignored after unsubscribe" },
        }),
      );

      expect(received).toHaveLength(1);
    });
  });

  describe("simulated Tauri desktop embedding", () => {
    it("detects tauri-desktop and wires voice, biometrics, and hotkeys", async () => {
      const unlistenSpy = vi.fn();
      let ipcHandler: ((payload: unknown) => void) | undefined;

      const invokeMock = vi.fn((cmd: string) => {
        if (cmd === "orcinus_biometric_confirm") {
          return Promise.resolve(true);
        }
        if (cmd === "orcinus_register_hotkeys") {
          return Promise.resolve(["ptt"]);
        }
        return Promise.resolve(undefined);
      });

      const internals: TauriInternals = {
        platform: "linux",
        isMobile: false,
        invoke: invokeMock as NonNullable<TauriInternals["invoke"]>,
        listen: vi.fn((event: string, handler: (payload: unknown) => void) => {
          expect(event).toBe(VOICE_TRANSCRIPT_TAURI_EVENT);
          ipcHandler = handler;
          return Promise.resolve(unlistenSpy);
        }),
      };

      window.__TAURI_INTERNALS__ = internals;

      expect(detectPlatformKind()).toBe("tauri-desktop");
      const platform = getPlatformCapabilities();
      expect(platform.kind).toBe("tauri-desktop");

      const events: VoiceTranscriptEvent[] = [];
      const unsubscribe = platform.onVoiceTranscript((evt) => {
        events.push(evt);
      });

      // Allow async listen promise to resolve
      await Promise.resolve();

      ipcHandler?.({ payload: { text: "Draft status update", isFinal: true, source: "whisper" } });
      expect(events).toEqual([
        {
          text: "Draft status update",
          isFinal: true,
          source: "whisper",
          autoSubmit: false,
        },
      ]);

      unsubscribe();
      expect(unlistenSpy).toHaveBeenCalledTimes(1);

      const bio = await platform.requestBiometricConfirm("Sign approval");
      expect(bio).toEqual({ confirmed: true, method: "biometric" });
      expect(invokeMock).toHaveBeenCalledWith("orcinus_biometric_confirm", {
        reason: "Sign approval",
      });

      const push = await platform.registerPushNotifications();
      expect(push.supported).toBe(false);

      const hotkeys = await platform.registerHotkeys([
        { id: "ptt", accelerator: "Ctrl+Shift+V", description: "Push to talk" },
      ]);
      expect(hotkeys.supported).toBe(true);
      expect(hotkeys.registeredIds).toEqual(["ptt"]);
      hotkeys.unsubscribe();
      expect(invokeMock).toHaveBeenCalledWith("orcinus_unregister_hotkeys", { ids: ["ptt"] });
    });

    it("fails closed if biometric invoke throws", async () => {
      window.__TAURI_INTERNALS__ = {
        platform: "macos",
        invoke: vi.fn().mockRejectedValue(new Error("User cancelled")),
      };

      const bio = await getPlatformCapabilities().requestBiometricConfirm();
      expect(bio).toEqual({
        confirmed: false,
        method: "biometric",
        reason: "Biometric confirmation failed",
      });
    });
  });

  describe("simulated Tauri mobile embedding", () => {
    it("detects tauri-mobile and wires push notifications and biometrics", async () => {
      const invokeMock = vi.fn((cmd: string) => {
        if (cmd === "orcinus_register_push") {
          return Promise.resolve({ granted: true });
        }
        if (cmd === "orcinus_biometric_confirm") {
          return Promise.resolve(false);
        }
        return Promise.resolve(undefined);
      });

      window.__TAURI_INTERNALS__ = {
        platform: "ios",
        isMobile: true,
        invoke: invokeMock as NonNullable<TauriInternals["invoke"]>,
      };

      expect(detectPlatformKind()).toBe("tauri-mobile");
      const platform = getPlatformCapabilities();
      expect(platform.kind).toBe("tauri-mobile");

      const push = await platform.registerPushNotifications();
      expect(push).toEqual({ supported: true, granted: true });

      const bio = await platform.requestBiometricConfirm();
      expect(bio).toEqual({
        confirmed: false,
        method: "biometric",
        reason: "Biometric confirmation declined",
      });

      const hotkeys = await platform.registerHotkeys([
        { id: "ptt", accelerator: "Ctrl+Shift+V", description: "Push to talk" },
      ]);
      expect(hotkeys.supported).toBe(false);
    });
  });

  describe("test adapter injection", () => {
    it("allows overriding and resetting platform capabilities via setPlatformAdapterForTest", async () => {
      const mockAdapter: PlatformCapabilities = {
        kind: "tauri-mobile",
        onVoiceTranscript: () => () => {},
        requestBiometricConfirm: () => Promise.resolve({ confirmed: true, method: "biometric" }),
        registerPushNotifications: () => Promise.resolve({ supported: true, granted: true }),
        registerHotkeys: () =>
          Promise.resolve({
            supported: false,
            registeredIds: [],
            unsubscribe: () => {},
          }),
      };

      setPlatformAdapterForTest(mockAdapter);
      expect(getPlatformCapabilities()).toBe(mockAdapter);
      expect((await getPlatformCapabilities().requestBiometricConfirm()).confirmed).toBe(true);

      setPlatformAdapterForTest(null);
      expect(getPlatformCapabilities().kind).toBe("web");
    });
  });

  describe("deliverVoiceTranscript (voice-no-autosend invariant)", () => {
    it("appends transcript to empty or non-empty drafts and never auto-submits", () => {
      expect(deliverVoiceTranscript("", "  Hello Orcinus  ")).toEqual({
        nextDraft: "Hello Orcinus",
        insertedText: "Hello Orcinus",
        autoSubmit: false,
      });

      expect(deliverVoiceTranscript("Summarize", "today's alerts")).toEqual({
        nextDraft: "Summarize today's alerts",
        insertedText: "today's alerts",
        autoSubmit: false,
      });

      expect(deliverVoiceTranscript("Summarize ", "today's alerts")).toEqual({
        nextDraft: "Summarize today's alerts",
        insertedText: "today's alerts",
        autoSubmit: false,
      });
    });

    it("inserts transcript at an explicit cursor position without auto-submitting", () => {
      const delivery = deliverVoiceTranscript("Run deploy now", "staging", 10);
      expect(delivery).toEqual({
        nextDraft: "Run deploy staging now",
        insertedText: "staging",
        autoSubmit: false,
      });
    });

    it("ignores empty transcripts and strips any forged autoSubmit flag in payloads", () => {
      expect(deliverVoiceTranscript("Keep draft", "   ")).toEqual({
        nextDraft: "Keep draft",
        insertedText: "",
        autoSubmit: false,
      });

      const forgedPayload = normalizeVoiceTranscriptPayload({
        text: "Execute transfer",
        autoSubmit: true,
      });
      expect(forgedPayload).toEqual({
        text: "Execute transfer",
        isFinal: true,
        autoSubmit: false,
      });
    });
  });
});
