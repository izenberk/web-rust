import type { ClientMessage } from "../generated/protocol/ClientMessage";
import { decodeServerEnvelope, encodeClientCommand } from "../protocol/codec";
import {
  PING_INTERVAL_MS,
  computeReconnectDelayMs,
  type StoreEvent,
} from "../state/store";

export type EventSink = (event: StoreEvent) => void;

export function resolveWebSocketUrl(loc: Location): string {
  const proto = loc.protocol === "https:" ? "wss:" : "ws:";
  return `${proto}//${loc.host}/ws`;
}

/**
 * Browser WebSocket client with bounded exponential-backoff reconnect and 2s Ping RTT probe.
 */
export class MissionControlWsClient {
  private readonly url: string;
  private readonly dispatch: EventSink;
  private socket: WebSocket | null = null;
  private reconnectTimer: number | null = null;
  private pingTimer: number | null = null;
  private attempt = 0;
  private closedManually = false;

  constructor(url: string, dispatch: EventSink) {
    this.url = url;
    this.dispatch = dispatch;
  }

  start(): void {
    if (
      this.socket &&
      (this.socket.readyState === WebSocket.CONNECTING || this.socket.readyState === WebSocket.OPEN)
    ) {
      return;
    }
    this.closedManually = false;
    this.connect();
  }

  reconnectNow(): void {
    this.clearTimers();
    if (this.socket) {
      try {
        this.socket.close();
      } catch {
        // Ignore close errors on dead socket
      }
      this.socket = null;
    }
    this.attempt = 0;
    this.closedManually = false;
    this.connect();
  }

  stop(): void {
    this.closedManually = true;
    this.clearTimers();
    if (this.socket) {
      try {
        this.socket.close();
      } catch {
        // Ignore close errors
      }
      this.socket = null;
    }
  }

  sendCommand(msg: ClientMessage): { readonly ok: true } | { readonly ok: false; readonly error: string } {
    const encoded = encodeClientCommand(msg);
    if (!encoded.ok) {
      return { ok: false, error: encoded.error.detail };
    }
    if (!this.socket || this.socket.readyState !== WebSocket.OPEN) {
      return { ok: false, error: "WebSocket is not connected" };
    }
    try {
      this.socket.send(encoded.value);
      return { ok: true };
    } catch {
      return { ok: false, error: "Failed to transmit WebSocket frame" };
    }
  }

  private connect(): void {
    if (this.closedManually) {
      return;
    }
    this.clearTimers();
    this.dispatch({ type: "ws_connecting", attempt: this.attempt });

    let ws: WebSocket;
    try {
      ws = new WebSocket(this.url);
    } catch {
      this.scheduleReconnect("WebSocket initialization failed");
      return;
    }
    this.socket = ws;

    ws.addEventListener("open", () => {
      if (this.socket !== ws) {
        return;
      }
      this.attempt = 0;
      this.dispatch({ type: "ws_connected" });
      this.sendPing();
      this.pingTimer = window.setInterval(() => {
        this.sendPing();
      }, PING_INTERVAL_MS);
    });

    ws.addEventListener("message", (ev: MessageEvent<unknown>) => {
      if (this.socket !== ws) {
        return;
      }
      if (typeof ev.data !== "string") {
        this.dispatch({ type: "ws_bad_frame", detail: "non-text WebSocket frame ignored" });
        return;
      }
      const decoded = decodeServerEnvelope(ev.data);
      if (!decoded.ok) {
        this.dispatch({ type: "ws_bad_frame", detail: decoded.error.detail });
        return;
      }
      this.dispatch({
        type: "server_envelope",
        envelope: decoded.value,
        nowMs: Date.now(),
      });
    });

    ws.addEventListener("close", (ev: CloseEvent) => {
      if (this.socket !== ws) {
        return;
      }
      this.socket = null;
      this.clearPingTimer();
      const reason = ev.reason ? `closed (${ev.code}: ${ev.reason})` : `closed (${ev.code})`;
      this.scheduleReconnect(reason);
    });

    ws.addEventListener("error", () => {
      // `close` event follows `error` in browsers and triggers reconnect scheduling.
    });
  }

  private sendPing(): void {
    const clientTsMs = Date.now();
    const encoded = encodeClientCommand({
      type: "ping",
      payload: { client_ts_ms: clientTsMs },
    });
    if (encoded.ok && this.socket && this.socket.readyState === WebSocket.OPEN) {
      try {
        this.socket.send(encoded.value);
        this.dispatch({ type: "ws_ping_sent", clientTsMs });
      } catch {
        // Ignore transient write failures; close handler will reconnect
      }
    }
  }

  private scheduleReconnect(reason: string): void {
    if (this.closedManually) {
      return;
    }
    const delayMs = computeReconnectDelayMs(this.attempt, Math.random());
    const nextAttempt = this.attempt + 1;
    this.attempt = nextAttempt;
    this.dispatch({
      type: "ws_disconnected",
      attempt: nextAttempt,
      retryInMs: delayMs,
      reason,
    });
    this.reconnectTimer = window.setTimeout(() => {
      this.reconnectTimer = null;
      this.connect();
    }, delayMs);
  }

  private clearPingTimer(): void {
    if (this.pingTimer !== null) {
      window.clearInterval(this.pingTimer);
      this.pingTimer = null;
    }
  }

  private clearTimers(): void {
    this.clearPingTimer();
    if (this.reconnectTimer !== null) {
      window.clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
  }
}
