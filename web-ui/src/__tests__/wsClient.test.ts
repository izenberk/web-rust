import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { MissionControlWsClient, resolveWebSocketUrl } from "../net/wsClient";
import type { StoreEvent } from "../state/store";

type Listener = (ev: unknown) => void;

class FakeWebSocket {
  static readonly CONNECTING = 0;
  static readonly OPEN = 1;
  static readonly CLOSING = 2;
  static readonly CLOSED = 3;
  static instances: FakeWebSocket[] = [];

  readonly url: string;
  readyState: number = FakeWebSocket.CONNECTING;
  readonly sent: string[] = [];
  private readonly listeners = new Map<string, Listener[]>();

  constructor(url: string) {
    this.url = url;
    FakeWebSocket.instances.push(this);
  }

  addEventListener(type: string, cb: Listener): void {
    const arr = this.listeners.get(type) ?? [];
    arr.push(cb);
    this.listeners.set(type, arr);
  }

  send(data: string): void {
    this.sent.push(data);
  }

  close(): void {
    this.readyState = FakeWebSocket.CLOSED;
  }

  emitOpen(): void {
    this.readyState = FakeWebSocket.OPEN;
    for (const cb of this.listeners.get("open") ?? []) {
      cb({});
    }
  }

  emitMessage(data: unknown): void {
    for (const cb of this.listeners.get("message") ?? []) {
      cb({ data });
    }
  }

  emitClose(code = 1006, reason = ""): void {
    this.readyState = FakeWebSocket.CLOSED;
    for (const cb of this.listeners.get("close") ?? []) {
      cb({ code, reason });
    }
  }
}

describe("Red-Team WS Client Lifecycle, Idempotency & Stale Socket Isolation", () => {
  const originalWs = globalThis.WebSocket;
  const originalWindow = globalThis.window;

  beforeEach(() => {
    vi.useFakeTimers();
    FakeWebSocket.instances = [];
    (globalThis as unknown as { WebSocket: unknown }).WebSocket = FakeWebSocket;
    (globalThis as unknown as { window: unknown }).window = {
      setInterval: globalThis.setInterval.bind(globalThis),
      clearInterval: globalThis.clearInterval.bind(globalThis),
      setTimeout: globalThis.setTimeout.bind(globalThis),
      clearTimeout: globalThis.clearTimeout.bind(globalThis),
    };
  });

  afterEach(() => {
    vi.useRealTimers();
    (globalThis as unknown as { WebSocket: unknown }).WebSocket = originalWs;
    (globalThis as unknown as { window: unknown }).window = originalWindow;
  });

  it("maps http/https origins to ws/wss /ws endpoints", () => {
    expect(resolveWebSocketUrl({ protocol: "http:", host: "127.0.0.1:8080" } as Location)).toBe(
      "ws://127.0.0.1:8080/ws",
    );
    expect(resolveWebSocketUrl({ protocol: "https:", host: "mission.example.com" } as Location)).toBe(
      "wss://mission.example.com/ws",
    );
  });

  it("keeps start() idempotent and ignores stale socket events after reconnectNow()", () => {
    const events: StoreEvent[] = [];
    const client = new MissionControlWsClient("ws://127.0.0.1:8080/ws", (e) => events.push(e));

    client.start();
    client.start(); // second call must not leak a second WebSocket
    expect(FakeWebSocket.instances.length).toBe(1);

    const first = FakeWebSocket.instances[0]!;
    first.emitOpen();
    expect(events.some((e) => e.type === "ws_connected")).toBe(true);
    expect(events.some((e) => e.type === "ws_ping_sent")).toBe(true);
    expect(first.sent.length).toBe(1);

    // Reconnect creates a new socket; events from the stale first socket must be ignored.
    client.reconnectNow();
    expect(FakeWebSocket.instances.length).toBe(2);
    const countBeforeStale = events.length;
    first.emitMessage(new ArrayBuffer(8));
    first.emitClose(1000, "stale");
    expect(events.length).toBe(countBeforeStale);

    // Active socket rejects non-string binary frames fail-closed.
    const second = FakeWebSocket.instances[1]!;
    second.emitOpen();
    second.emitMessage(new Uint8Array([1, 2, 3]));
    expect(events[events.length - 1]?.type).toBe("ws_bad_frame");

    // stop() cancels any scheduled reconnect timers cleanly.
    second.emitClose(1006, "drop");
    client.stop();
    const countAfterStop = FakeWebSocket.instances.length;
    vi.advanceTimersByTime(30_000);
    expect(FakeWebSocket.instances.length).toBe(countAfterStop);
  });
});
