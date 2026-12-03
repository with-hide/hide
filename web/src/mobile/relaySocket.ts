import { NoiseSession, encodeClient, decodeServer } from "../../../hide-relay-protocol/web";
import { keyBytes, relayReady, RELAY_URL } from "./relayRuntime";
import { DIRECT_PORT, PHONE_PROTOCOL } from "./phoneVersion";
import { appHost } from "./appHost";
import { validDirect } from "./hosts";

/** The application's socket boundary, shared by the encrypted session on either road and the sample host. */
export interface PhoneSocket {
  readyState: number;
  onopen: ((event: Event) => unknown) | null;
  onmessage: ((event: MessageEvent) => unknown) | null;
  onclose: ((event: CloseEvent) => unknown) | null;
  send(text: string): void;
  close(): void;
}

/** What a socket needs of a saved computer: its room and key, and the direct door its last hello named. */
export interface SocketHost {
  room: string;
  noiseKey: string;
  direct?: string;
}

/** How long the direct door has to open and finish the Noise handshake before the relay takes the attempt (mission-127). */
export const DIRECT_WITHIN_MS = 3_000;
/** How long a computer whose direct door failed is reached by the relay alone, unless the network changes first. */
export const DIRECT_REST_MS = 10 * 60_000;
/** When each computer's direct door last failed, by room; in memory only, so a new page tries every door again. */
const directFailed = new Map<string, number>();

/**
 * The address of the computer's direct door, when this attempt should try it: only in the iOS and Android apps (a page in
 * a browser stays on the relay, mission-127), only for a door its last hello named, and not while that door rests after a
 * failure.
 */
export function directAddress(host: SocketHost, now = Date.now()): string | null {
  if (!appHost() || !validDirect(host.direct)) return null;
  const failed = directFailed.get(host.room);
  if (failed !== undefined && now - failed < DIRECT_REST_MS) return null;
  return `wss://${host.direct}:${DIRECT_PORT}/phone`;
}

/** The network changed (online again, back in the foreground): every computer may try its direct door again. */
export function directMayRetry(): void {
  directFailed.clear();
}

function directFailedNow(room: string, now = Date.now()): void {
  // Bounded by the computers this page dialed; a rest that ended is dropped as the next one is written.
  for (const [saved, at] of directFailed) if (now - at >= DIRECT_REST_MS) directFailed.delete(saved);
  directFailed.set(room, now);
}

/**
 * One Noise session, no retained send queue; closing owns every resource. In the app it tries the computer's direct door
 * first and, when that does not finish its handshake within DIRECT_WITHIN_MS, opens the same session through the relay.
 */
export class RelaySocket implements PhoneSocket {
  readyState: number = WebSocket.CONNECTING;
  onopen: PhoneSocket["onopen"] = null;
  onmessage: PhoneSocket["onmessage"] = null;
  onclose: PhoneSocket["onclose"] = null;
  private ws: WebSocket | null = null;
  private noise: NoiseSession | null = null;
  private handshaking = true;
  private timer: ReturnType<typeof setInterval> | null = null;
  private directTimer: ReturnType<typeof setTimeout> | null = null;
  private openedAt = performance.now();
  /** The road this attempt is on now. */
  road: "direct" | "relay" = "relay";
  /**
   * The direct door carried a message of this session. Only that proves the door: a session that opens there and ends before
   * its first message (a door that drops every session) rests the door like one that never opened.
   */
  private directProven = false;

  constructor(private host: SocketHost, private versionMismatch: (protocol: number) => void,
    private refused: (reason: string) => void) {
    void relayReady().then(() => this.open()).catch(() => this.fail("crypto_unavailable"));
  }

  private open(): void {
    if (this.readyState === WebSocket.CLOSED) return;
    // Includes a silent partial chunk; receiving more bytes never extends its crate-owned deadline.
    this.timer = setInterval(() => {
      try {
        if (this.handshaking && performance.now() - this.openedAt >= 15_000) return this.fail("timeout");
        this.noise?.check_timeout(BigInt(Math.floor(performance.now())));
      } catch { this.fail("invalid_frame"); }
    }, 1000);
    const direct = directAddress(this.host);
    if (direct) {
      this.road = "direct";
      this.directTimer = setTimeout(() => this.fallBack(), DIRECT_WITHIN_MS);
      this.dial(direct);
    } else this.dial(RELAY_URL);
  }

  /** The direct door did not carry this attempt: it rests, and the relay carries the same session from the start. */
  private fallBack(): void {
    if (this.readyState === WebSocket.CLOSED || this.road !== "direct") return;
    directFailedNow(this.host.room);
    this.clearDirectTimer();
    this.detach();
    this.road = "relay";
    this.handshaking = true;
    this.openedAt = performance.now();
    this.dial(RELAY_URL);
  }

  private dial(url: string): void {
    const ws = new WebSocket(url);
    this.ws = ws;
    ws.binaryType = "arraybuffer";
    // Whatever goes wrong on the direct door before the session opened, the relay takes the attempt.
    const failed = (reason: string) => {
      if (this.road === "direct" && this.handshaking) return this.fallBack();
      this.restUnproven();
      this.fail(reason);
    };
    ws.onopen = () => ws.send(encodeClient({ type: "phone", version: 1, room: this.host.room }));
    ws.onmessage = (event) => {
      try {
        if (typeof event.data === "string") {
          const control = decodeServer(event.data);
          if (control.type === "refused") return failed(control.reason);
          if (control.type === "peer_left") return this.close();
          if (control.type !== "joined" || this.noise) throw new Error("invalid_control");
          // Every app-frame consumer, including list observers, uses this exact contract.
          if (control.phone_protocol !== PHONE_PROTOCOL) {
            this.versionMismatch(control.phone_protocol);
            return this.close();
          }
          this.noise = NoiseSession.initiator(keyBytes(this.host.noiseKey), control.connection);
          ws.send(this.noise.write_handshake());
          return;
        }
        if (!(event.data instanceof ArrayBuffer) || !this.noise) throw new Error("invalid_frame");
        const frame = new Uint8Array(event.data);
        if (this.handshaking) {
          this.noise.read_handshake(frame);
          this.handshaking = false;
          if (this.road === "direct") this.clearDirectTimer();
          this.readyState = WebSocket.OPEN;
          this.onopen?.(new Event("open"));
        } else {
          const message = this.noise.recv_message(frame, BigInt(Math.floor(performance.now())));
          if (message && this.road === "direct" && !this.directProven) {
            this.directProven = true;
            directFailed.delete(this.host.room);
          }
          if (message) this.onmessage?.(new MessageEvent("message", { data: new TextDecoder("utf-8", { fatal: true }).decode(message) }));
        }
      } catch { failed("invalid_frame"); }
    };
    ws.onerror = ws.onclose = () => {
      if (this.road === "direct" && this.handshaking) return this.fallBack();
      this.restUnproven();
      this.close();
    };
  }

  /** A direct session ended before the door carried its first message: the door rests, and the next attempt takes the relay. */
  private restUnproven(): void {
    if (this.road === "direct" && !this.handshaking && !this.directProven) directFailedNow(this.host.room);
  }

  send(text: string): void {
    if (!this.noise || !this.ws || this.readyState !== WebSocket.OPEN) throw new Error("relay_closed");
    try {
      const frames = this.noise.send_message(new TextEncoder().encode(text));
      if (this.ws.bufferedAmount + frames.reduce((bytes, frame) => bytes + frame.byteLength, 0) > 1_048_576) throw new Error("send_limit");
      for (const frame of frames) this.ws.send(frame);
    } catch (error) { this.close(); throw error; }
  }

  private fail(reason: string): void {
    if (this.readyState === WebSocket.CLOSED) return;
    try { this.refused(reason); } finally { this.close(); }
  }

  private clearDirectTimer(): void {
    if (this.directTimer !== null) clearTimeout(this.directTimer);
    this.directTimer = null;
  }

  /** Lets go of the socket and the session of this road, keeping the attempt. */
  private detach(): void {
    if (this.ws) {
      this.ws.onopen = this.ws.onmessage = this.ws.onclose = this.ws.onerror = null;
      this.ws.close();
      this.ws = null;
    }
    this.noise?.close();
    this.noise?.free();
    this.noise = null;
  }

  close(): void {
    if (this.readyState === WebSocket.CLOSED) return;
    this.readyState = WebSocket.CLOSED;
    if (this.timer !== null) clearInterval(this.timer);
    this.timer = null;
    this.clearDirectTimer();
    this.detach();
    this.onclose?.(new CloseEvent("close"));
  }
}
