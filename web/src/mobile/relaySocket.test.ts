// @vitest-environment jsdom
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { PHONE_PROTOCOL } from "./phoneVersion";

// The phone's session socket with the browser's WebSocket, the clock and the Noise session substituted: what is under test
// is which road an attempt takes (mission-127), not the cipher, which hide-relay-protocol's own tests hold.
let app = true;
vi.mock("./appHost", () => ({ appHost: () => app }));
vi.mock("./relayRuntime", () => ({
  RELAY_URL: "wss://relay.test/ws",
  relayReady: () => Promise.resolve(),
  keyBytes: () => new Uint8Array(32),
}));
vi.mock("../../../hide-relay-protocol/web", () => ({
  encodeClient: (message: object) => JSON.stringify(message),
  decodeServer: (text: string) => JSON.parse(text) as object,
  NoiseSession: {
    initiator: () => ({
      write_handshake: () => new Uint8Array([1]),
      read_handshake: () => undefined,
      recv_message: (frame: Uint8Array) => frame,
      send_message: (bytes: Uint8Array) => [bytes],
      check_timeout: () => undefined,
      close: () => undefined,
      free: () => undefined,
    }),
  },
}));

class FakeSocket {
  static CONNECTING = 0;
  static OPEN = 1;
  static CLOSING = 2;
  static CLOSED = 3;
  static all: FakeSocket[] = [];
  readyState = FakeSocket.CONNECTING;
  binaryType = "blob";
  bufferedAmount = 0;
  sent: unknown[] = [];
  closed = false;
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: unknown }) => void) | null = null;
  onclose: (() => void) | null = null;
  onerror: (() => void) | null = null;
  constructor(readonly url: string) {
    FakeSocket.all.push(this);
  }
  send(data: unknown): void {
    this.sent.push(data);
  }
  close(): void {
    this.closed = true;
  }
  /** Opens, answers the join and the Noise handshake as hided's door or the relay does. */
  accept(): void {
    this.readyState = FakeSocket.OPEN;
    this.onopen?.();
    this.onmessage?.({ data: JSON.stringify({ type: "joined", connection: 7, phone_protocol: PHONE_PROTOCOL }) });
    this.onmessage?.({ data: new Uint8Array([2]).buffer });
  }
}

const HOST = { room: "r".repeat(43), noiseKey: "k".repeat(43), direct: "mac.tailnet-name.ts.net" };
const DOOR = "wss://mac.tailnet-name.ts.net:47443/phone";

beforeEach(() => {
  app = true;
  FakeSocket.all = [];
  vi.useFakeTimers();
  vi.stubGlobal("WebSocket", FakeSocket);
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.resetModules();
});

async function socket(host: typeof HOST | Omit<typeof HOST, "direct"> = HOST) {
  const { RelaySocket } = await import("./relaySocket");
  const opened = vi.fn();
  const refused = vi.fn();
  const made = new RelaySocket(host, () => undefined, refused);
  made.onopen = opened;
  await vi.advanceTimersByTimeAsync(0);
  return { made, opened, refused };
}

it("opens the session on the computer's direct door first in the app, and the relay is not dialed", async () => {
  const { made, opened } = await socket();
  expect(FakeSocket.all.map((ws) => ws.url)).toEqual([DOOR]);
  FakeSocket.all[0]!.accept();
  expect(opened).toHaveBeenCalledOnce();
  expect(made.road).toBe("direct");
  expect(JSON.parse(String(FakeSocket.all[0]!.sent[0]))).toEqual({ type: "phone", version: 1, room: HOST.room });
  await vi.advanceTimersByTimeAsync(60_000);
  expect(FakeSocket.all).toHaveLength(1);
});

it("takes the relay when the door does not finish within 3 s, and rests that door for 10 minutes or until the network changes", async () => {
  const { made, opened, refused } = await socket();
  await vi.advanceTimersByTimeAsync(2_999);
  expect(FakeSocket.all).toHaveLength(1);
  await vi.advanceTimersByTimeAsync(1);
  expect(FakeSocket.all.map((ws) => ws.url)).toEqual([DOOR, "wss://relay.test/ws"]);
  expect(FakeSocket.all[0]!.closed).toBe(true);
  FakeSocket.all[1]!.accept();
  expect(opened).toHaveBeenCalledOnce();
  expect(made.road).toBe("relay");
  expect(refused).not.toHaveBeenCalled();
  made.close();

  // The next attempt within the rest goes by the relay alone.
  await socket();
  expect(FakeSocket.all[2]!.url).toBe("wss://relay.test/ws");
  // The network changed: the door is tried first again.
  const { directMayRetry } = await import("./relaySocket");
  directMayRetry();
  await socket();
  expect(FakeSocket.all[3]!.url).toBe(DOOR);
  FakeSocket.all[3]!.accept();
  // Ten minutes after a failure the door is tried again too.
  const later = await socket();
  await vi.advanceTimersByTimeAsync(3_000);
  later.made.close();
  await vi.advanceTimersByTimeAsync(10 * 60_000);
  await socket();
  expect(FakeSocket.all.at(-1)!.url).toBe(DOOR);
});

it("takes the relay at once when the door closes or refuses before the session opened, and says nothing of it", async () => {
  const { refused } = await socket();
  FakeSocket.all[0]!.onclose?.();
  expect(FakeSocket.all.map((ws) => ws.url)).toEqual([DOOR, "wss://relay.test/ws"]);
  vi.resetModules();
  FakeSocket.all = [];
  const second = await socket();
  FakeSocket.all[0]!.onopen?.();
  FakeSocket.all[0]!.onmessage?.({ data: JSON.stringify({ type: "refused", reason: "connection_limit" }) });
  expect(FakeSocket.all.map((ws) => ws.url)).toEqual([DOOR, "wss://relay.test/ws"]);
  expect(refused).not.toHaveBeenCalled();
  expect(second.refused).not.toHaveBeenCalled();
});

it("rests the door when a session opened there ends before its first message, and not once a message came through", async () => {
  await socket();
  FakeSocket.all[0]!.accept();
  FakeSocket.all[0]!.onclose?.();
  await socket();
  expect(FakeSocket.all.map((ws) => ws.url)).toEqual([DOOR, "wss://relay.test/ws"]);
  vi.resetModules();
  FakeSocket.all = [];
  await socket();
  FakeSocket.all[0]!.accept();
  FakeSocket.all[0]!.onmessage?.({ data: new Uint8Array([123, 125]).buffer });
  FakeSocket.all[0]!.onclose?.();
  await socket();
  expect(FakeSocket.all.map((ws) => ws.url)).toEqual([DOOR, DOOR]);
});

it("goes by the relay alone on the hosted page, for a computer with no door, and for a door that is not a tailnet name", async () => {
  app = false;
  await socket();
  app = true;
  await socket({ room: HOST.room, noiseKey: HOST.noiseKey });
  await socket({ ...HOST, direct: "evil.example.com" });
  expect(FakeSocket.all.map((ws) => ws.url)).toEqual(["wss://relay.test/ws", "wss://relay.test/ws", "wss://relay.test/ws"]);
});
