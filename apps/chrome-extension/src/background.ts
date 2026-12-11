/**
 * Uggla MV3 background service worker (011 US4 / R5).
 *
 * Security invariants:
 * - Off by default until paired via native messaging host (`com.uggla.extdriver`).
 * - Never requests `cookies`, `webRequest`, or blanket `host_permissions`.
 * - Every action operates only on the user-chosen active tab after per-origin
 *   runtime permission grant and host approval.
 */

const NATIVE_HOST_NAME = "com.uggla.extdriver";

export interface PairingState {
  paired: boolean;
  pairingId: string | null;
  botId: string | null;
  policyLocked: boolean;
}

let state: PairingState = {
  paired: false,
  pairingId: null,
  botId: null,
  policyLocked: false,
};

let nativePort: chrome.runtime.Port | null = null;

export function disconnectAndRevoke(reason: string): void {
  if (nativePort !== null && state.pairingId !== null) {
    nativePort.postMessage({
      type: "revoke",
      pairing_id: state.pairingId,
      reason,
    });
    nativePort.disconnect();
  }
  nativePort = null;
  state = {
    paired: false,
    pairingId: null,
    botId: null,
    policyLocked: reason === "policy_locked",
  };
}

export async function ensureOriginPermission(originPattern: string): Promise<boolean> {
  return chrome.permissions.request({ origins: [originPattern] });
}

export function connectNativeHost(): chrome.runtime.Port {
  if (nativePort !== null) {
    return nativePort;
  }
  const port = chrome.runtime.connectNative(NATIVE_HOST_NAME);
  port.onMessage.addListener((msg: Record<string, unknown>) => {
    if (msg.type === "revoke" || msg.code === "policy_locked") {
      disconnectAndRevoke(String(msg.reason ?? msg.code ?? "revoked"));
    } else if (msg.type === "pair_ack" || msg.type === "hello_ack") {
      state = {
        paired: true,
        pairingId: String(msg.pairing_id ?? ""),
        botId: String(msg.bot_id ?? ""),
        policyLocked: false,
      };
    }
  });
  port.onDisconnect.addListener(() => {
    nativePort = null;
    state = { ...state, paired: false };
  });
  nativePort = port;
  return port;
}
