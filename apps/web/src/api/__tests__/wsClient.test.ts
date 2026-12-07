import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  OrcinusWsClient,
  parseWsServerFrame,
  type WebSocketLike,
  type WsConnectionState,
} from "../wsClient";
import type { WsServerFrame } from "../types";

class MockWebSocket implements WebSocketLike {
  readyState = 0; // CONNECTING
  readonly sent: string[] = [];
  closedWith: { code?: number | undefined; reason?: string | undefined } | null = null;

  onopen: ((event: unknown) => void) | null = null;
  onclose: ((event: unknown) => void) | null = null;
  onerror: ((event: unknown) => void) | null = null;
  onmessage: ((event: { data: unknown }) => void) | null = null;

  constructor(readonly url: string) {}

  send(data: string): void {
    this.sent.push(data);
  }

  close(code?: number, reason?: string): void {
    this.readyState = 3; // CLOSED
    this.closedWith = { code, reason };
    this.onclose?.({});
  }

  simulateOpen(): void {
    this.readyState = 1; // OPEN
    this.onopen?.({});
  }

  simulateMessage(data: unknown): void {
    this.onmessage?.({ data });
  }

  simulateDrop(): void {
    this.readyState = 3;
    this.onclose?.({});
  }
}

const SESSION_1 = "11111111-1111-1111-1111-111111111111";
const RUN_1 = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";

describe("OrcinusWsClient", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("subscribes on connect, tracks last_seq, and replays from last_seq on reconnect", () => {
    const sockets: MockWebSocket[] = [];
    const states: WsConnectionState[] = [];
    const frames: WsServerFrame[] = [];

    const client = new OrcinusWsClient({
      url: "wss://app.orcinus.local/v1/ws",
      baseDelayMs: 100,
      maxDelayMs: 1000,
      jitterFactor: 0,
      webSocketFactory: (url) => {
        const ws = new MockWebSocket(url);
        sockets.push(ws);
        return ws;
      },
    });

    client.onStateChange((s) => states.push(s));
    client.onFrame((f) => frames.push(f));

    client.subscribe(SESSION_1);
    client.connect();

    expect(client.connectionState).toBe("connecting");
    expect(sockets).toHaveLength(1);
    expect(sockets[0]?.url).toBe("wss://app.orcinus.local/v1/ws");

    sockets[0]?.simulateOpen();
    expect(client.connectionState).toBe("connected");
    expect(sockets[0]?.sent).toEqual([
      JSON.stringify({ type: "subscribe", session_id: SESSION_1, last_seq: 0 }),
    ]);

    sockets[0]?.simulateMessage(
      JSON.stringify({
        event_seq: 1,
        session_id: SESSION_1,
        delta: { run_id: RUN_1, text: "hi" },
      }),
    );
    sockets[0]?.simulateMessage(
      JSON.stringify({
        event_seq: 2,
        session_id: SESSION_1,
        delta: { run_id: RUN_1, text: " there" },
      }),
    );

    expect(frames).toHaveLength(2);
    expect(client.getLastSeq(SESSION_1)).toBe(2);

    // Unexpected drop -> reconnecting state + exponential backoff timer
    sockets[0]?.simulateDrop();
    expect(client.connectionState).toBe("reconnecting");

    vi.advanceTimersByTime(100);
    expect(sockets).toHaveLength(2);

    sockets[1]?.simulateOpen();
    expect(client.connectionState).toBe("connected");
    expect(sockets[1]?.sent).toEqual([
      JSON.stringify({ type: "subscribe", session_id: SESSION_1, last_seq: 2 }),
    ]);
    expect(states).toEqual(["connecting", "connected", "reconnecting", "connected"]);
  });

  it("applies exponential backoff with jitter and resets attempt count after open", () => {
    const sockets: MockWebSocket[] = [];
    const client = new OrcinusWsClient({
      url: "wss://app.orcinus.local/v1/ws",
      baseDelayMs: 100,
      maxDelayMs: 1000,
      jitterFactor: 0.2,
      randomFn: () => 0.5, // neutral jitter
      webSocketFactory: (url) => {
        const ws = new MockWebSocket(url);
        sockets.push(ws);
        return ws;
      },
    });

    expect(client.computeReconnectDelayMs(0)).toBe(100);
    expect(client.computeReconnectDelayMs(1)).toBe(200);
    expect(client.computeReconnectDelayMs(2)).toBe(400);
    expect(client.computeReconnectDelayMs(10)).toBe(1000);

    client.connect();
    sockets[0]?.simulateDrop(); // attempt 0 -> 100ms
    vi.advanceTimersByTime(99);
    expect(sockets).toHaveLength(1);
    vi.advanceTimersByTime(1);
    expect(sockets).toHaveLength(2);

    sockets[1]?.simulateDrop(); // attempt 1 -> 200ms
    vi.advanceTimersByTime(199);
    expect(sockets).toHaveLength(2);
    vi.advanceTimersByTime(1);
    expect(sockets).toHaveLength(3);

    sockets[2]?.simulateOpen(); // resets attempt counter
    sockets[2]?.simulateDrop(); // attempt 0 again -> 100ms
    vi.advanceTimersByTime(100);
    expect(sockets).toHaveLength(4);
  });

  it("discards malformed incoming frames without throwing", () => {
    const sockets: MockWebSocket[] = [];
    const frames: WsServerFrame[] = [];
    const malformed: unknown[] = [];

    const client = new OrcinusWsClient({
      url: "wss://app.orcinus.local/v1/ws",
      webSocketFactory: (url) => {
        const ws = new MockWebSocket(url);
        sockets.push(ws);
        return ws;
      },
      onMalformedFrame: (raw) => malformed.push(raw),
    });

    client.onFrame((f) => frames.push(f));
    client.connect();
    sockets[0]?.simulateOpen();

    const invalidPayloads: unknown[] = [
      "not-json{",
      JSON.stringify(null),
      JSON.stringify({ event_seq: -1, session_id: SESSION_1, delta: { run_id: RUN_1, text: "x" } }),
      JSON.stringify({
        event_seq: 1.5,
        session_id: SESSION_1,
        delta: { run_id: RUN_1, text: "x" },
      }),
      JSON.stringify({ event_seq: 1, session_id: "", delta: { run_id: RUN_1, text: "x" } }),
      JSON.stringify({ event_seq: 1, session_id: SESSION_1, unknown_variant: {} }),
      JSON.stringify({
        event_seq: 1,
        session_id: SESSION_1,
        tool_result: {
          run_id: RUN_1,
          call_id: "1",
          tool: "t",
          summary_redacted: "s",
          tainted: "yes",
        },
      }),
      new Uint8Array([1, 2, 3]),
    ];

    for (const payload of invalidPayloads) {
      expect(() => sockets[0]?.simulateMessage(payload)).not.toThrow();
    }
    expect(frames).toHaveLength(0);
    expect(malformed).toHaveLength(invalidPayloads.length);

    // Subsequent valid frame still succeeds
    sockets[0]?.simulateMessage(
      JSON.stringify({
        event_seq: 1,
        session_id: SESSION_1,
        run_state: { run_id: RUN_1, state: "completed", reason: null },
      }),
    );
    expect(frames).toHaveLength(1);
    expect(parseWsServerFrame("bad")).toBeNull();
  });

  it("stops reconnecting and closes cleanly on explicit disconnect", () => {
    const sockets: MockWebSocket[] = [];
    const client = new OrcinusWsClient({
      url: "wss://app.orcinus.local/v1/ws",
      baseDelayMs: 50,
      webSocketFactory: (url) => {
        const ws = new MockWebSocket(url);
        sockets.push(ws);
        return ws;
      },
    });

    client.connect();
    sockets[0]?.simulateOpen();
    sockets[0]?.simulateDrop();
    expect(client.connectionState).toBe("reconnecting");

    client.disconnect();
    expect(client.connectionState).toBe("disconnected");

    vi.advanceTimersByTime(5000);
    expect(sockets).toHaveLength(1);
  });
});
