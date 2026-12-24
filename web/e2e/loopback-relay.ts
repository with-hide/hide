// A relay on loopback for a fixture daemon and a phone page, so a spec pairs and drives a phone the way the product does
// (mission-127: one relay QR for every phone) without the production relay. It routes as `hide-relay` does
// (docs/RELAY_PROTOCOL.md, Device admission and routing): a device's `device` hello is answered with a challenge and its proof
// is taken as given, since `hide-relay`'s own tests verify it; a phone's `phone` join gets the next connection number and the
// device `peer_joined`; binary envelopes pass by the connection number in their header, untouched, so the Noise session is
// the daemon's and the page's alone. It also serves the built phone app (`web/phone-dist`), the origin the page opens on.
import { randomBytes } from "node:crypto";
import { createServer, type IncomingMessage, type ServerResponse } from "node:http";
import { readFile } from "node:fs/promises";
import path from "node:path";
import type { BrowserContext, Page } from "@playwright/test";
import { WebSocket, WebSocketServer } from "ws";

/**
 * This checkout's built phone app. Every suite runs from a folder right under the checkout root (`web/` or `desktop/`), so it is
 * that root's `web/phone-dist` and never a folder outside the checkout. Found from the working folder rather than this module's
 * URL, because the desktop suite loads this file as CommonJS, where `import.meta` does not parse.
 */
const dist = path.resolve(process.cwd(), "..", "web", "phone-dist");
const TYPES: Record<string, string> = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm", ".json": "application/json", ".webmanifest": "application/manifest+json", ".css": "text/css", ".png": "image/png", ".svg": "image/svg+xml", ".woff2": "font/woff2" };
/** What the production relay's address is, which the page dials and the spec routes here. */
export const PRODUCTION_RELAY = "wss://relay.withhide.dev/ws";
/** The relay's room size (`hide-relay/src/limits.rs`). */
const PHONES_PER_ROOM = 4;

/** Serves `web/phone-dist` as the app's origin does, every file fresh. */
export function servePhoneDist(request: IncomingMessage, response: ServerResponse): void {
  void (async () => {
    const pathname = new URL(request.url!, "http://localhost").pathname;
    const file = path.resolve(dist, "." + (pathname.endsWith("/") ? pathname + "index.html" : pathname));
    if (!file.startsWith(dist + path.sep)) { response.writeHead(403).end(); return; }
    response.setHeader("Content-Type", TYPES[path.extname(file)] ?? "application/octet-stream");
    response.setHeader("Cache-Control", "no-store");
    response.end(await readFile(file));
  })().catch(() => { response.writeHead(404).end(); });
}

type Room = { device: WebSocket; protocol: number; phones: Map<number, WebSocket>; next: number };

export type LoopbackRelay = {
  /** The page's origin: the built phone app. */
  origin: string;
  /** What the daemon dials: give it as `HIDE_RELAY_URL`. */
  url: string;
  env: { HIDE_RELAY_URL: string };
  /** How many devices hold a room now: a daemon's relay link is up while its count is in it. */
  rooms(): number;
  /**
   * Keeps what devices say to their phones until the returned call lets it go, in order: a computer whose answers are slow, for as
   * long as the spec needs. What phones say still arrives.
   */
  holdAnswers(): () => void;
  /**
   * Cuts every phone off, and each one that tries again, until the returned call lets them back: a phone with no network. The
   * browser's own offline mode does not reach these sockets, which the route carries outside the page (`routeToRelay`).
   */
  cutPhones(): () => void;
  stop(): Promise<void>;
};

export async function startLoopbackRelay(): Promise<LoopbackRelay> {
  const server = createServer(servePhoneDist);
  const relay = new WebSocketServer({ server, path: "/ws", maxPayload: 65_536 });
  const rooms = new Map<string, Room>();
  let held: (() => void)[] | null = null;
  let cut = false;
  const text = (socket: WebSocket, message: object) => { if (socket.readyState === WebSocket.OPEN) socket.send(JSON.stringify(message)); };
  const refuse = (socket: WebSocket, reason: string) => { text(socket, { type: "refused", reason }); socket.close(); };

  relay.on("connection", (socket) => {
    let role: { device: string } | { phone: Room; connection: number } | null = null;
    let hello: { room: string; phone_protocol: number } | null = null;
    socket.on("message", (data, binary) => {
      if (binary) {
        const bytes = Buffer.from(data as Buffer);
        if (bytes.length < 6) return socket.close();
        const connection = bytes.readUInt32BE(2);
        if (role && "device" in role) {
          const phone = rooms.get(role.device)?.phones.get(connection);
          const pass = () => { if (phone?.readyState === WebSocket.OPEN) phone.send(bytes); };
          if (held) held.push(pass); else pass();
        } else if (role && "phone" in role && connection === role.connection) {
          if (role.phone.device.readyState === WebSocket.OPEN) role.phone.device.send(bytes);
        } else socket.close();
        return;
      }
      const message = JSON.parse(String(data)) as { type: string; hello?: { room: string; phone_protocol: number }; room?: string; connection?: number };
      if (message.type === "device" && !role && !hello) {
        hello = message.hello!;
        text(socket, { type: "challenge", challenge: { nonce: randomBytes(32).toString("base64url") } });
      } else if (message.type === "proof" && hello && !role) {
        const old = rooms.get(hello.room);
        if (old) old.device.close();
        rooms.set(hello.room, { device: socket, protocol: hello.phone_protocol, phones: new Map(), next: 1 });
        role = { device: hello.room };
        text(socket, { type: "registered", push: false });
      } else if (message.type === "phone" && !role) {
        if (cut) return socket.close();
        const room = rooms.get(message.room ?? "");
        if (!room) return refuse(socket, "device_offline");
        if (room.phones.size >= PHONES_PER_ROOM) return refuse(socket, "room_limit");
        const connection = room.next++;
        room.phones.set(connection, socket);
        role = { phone: room, connection };
        text(socket, { type: "joined", connection, phone_protocol: room.protocol });
        text(room.device, { type: "peer_joined", connection });
      } else if (message.type === "close" && role && "device" in role) {
        const room = rooms.get(role.device);
        const phone = room?.phones.get(message.connection ?? 0);
        if (room && phone) {
          room.phones.delete(message.connection!);
          phone.close();
          text(socket, { type: "peer_left", connection: message.connection });
        }
      }
    });
    socket.on("close", () => {
      if (role && "device" in role) {
        const room = rooms.get(role.device);
        if (room?.device !== socket) return;
        rooms.delete(role.device);
        for (const phone of room.phones.values()) refuse(phone, "device_offline");
      } else if (role && "phone" in role && role.phone.phones.delete(role.connection)) {
        text(role.phone.device, { type: "peer_left", connection: role.connection });
      }
    });
  });

  await new Promise<void>((resolve, reject) => { server.once("error", reject); server.listen(0, "127.0.0.1", resolve); });
  const port = (server.address() as { port: number }).port;
  const url = `ws://127.0.0.1:${port}/ws`;
  return {
    origin: `http://127.0.0.1:${port}`,
    url,
    env: { HIDE_RELAY_URL: url },
    rooms: () => rooms.size,
    holdAnswers: () => {
      if (held) throw new Error("the relay already holds answers");
      const waiting: (() => void)[] = [];
      held = waiting;
      return () => { held = null; for (const pass of waiting) pass(); };
    },
    cutPhones: () => {
      cut = true;
      for (const room of rooms.values()) for (const phone of room.phones.values()) phone.close();
      return () => { cut = false; };
    },
    stop: async () => {
      for (const socket of relay.clients) socket.terminate();
      relay.close();
      server.closeAllConnections();
      await new Promise<void>((resolve) => server.close(() => resolve()));
    },
  };
}

/** Sends a page's or a context's sockets to the production relay to `relay` instead, byte for byte both ways. */
export async function routeToRelay(target: Page | BrowserContext, relay: LoopbackRelay): Promise<void> {
  await target.routeWebSocket(PRODUCTION_RELAY, (socket) => {
    const upstream = new WebSocket(relay.url);
    const pending: (string | Buffer)[] = [];
    upstream.on("open", () => { for (const item of pending.splice(0)) upstream.send(item); });
    upstream.on("message", (bytes, binary) => socket.send(binary ? Buffer.from(bytes as Buffer) : bytes.toString()));
    upstream.on("close", () => socket.close());
    upstream.on("error", () => socket.close());
    socket.onMessage((frame) => {
      if (upstream.readyState === WebSocket.OPEN) upstream.send(frame);
      else if (pending.length < 16) pending.push(frame);
      else socket.close();
    });
    socket.onClose(() => upstream.close());
  });
}
