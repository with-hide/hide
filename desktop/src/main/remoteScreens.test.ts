import { once } from "node:events";
import type { AddressInfo } from "node:net";
import { afterEach, describe, expect, it, vi } from "vitest";
import WebSocket, { WebSocketServer } from "ws";
import { REMOTE_BROWSER_SYNC_CHANNEL, REMOTE_CLIPBOARD_CHANNEL, REMOTE_MENU_CHANNEL, REMOTE_PAGE_SHOWING_CHANNEL, REMOTE_SHOWING_CHANNEL, REMOTE_STATE_CHANNEL, REMOTE_VIEWER_CHANNEL, REMOTE_VISIBLE_CHANNEL, REMOTE_SOCKET_EVENT_CHANNEL, REMOTE_SOCKET_OPEN_CHANNEL, REMOTE_SOCKET_SEND_CHANNEL, REMOTE_WORK_CHANNEL, REMOTE_WORK_DONE_CHANNEL, REMOTE_WORK_RESULT_CHANNEL } from "../channel";
import type { HostLog } from "./log";
import { MAX_SEND_BYTES, pageAddress } from "./remotePage";
import { HAND_WITHIN_MS } from "../../../web/src/remoteView";
import { HELD_COMMAND_MS, RemoteScreens } from "./remoteScreens";

const ipc = vi.hoisted(() => new Map<string, (event: unknown, value?: unknown) => void>());
/** What the host answers `invoke` on, by channel. */
const handlers = vi.hoisted(() => new Map<string, (event: unknown, value?: unknown) => unknown>());
/** What the host put on the clipboard, in order. */
const copied = vi.hoisted(() => [] as string[]);
/** What each `new WebContentsView()` gave the host, newest last. */
const views = vi.hoisted(() => [] as { webContents: { send: (channel: string, value: unknown) => void; loaded: string[]; closed: boolean; focused: boolean; handlers: Map<string, (...args: unknown[]) => void>; openHandler: null | ((details: { url: string }) => { action: string }) } }[]);
/** Electron's whole user agent in a build named hide. */
const OWN_AGENT = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) hide/1.5.4 Chrome/152.0.7977.167 Electron/44.9.3 Safari/537.36";
/** Each session partition the host asked for, in order. */
const partitions = vi.hoisted(() => [] as string[]);
/** The user agent each isolated session was given, by partition. */
const agents = vi.hoisted(() => new Map<string, string>());
/** What the host sent the shell's own window, in order. */
const shellSent = vi.hoisted(() => [] as { channel: string; value: unknown }[]);
/** What the window's own shell listens for, by event name. */
const shellHandlers = vi.hoisted(() => new Map<string, (...args: unknown[]) => void>());
/** Ends each page load the host started, in order. */
const loads = vi.hoisted(() => [] as (() => void)[]);
/** The permission handlers each isolated session was given, by partition. */
const permissions = vi.hoisted(() => new Map<string, { request?: (contents: unknown, permission: string, callback: (allowed: boolean) => void, details: Record<string, unknown>) => void; check?: (contents: unknown, permission: string, origin: string, details: Record<string, unknown>) => boolean }>());
/** Electron's registered page loader, by isolated session partition. */
const pageLoads = vi.hoisted(() => new Map<string, (request: { url: string }) => Promise<Response>>());
vi.mock("electron", () => {
  const fakeSession = {
    protocol: { handle: () => undefined },
    setPermissionRequestHandler: () => undefined,
    setPermissionCheckHandler: () => undefined,
    webRequest: { onBeforeRequest: () => undefined },
    on: () => undefined,
  };
  return {
    ipcMain: { on: (channel: string, listener: (event: unknown, value?: unknown) => void) => ipc.set(channel, listener), handle: (channel: string, listener: (event: unknown, value?: unknown) => unknown) => handlers.set(channel, listener) },
    clipboard: { writeText: (text: string) => copied.push(text) },
    protocol: {},
    session: {
      fromPartition: (partition: string) => {
        partitions.push(partition);
        const held = permissions.get(partition) ?? {};
        permissions.set(partition, held);
        return {
          ...fakeSession,
          setPermissionRequestHandler: (handler: typeof held.request) => (held.request = handler),
          setPermissionCheckHandler: (handler: typeof held.check) => (held.check = handler),
          setUserAgent: (agent: string) => agents.set(partition, agent),
          protocol: { handle: (_scheme: string, handler: (request: { url: string }) => Promise<Response>) => pageLoads.set(partition, handler) },
        };
      },
    },
    WebContentsView: function WebContentsView() {
      const view = {
        setBackgroundColor: () => undefined,
        drawn: false,
        setVisible(drawn: boolean) {
          this.drawn = drawn;
        },
        setBounds: () => undefined,
        webContents: {
          sent: [] as { channel: string; value: unknown }[],
          loaded: [] as string[],
          closed: false,
          send(channel: string, value: unknown) {
            this.sent.push({ channel, value });
          },
          loadURL(url: string) {
            this.loaded.push(url);
            // A load ends only when a test ends it (`loads`).
            return new Promise<void>((resolve) => loads.push(resolve));
          },
          close() {
            this.closed = true;
          },
          isDestroyed() {
            return this.closed;
          },
          focused: false,
          isFocused() {
            return this.focused;
          },
          focus: () => undefined,
          getZoomFactor: () => 1,
          handlers: new Map<string, (...args: unknown[]) => void>(),
          on(event: string, handler: (...args: unknown[]) => void) {
            this.handlers.set(event, handler);
          },
          openHandler: null as null | ((details: { url: string }) => { action: string }),
          setWindowOpenHandler(handler: (details: { url: string }) => { action: string }) {
            this.openHandler = handler;
          },
        },
      };
      views.push(view);
      return view;
    },
  };
});

const DEVICE = "b2b2b2b2-0000-4000-8000-0000000000bb";
const KEY = "a".repeat(64);
const REPLACEMENT = "b".repeat(64);
const RECT = { x: 0, y: 0, width: 800, height: 600 };

/** The page's socket events as the host sent them to the screen's page. */
function pageEvents(view: (typeof views)[number]): { op: string; code?: number; reason?: string }[] {
  const contents = view.webContents as unknown as { sent: { channel: string; value: { op: string; code?: number; reason?: string } }[] };
  return contents.sent.filter((sent) => sent.channel === REMOTE_SOCKET_EVENT_CHANNEL).map((sent) => sent.value);
}

async function until(what: string, ready: () => boolean): Promise<void> {
  const deadline = Date.now() + 10_000;
  while (!ready()) {
    if (Date.now() > deadline) throw new Error(`timed out waiting for ${what}`);
    await new Promise((resolve) => setTimeout(resolve, 10));
  }
}

/** This window's stored shortcut set, as the host last resolved it (`menuBindings`). */
let bindings: Readonly<Record<string, string>> = {};

let server: WebSocketServer | null = null;
afterEach(async () => {
  bindings = {};
  for (const client of server?.clients ?? []) client.terminate();
  await new Promise((resolve) => server?.close(resolve) ?? resolve(undefined));
  server = null;
  ipc.clear();
  views.length = 0;
  partitions.length = 0;
  agents.clear();
  loads.length = 0;
  pageLoads.clear();
  shellSent.length = 0;
  shellHandlers.clear();
});

/** A host with the fakes above, its daemon at `server`'s port. */
function screensOn(port: number, log: { event: ReturnType<typeof vi.fn> }, now?: () => number, language: () => "ko" | "ja" = () => "ko", frame: { platform: NodeJS.Platform; fullscreen: boolean; zoom?: number } = { platform: "linux", fullscreen: false }, available = { daemon: true, window: true }): RemoteScreens {
  const window = {
    isDestroyed: () => !available.window,
    isFullScreen: () => frame.fullscreen,
    isFocused: () => false,
    webContents: {
      getZoomFactor: () => frame.zoom ?? 1, focus: () => undefined, send: (channel: string, value: unknown) => shellSent.push({ channel, value }),
      on: (event: string, handler: (...args: unknown[]) => void) => shellHandlers.set(event, handler),
    },
    contentView: { addChildView: () => undefined, removeChildView: () => undefined },
  };
  const screens = new RemoteScreens({
    window: () => window as never,
    daemon: () => available.daemon ? { origin: `http://127.0.0.1:${port}`, token: "t" } : null,
    registry: () => [],
    bindings: () => bindings,
    background: "#000000",
    language,
    log: log as unknown as HostLog,
    ownAgent: OWN_AGENT,
    now,
    platform: frame.platform,
  });
  screens.listen();
  return screens;
}

/** What the screen's page would send: its own top frame on its own origin. */
function fromPage(view: (typeof views)[number]) {
  return { sender: view.webContents, senderFrame: { parent: null, url: pageAddress(DEVICE) } };
}

describe("a remote screen's permissions", () => {
  // docs/ui-behavior/voice-input.md: another machine's screen is Hide's own page and may dictate, sound only.
  it("lets the screen's own page record sound and nothing else, and no other page anything", () => {
    const log = { event: vi.fn() };
    const screens = screensOn(1, log);
    try {
      screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
      const own = permissions.get(`hide-remote-${DEVICE}-${KEY}`)!;
      const page = `hide-remote://${DEVICE}/`;
      const asked = (permission: string, details: Record<string, unknown>) => {
        let answer: boolean | null = null;
        own.request!({}, permission, (allowed) => (answer = allowed), details);
        return answer;
      };
      expect(asked("media", { requestingUrl: page, mediaTypes: ["audio"] })).toBe(true);
      expect(asked("media", { requestingUrl: page, mediaTypes: ["video"] })).toBe(false);
      expect(asked("media", { requestingUrl: page, mediaTypes: ["audio", "video"] })).toBe(false);
      expect(asked("media", { requestingUrl: "https://example.com/", mediaTypes: ["audio"] })).toBe(false);
      expect(asked("clipboard-read", { requestingUrl: page })).toBe(false);
      expect(asked("notifications", { requestingUrl: page })).toBe(false);
      expect(log.event).toHaveBeenCalledWith("remote.permission_refused", { device: DEVICE, permission: "notifications" });
      expect(own.check!({}, "media", page, { mediaType: "audio" })).toBe(true);
      expect(own.check!({}, "media", page, { mediaType: "video" })).toBe(false);
      expect(own.check!({}, "media", "https://example.com", { mediaType: "audio" })).toBe(false);
    } finally {
      screens.show(null);
      screens.closeAll();
    }
  });
});

describe("a remote screen's socket", () => {
  it("opens a replacement key without reporting a failure for the page it was asked to replace", async () => {
    const screens = screensOn(1, { event: vi.fn() });
    try {
      screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
      const earlier = views.at(-1)!;
      loads.shift()!();
      await Promise.resolve();
      screens.show({ device: DEVICE, key: REPLACEMENT, rect: RECT, name: null, display: null });
      expect(earlier.webContents.closed).toBe(true);
      expect(shellSent.filter((sent) => sent.channel === REMOTE_STATE_CHANNEL).map((sent) => sent.value)).toEqual([
        { device: DEVICE, state: "opening" }, { device: DEVICE, state: "shown" }, { device: DEVICE, state: "opening" },
      ]);
    } finally {
      screens.show(null);
      screens.closeAll();
    }
  });

  it("keeps a retry failed while the daemon is lost, even when Electron completes the error page", async () => {
    const available = { daemon: true, window: true };
    const screens = screensOn(1, { event: vi.fn() }, undefined, undefined, undefined, available);
    const states = () => shellSent.filter((sent) => sent.channel === REMOTE_STATE_CHANNEL).map((sent) => sent.value);
    try {
      screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
      loads.shift()!();
      await Promise.resolve();
      available.daemon = false;
      screens.closeAll();
      screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
      const response = await pageLoads.get(`hide-remote-${DEVICE}-${KEY}`)!({ url: pageAddress(DEVICE) });
      expect(response.status).toBe(503);
      loads.shift()!();
      await Promise.resolve();
      expect(states().at(-1)).toEqual({ device: DEVICE, state: "failed", reason: "not_connected" });
    } finally {
      screens.closeAll();
    }
  });

  // Another machine's page comes with its own policy; dropped here, that page
  // would run under none.
  it("gives the page the security headers the daemon answered with", async () => {
    const screens = screensOn(1, { event: vi.fn() }, undefined, undefined, undefined, { daemon: true, window: true });
    const answered = { "content-type": "text/html; charset=utf-8", "content-security-policy": "default-src 'none'", "x-content-type-options": "nosniff" };
    vi.stubGlobal("fetch", vi.fn(async () => new Response("<p>", { headers: { ...answered, "x-other": "kept out" } })));
    try {
      screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
      const response = await pageLoads.get(`hide-remote-${DEVICE}-${KEY}`)!({ url: pageAddress(DEVICE) });
      expect(Object.fromEntries(response.headers)).toEqual(answered);
    } finally {
      vi.unstubAllGlobals();
      screens.closeAll();
    }
  });

  it.each(["own", "other", "unpaired", "closed", "evicted"])("adds no failed report when the operator leaves the screen (%s)", async (leaving) => {
    const available = { daemon: true, window: true };
    const screens = screensOn(1, { event: vi.fn() }, undefined, undefined, undefined, available);
    try {
      screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
      loads.shift()!();
      await Promise.resolve();
      if (leaving === "closed") available.window = false;
      else if (leaving === "own" || leaving === "unpaired") {
        if (leaving === "unpaired") screens.keepPaired("local", new Set());
        screens.show(null);
      } else {
        for (let n = 0; n < (leaving === "evicted" ? 3 : 1); n++) {
          screens.show({ device: `other-${n}`, key: KEY, rect: RECT, name: null, display: null });
        }
      }
      if (leaving === "evicted") expect(views[0]!.webContents.closed).toBe(true);
      // Closing hidden pages or an already closed window is silent too.
      if (leaving !== "other" && leaving !== "evicted") screens.closeAll();
      expect(shellSent.filter((sent) => sent.channel === REMOTE_STATE_CHANNEL && (sent.value as { state: string }).state === "failed")).toEqual([]);
    } finally {
      available.window = false;
      screens.closeAll();
    }
  });

  // A daemon health miss closes the native view while the shell and its
  // last snapshot stay. The shell must hear that its drawn page ended.
  it("reports a failed screen when the host closes its shown view, then opens it anew", async () => {
    const screens = screensOn(1, { event: vi.fn() });
    const states = () => shellSent.filter((sent) => sent.channel === REMOTE_STATE_CHANNEL).map((sent) => sent.value);
    try {
      screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
      const view = views.at(-1)!;
      loads.shift()!();
      await Promise.resolve();
      expect(states().at(-1)).toEqual({ device: DEVICE, state: "shown" });
      screens.closeAll();
      expect(view.webContents.closed).toBe(true);
      expect(states().at(-1)).toEqual({ device: DEVICE, state: "failed" });
      screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
      expect(states().at(-1)).toEqual({ device: DEVICE, state: "opening" });
      loads.shift()!();
      await Promise.resolve();
      expect(states().at(-1)).toEqual({ device: DEVICE, state: "shown" });
    } finally {
      screens.closeAll();
    }
  });

  // PRD device-connect-iroh D-67: a host that stops reading never grows this
  // process's queue past one largest frame and 8 MiB; the socket is cut at
  // once and the page is told, so it connects again.
  it("closes at once, queue_full, when the host stops reading", async () => {
    server = new WebSocketServer({ host: "127.0.0.1", port: 0 });
    await once(server, "listening");
    const held = new Promise<WebSocket>((resolve) => server!.once("connection", (socket) => resolve(socket)));
    const log = { event: vi.fn() };
    const screens = screensOn((server.address() as AddressInfo).port, log);
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
    const view = views.at(-1)!;
    const page = fromPage(view);

    ipc.get(REMOTE_SOCKET_OPEN_CHANNEL)!(page);
    const host = await held;
    // The host reads nothing more: what the page sends stays queued here.
    (host as unknown as { _socket: { pause(): void } })._socket.pause();
    await until("the page told the socket is open", () => pageEvents(view).some((event) => event.op === "open"));
    const ended = new Promise<number>((resolve) => host.once("close", (code) => resolve(code)));

    const frame = new Uint8Array(MAX_SEND_BYTES);
    for (let sent = 0; sent < 4 && !pageEvents(view).some((event) => event.op === "close"); sent += 1) {
      ipc.get(REMOTE_SOCKET_SEND_CHANNEL)!(page, frame);
    }

    expect(pageEvents(view).filter((event) => event.op === "close")).toEqual([{ op: "close", code: 1013, reason: "queue_full" }]);
    expect(log.event).toHaveBeenCalledWith("remote.send_refused", { device: DEVICE, reason: "queue_full" });
    // The socket was cut, not closed politely behind its queue: the host, reading again, sees no close
    // frame after the queued bytes, only the connection gone (1006).
    (host as unknown as { _socket: { resume(): void } })._socket.resume();
    expect(await ended).toBe(1006);
    // A send after the cut reaches no socket.
    ipc.get(REMOTE_SOCKET_SEND_CHANNEL)!(page, new Uint8Array(1));
    expect(pageEvents(view).filter((event) => event.op === "close")).toHaveLength(1);
  }, 30_000);

  // Security pre-review S1: a page is the screen of the key its machine was
  // paired under when it loaded. When another host takes the same device id
  // under a new key, the shell shows that device under the new key: the
  // earlier page is closed, with nothing it stored, before the new host's
  // page loads, and only the new page's socket opens, naming the new key.
  it("closes a page loaded under one key when its device is shown under another, before the other's socket opens", async () => {
    server = new WebSocketServer({ host: "127.0.0.1", port: 0 });
    await once(server, "listening");
    const asked: string[] = [];
    server.on("connection", (_socket, request) => asked.push(request.url ?? ""));
    const log = { event: vi.fn() };
    const screens = screensOn((server.address() as AddressInfo).port, log);

    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
    const earlier = views.at(-1)!;
    ipc.get(REMOTE_SOCKET_OPEN_CHANNEL)!(fromPage(earlier));
    await until("the first key's socket", () => asked.length === 1);
    // The server sees the connection before the client's socket opens; hiding before that would close it unopened.
    await until("the first key's page told its socket opened", () => pageEvents(earlier).some((event) => event.op === "open"));
    expect(asked).toEqual([`/peer-screen/${DEVICE}/ws?key=${KEY}`]);
    screens.show(null);

    screens.show({ device: DEVICE, key: REPLACEMENT, rect: RECT, name: null, display: null });
    const later = views.at(-1)!;
    expect(later).not.toBe(earlier);
    expect(earlier.webContents.closed).toBe(true);
    expect(later.webContents.loaded).toEqual([pageAddress(DEVICE)]);
    expect(new Set(partitions).size).toBe(2);
    // Hide's own page of that machine says Electron's whole user agent, as this window's shell does, not a web page's.
    expect([...new Set(partitions)].map((partition) => agents.get(partition))).toEqual([OWN_AGENT, OWN_AGENT]);
    expect(log.event).toHaveBeenCalledWith("remote.key_changed", { device: DEVICE });

    // The earlier page asks for a socket again and reaches nothing; the later page's names its own key.
    ipc.get(REMOTE_SOCKET_OPEN_CHANNEL)!(fromPage(earlier));
    ipc.get(REMOTE_SOCKET_OPEN_CHANNEL)!(fromPage(later));
    await until("the replacement key's socket", () => asked.length >= 2);
    expect(asked).toEqual([`/peer-screen/${DEVICE}/ws?key=${KEY}`, `/peer-screen/${DEVICE}/ws?key=${REPLACEMENT}`]);
    expect(pageEvents(earlier).filter((event) => event.op === "open")).toHaveLength(1);
  }, 30_000);
});

/** The asks the host handed the screen's page. */
function handed(view: (typeof views)[number]): unknown[] {
  const contents = view.webContents as unknown as { sent: { channel: string; value: unknown }[] };
  return contents.sent.filter((sent) => sent.channel === REMOTE_WORK_CHANNEL).map((sent) => sent.value);
}

async function loaded(count: number): Promise<void> {
  await until("the page's load", () => loads.length >= count);
  loads[count - 1]!();
  // The load's answer runs on the next turn.
  await new Promise((resolve) => setTimeout(resolve, 0));
}

/** How the host told the shell its starts ended. */
const answers = () => shellSent.filter((sent) => sent.channel === REMOTE_WORK_RESULT_CHANNEL).map((sent) => sent.value);
const start = (request: string) => ({ op: "start", request, place: { checkout: "/home/me/app" }, provider: "claude", model: null, prompt: null, profile: null }) as const;

// PRD device-connect-iroh D-73, D-78: the operator's ask of another
// computer's screen reaches its page once, after the page loaded, for the
// key it was asked under and while the operator still waits on it.
// issue 3786: Copy diagnostics from the shell's `?` Help, whose menu
// stands over the screen it asks, reaches that screen's page once the screen
// shows again, once, and never after its bound.
describe("a command held for a screen a menu stands over", () => {
  it("reaches the page once the screen shows again, and is dropped past its bound", async () => {
    let clock = 1_000;
    const screens = screensOn(9, { event: vi.fn() }, () => clock);
    const shown = () => screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
    shown();
    await loaded(1);
    const view = views.at(-1)!;
    const commands = () => (view.webContents as unknown as { sent: { channel: string; value: unknown }[] }).sent.filter((sent) => sent.channel === REMOTE_MENU_CHANNEL).map((sent) => sent.value);
    screens.show(null);
    screens.commandWhenShown(DEVICE, "copy_diagnostics");
    expect(commands()).toEqual([]);
    shown();
    expect(commands()).toEqual(["copy_diagnostics"]);
    screens.show(null);
    shown();
    expect(commands()).toEqual(["copy_diagnostics"]);
    screens.show(null);
    screens.commandWhenShown(DEVICE, "copy_diagnostics");
    clock += HELD_COMMAND_MS + 1;
    shown();
    expect(commands()).toEqual(["copy_diagnostics"]);
    // While the screen shows, it is handed at once.
    screens.commandWhenShown(DEVICE, "copy_diagnostics");
    expect(commands()).toEqual(["copy_diagnostics", "copy_diagnostics"]);
  });

  it("lets the page write the clipboard once for the copy, though the shell holds the keyboard", async () => {
    let clock = 1_000;
    const screens = screensOn(9, { event: vi.fn() }, () => clock);
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
    await loaded(1);
    const view = views.at(-1)!;
    const write = (text: string) => handlers.get(REMOTE_CLIPBOARD_CHANNEL)!(fromPage(view), text);
    copied.length = 0;
    // Not asked and not holding the keyboard: refused, as before.
    expect(write("unasked")).toBe(false);
    screens.commandWhenShown(DEVICE, "copy_diagnostics");
    expect(write("diagnostics")).toBe(true);
    expect(write("again")).toBe(false);
    // Past its bound, the copy it was asked for is refused too.
    screens.commandWhenShown(DEVICE, "copy_diagnostics");
    clock += HELD_COMMAND_MS + 1;
    expect(write("late")).toBe(false);
    // A page that holds the keyboard writes as it always did.
    view.webContents.focused = true;
    expect(write("typed")).toBe(true);
    expect(copied).toEqual(["diagnostics", "typed"]);
  });
});

describe("an ask of a remote screen", () => {
  const work = { op: "show", pane: "w1:p2" } as const;

  it("reaches the page once it loaded, and at once when it already has", async () => {
    const screens = screensOn(9, { event: vi.fn() });
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
    screens.go({ device: DEVICE, key: KEY, work });
    const view = views.at(-1)!;
    expect(handed(view)).toEqual([]);
    await loaded(1);
    expect(handed(view)).toEqual([work]);

    const start = { op: "start", request: "r-1", place: { checkout: "/home/me/app" }, provider: "claude", model: null, prompt: "fix it", profile: null } as const;
    screens.go({ device: DEVICE, key: KEY, work: start });
    expect(handed(view)).toEqual([work, start]);
  });

  it("tells a loaded page what the window calls its machine, the window's language and its display choices, and again when any changes", async () => {
    let language: "ko" | "ja" = "ko";
    const screens = screensOn(9, { event: vi.fn() }, undefined, () => language);
    const hidden = { agent_logo_mode: "hidden", pane_turn_row_mode: "one_line" } as const;
    const shown = { agent_logo_mode: "shown", pane_turn_row_mode: "one_line" } as const;
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: "build-box", display: hidden });
    const view = views.at(-1)!;
    const said = () => (view.webContents as unknown as { sent: { channel: string; value: unknown }[] }).sent.filter((sent) => sent.channel === REMOTE_VIEWER_CHANNEL).map((sent) => sent.value);
    expect(said()).toEqual([]);
    await loaded(1);
    expect(said()).toEqual([{ language: "ko", name: "build-box", display: hidden, buttons: 0, bindings: {} }]);
    language = "ja";
    screens.viewerChanged();
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: "build-box", display: { ...hidden } });
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: "Build box", display: hidden });
    // The operator chose logos in this window's View menu while the screen shows.
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: "Build box", display: shown });
    expect(said()).toEqual([
      { language: "ko", name: "build-box", display: hidden, buttons: 0, bindings: {} },
      { language: "ja", name: "build-box", display: hidden, buttons: 0, bindings: {} },
      { language: "ja", name: "Build box", display: hidden, buttons: 0, bindings: {} },
      { language: "ja", name: "Build box", display: shown, buttons: 0, bindings: {} },
    ]);
  });

  // The screen's keys are this window's (UI_BEHAVIOR.md, Device rail, Another
  // computer's screen): the stored set the shell reported travels with the
  // rest of what the page reads of this window, and again when the operator
  // rebinds a chord in this window's Settings while the screen is loaded.
  it("tells a loaded page this window's stored shortcut set, and again when it changes", async () => {
    bindings = { split_right: "command+shift+k" };
    const screens = screensOn(9, { event: vi.fn() });
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: "build-box", display: null });
    const view = views.at(-1)!;
    const sets = () => (view.webContents as unknown as { sent: { channel: string; value: { bindings: unknown } }[] }).sent.filter((sent) => sent.channel === REMOTE_VIEWER_CHANNEL).map((sent) => sent.value.bindings);
    await loaded(1);
    expect(sets()).toEqual([{ split_right: "command+shift+k" }]);
    bindings = { split_right: "command+shift+j" };
    screens.viewerChanged();
    expect(sets()).toEqual([{ split_right: "command+shift+k" }, { split_right: "command+shift+j" }]);
  });

  // The page draws its own top row inside a view placed after this window's
  // rail, under this window's buttons on macOS; only the window knows how
  // much of the view's left end they cover, so it says so with the rest of
  // what the page reads of it, and again when the view's left edge or full
  // screen changes it. Windows and Linux have no such buttons.
  it("tells the page how much of its left end this window's buttons cover, and again when the view moves or the window enters or leaves full screen", async () => {
    const frame = { platform: "darwin" as NodeJS.Platform, fullscreen: false };
    const screens = screensOn(9, { event: vi.fn() }, undefined, () => "ko", frame);
    const atRail = { ...RECT, x: 48 };
    screens.show({ device: DEVICE, key: KEY, rect: atRail, name: "build-box", display: null });
    const view = views.at(-1)!;
    const covered = () => (view.webContents as unknown as { sent: { channel: string; value: { buttons: number } }[] }).sent.filter((sent) => sent.channel === REMOTE_VIEWER_CHANNEL).map((sent) => sent.value.buttons);
    await loaded(1);
    expect(covered()).toEqual([21]);
    // The rail hidden: the view starts at the window's edge, all of the buttons over it.
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: "build-box", display: null });
    // The same place again says nothing new.
    screens.show({ device: DEVICE, key: KEY, rect: { ...RECT, width: 700 }, name: "build-box", display: null });
    expect(covered()).toEqual([21, 69]);
    frame.fullscreen = true;
    screens.viewerChanged();
    frame.fullscreen = false;
    screens.viewerChanged();
    expect(covered()).toEqual([21, 69, 0, 69]);
  });

  // The shell's row reserves the buttons' inset in its own pixels, scaled by
  // the window's zoom; the screen's page draws at its own zoom. The width is
  // said in the page's pixels, so its row starts where this window's does.
  it("says the covered width in the page's own pixels when the window and the page are zoomed", async () => {
    const frame = { platform: "darwin" as NodeJS.Platform, fullscreen: false, zoom: 1.25 };
    const screens = screensOn(9, { event: vi.fn() }, undefined, () => "ko", frame);
    screens.show({ device: DEVICE, key: KEY, rect: { ...RECT, x: 48 }, name: "build-box", display: null });
    const view = views.at(-1)!;
    (view.webContents as unknown as { getZoomFactor: () => number }).getZoomFactor = () => 0.8;
    await loaded(1);
    const covered = () => (view.webContents as unknown as { sent: { channel: string; value: { buttons: number } }[] }).sent.filter((sent) => sent.channel === REMOTE_VIEWER_CHANNEL).map((sent) => sent.value.buttons);
    // The view starts at 48 x 1.25 = 60 window points; the row's inset ends at
    // 69 x 1.25 = 86.25, so 26.25 points, 33 of the page's pixels at 0.8, are covered.
    screens.viewerChanged();
    expect(covered().at(-1)).toBe(33);
  });

  it("tells the page no buttons cover it on Windows and Linux", async () => {
    for (const platform of ["win32", "linux"] as const) {
      const screens = screensOn(9, { event: vi.fn() }, undefined, () => "ko", { platform, fullscreen: false });
      screens.show({ device: DEVICE, key: KEY, rect: RECT, name: "build-box", display: null });
      const view = views.at(-1)!;
      view.webContents.handlers.get("dom-ready")!();
      const told = (view.webContents as unknown as { sent: { channel: string; value: { buttons: number } }[] }).sent.filter((sent) => sent.channel === REMOTE_VIEWER_CHANNEL);
      expect(told.map((sent) => sent.value.buttons)).toEqual([0]);
      screens.closeAll();
    }
  });

  // A new document of the page hears nothing its earlier one was told: the
  // preload starts empty, and its own title would fall back to a name of
  // its own (with-hide/hide#3081). Each document is told once it is ready,
  // the first one while it still opens, before it shows.
  it("tells each new document of the page what the window calls its machine, the first while it opens", async () => {
    const screens = screensOn(9, { event: vi.fn() });
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: "build-box", display: null });
    const view = views.at(-1)!;
    const said = () => (view.webContents as unknown as { sent: { channel: string; value: unknown }[] }).sent.filter((sent) => sent.channel === REMOTE_VIEWER_CHANNEL).map((sent) => sent.value);
    const told = { language: "ko", name: "build-box", display: null, buttons: 0, bindings: {} };
    view.webContents.handlers.get("dom-ready")!();
    expect(said()).toEqual([told]);
    await loaded(1);
    // The page loads itself again: its new document is told again.
    const before = said().length;
    view.webContents.handlers.get("did-start-navigation")!({ isMainFrame: true, isSameDocument: false });
    view.webContents.handlers.get("dom-ready")!();
    expect(said().slice(before)).toEqual([told]);
  });

  // The window's own shell loading again (a reload, a move to another
  // daemon) starts on this machine with no screen in front; a screen left
  // drawn would cover it with another computer's page and name (issue 3081),
  // so every screen stands aside until the shell asks for one again.
  it("stands every screen aside when the window's shell loads a new document, and keeps it for an in-page move", async () => {
    const log = { event: vi.fn() };
    const screens = screensOn(9, log);
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: "build-box", display: null });
    const view = views.at(-1)! as unknown as (typeof views)[number] & { drawn: boolean };
    const told = () => (view.webContents as unknown as { sent: { channel: string; value: unknown }[] }).sent.filter((sent) => sent.channel === REMOTE_VISIBLE_CHANNEL).map((sent) => sent.value);
    await loaded(1);
    expect(view.drawn).toBe(true);
    shellHandlers.get("did-start-navigation")!({ isMainFrame: true, isSameDocument: true });
    shellHandlers.get("did-start-navigation")!({ isMainFrame: false, isSameDocument: false });
    expect(view.drawn).toBe(true);
    shellHandlers.get("did-start-navigation")!({ isMainFrame: true, isSameDocument: false });
    expect(view.drawn).toBe(false);
    expect(told().at(-1)).toBe(false);
    expect(log.event).toHaveBeenCalledWith("remote.shell_reloaded", { front: DEVICE });
    // The new shell asks for the screen again: it comes back without loading again.
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: "build-box", display: null });
    expect(view.drawn).toBe(true);
    expect(views).toHaveLength(1);
  });

  it("drops an ask made under another key or that waited past its bound", async () => {
    let clock = 1_000;
    const log = { event: vi.fn() };
    const screens = screensOn(9, log, () => clock);
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
    screens.go({ device: DEVICE, key: REPLACEMENT, work });
    await loaded(1);
    expect(handed(views.at(-1)!)).toEqual([]);
    expect(log.event).toHaveBeenCalledWith("remote.work_dropped", { device: DEVICE, reason: "key_changed" });

    screens.closeAll();
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
    screens.go({ device: DEVICE, key: KEY, work });
    clock += HAND_WITHIN_MS + 1;
    await loaded(2);
    expect(handed(views.at(-1)!)).toEqual([]);
    expect(log.event).toHaveBeenCalledWith("remote.work_dropped", { device: DEVICE, reason: "late" });
  });

  // A start that never reached its page is answered to the shell, so the
  // window that handed it gives the operator's words back.
  it("answers the shell for each start that never reached its page", async () => {
    const screens = screensOn(9, { event: vi.fn() });
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
    screens.go({ device: DEVICE, key: REPLACEMENT, work: start("r-1") });
    await loaded(1);
    expect(answers()).toEqual([{ device: DEVICE, request: "r-1", outcome: "not_shown" }]);

    screens.closeAll();
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
    screens.go({ device: DEVICE, key: KEY, work: start("r-2") });
    screens.go({ device: DEVICE, key: KEY, work: start("r-3") });
    screens.closeAll();
    expect(answers().slice(1)).toEqual([
      { device: DEVICE, request: "r-2", outcome: "not_shown" },
      { device: DEVICE, request: "r-3", outcome: "not_shown" },
    ]);
  });

  // Only the page a start was handed to says how it ended, once.
  it("passes on a page's answer only for a start handed to that page", async () => {
    const screens = screensOn(9, { event: vi.fn() });
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
    screens.go({ device: DEVICE, key: KEY, work: start("r-1") });
    await loaded(1);
    const view = views.at(-1)!;
    const done = ipc.get(REMOTE_WORK_DONE_CHANNEL)!;
    // Not from the page's own top frame on its own origin: nothing passes.
    done({ sender: view.webContents, senderFrame: { parent: null, url: "https://example.com/" } }, { request: "r-1", outcome: "started" });
    // A start never handed to it, and no result at all: nothing passes.
    done(fromPage(view), { request: "r-9", outcome: "started" });
    done(fromPage(view), { request: "r-1", outcome: "made_up" });
    expect(answers()).toEqual([]);
    done(fromPage(view), { request: "r-1", outcome: "refused", kind: "start_refused" });
    done(fromPage(view), { request: "r-1", outcome: "started" });
    expect(answers()).toEqual([{ device: DEVICE, request: "r-1", outcome: "refused", kind: "start_refused" }]);
  });

  // PRD device-connect-iroh D-55: a show with a request is this computer's own work on that machine,
  // and its window opens it in its own tile unless that machine's page says it shows it.
  it("passes on a page's answer to a show asked with a request, and answers one that never reached its page", async () => {
    const screens = screensOn(9, { event: vi.fn() });
    const show = { op: "show", pane: "guest:mac:pane:w1:p3", request: "s-1" } as const;
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
    screens.go({ device: DEVICE, key: KEY, work: show });
    await loaded(1);
    const view = views.at(-1)!;
    expect(handed(view)).toEqual([show]);
    const done = ipc.get(REMOTE_WORK_DONE_CHANNEL)!;
    done(fromPage(view), { request: "s-1", outcome: "shown" });
    done(fromPage(view), { request: "s-1", outcome: "not_listed" });
    expect(answers()).toEqual([{ device: DEVICE, request: "s-1", outcome: "shown" }]);

    screens.go({ device: DEVICE, key: REPLACEMENT, work: { ...show, request: "s-2" } });
    screens.go({ device: DEVICE, key: REPLACEMENT, work: { op: "show", pane: "w1:p2" } });
    expect(answers().slice(1)).toEqual([{ device: DEVICE, request: "s-2", outcome: "not_shown" }]);
  });

  // A page of an older build answers no show: the host keeps one per machine, the latest, and answers it when the page goes.
  it("keeps one unanswered show per machine and answers it unconfirmed when the page goes", async () => {
    const screens = screensOn(9, { event: vi.fn() });
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
    await loaded(1);
    const view = views.at(-1)!;
    const done = ipc.get(REMOTE_WORK_DONE_CHANNEL)!;
    for (const request of ["s-1", "s-2", "s-3"]) screens.go({ device: DEVICE, key: KEY, work: { op: "show", pane: "guest:mac:pane:w1:p3", request } });
    done(fromPage(view), { request: "s-1", outcome: "late" });
    expect(answers()).toEqual([]);
    screens.closeAll();
    expect(answers()).toEqual([{ device: DEVICE, request: "s-3", outcome: "unconfirmed" }]);
  });

  // D-55: the page says which pane of another machine's work it shows, and only its own top frame is heard.
  it("tells the window which pane of another machine's work a page shows, from that page only", async () => {
    const screens = screensOn(9, { event: vi.fn() });
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
    await loaded(1);
    const view = views.at(-1)!;
    const showing = ipc.get(REMOTE_PAGE_SHOWING_CHANNEL)!;
    showing({ sender: view.webContents, senderFrame: { parent: null, url: "https://example.com/" } }, { device: "mac", pane: "w1:p3" });
    showing(fromPage(view), { device: "Not A Device", pane: "w1:p3" });
    showing(fromPage(view), { device: "mac", pane: "" });
    showing(fromPage(view), { device: "mac", pane: "w1:p3" });
    showing(fromPage(view), null);
    const told = shellSent.filter((sent) => sent.channel === REMOTE_SHOWING_CHANNEL).map((sent) => sent.value);
    expect(told).toEqual([
      { device: DEVICE, shown: { device: "mac", pane: "w1:p3" } },
      { device: DEVICE, shown: null },
    ]);
  });

  // An agent still coming up is not the end; a page that went takes its
  // made starts with it, logged and unanswered, so none is started twice.
  it("passes on an agent still starting and then its end, and forgets the starts of a page that went", async () => {
    const log = { event: vi.fn() };
    const screens = screensOn(9, log);
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
    screens.go({ device: DEVICE, key: KEY, work: start("r-1") });
    await loaded(1);
    const view = views.at(-1)!;
    const done = ipc.get(REMOTE_WORK_DONE_CHANNEL)!;
    done(fromPage(view), { request: "r-1", outcome: "starting" });
    done(fromPage(view), { request: "r-1", outcome: "agent_failed", reason: "exited", line: null });
    expect(answers()).toEqual([
      { device: DEVICE, request: "r-1", outcome: "starting" },
      { device: DEVICE, request: "r-1", outcome: "agent_failed", reason: "exited", line: null },
    ]);

    // Each way the page goes answers its made starts `unconfirmed` once, and the page says nothing after.
    screens.go({ device: DEVICE, key: KEY, work: start("r-2") });
    view.webContents.handlers.get("did-start-navigation")!({ isMainFrame: true, isSameDocument: false });
    screens.go({ device: DEVICE, key: KEY, work: start("r-3") });
    view.webContents.handlers.get("render-process-gone")!();
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
    screens.go({ device: DEVICE, key: KEY, work: start("r-4") });
    await loaded(2);
    screens.closeAll();
    done(fromPage(views.at(-1)!), { request: "r-4", outcome: "started" });
    expect(answers().slice(2)).toEqual([
      { device: DEVICE, request: "r-2", outcome: "unconfirmed" },
      { device: DEVICE, request: "r-3", outcome: "unconfirmed" },
      { device: DEVICE, request: "r-4", outcome: "unconfirmed" },
    ]);
    expect(log.event).toHaveBeenCalledWith("remote.work_unknown", { device: DEVICE, reason: "reloaded" });
    expect(log.event).toHaveBeenCalledWith("remote.work_unknown", { device: DEVICE, reason: "page_gone" });
    expect(log.event).toHaveBeenCalledWith("remote.work_unknown", { device: DEVICE, reason: "closed" });
  });

  it("answers the oldest owed start unconfirmed past the cap", async () => {
    const screens = screensOn(9, { event: vi.fn() });
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
    await loaded(1);
    for (let n = 0; n <= 16; n += 1) screens.go({ device: DEVICE, key: KEY, work: start(`r-${n}`) });
    expect(answers()).toEqual([{ device: DEVICE, request: "r-0", outcome: "unconfirmed" }]);
  });
});

/** A host whose window holds the keyboard, with the page manager, proxy and storage it hands the screens. */
function screensWith(now: () => number) {
  const window = {
    isDestroyed: () => false,
    isFullScreen: () => false,
    isFocused: () => true,
    webContents: { getZoomFactor: () => 1, focus: () => undefined, send: (channel: string, value: unknown) => shellSent.push({ channel, value }), on: (event: string, handler: (...args: unknown[]) => void) => shellHandlers.set(event, handler) },
    contentView: { addChildView: () => undefined, removeChildView: () => undefined },
  };
  const browsers = { addRemote: vi.fn(), removeRemote: vi.fn(), closeRemotePages: vi.fn(), viewAdded: vi.fn(), remoteSync: vi.fn(), remoteShown: vi.fn(), remoteHidden: vi.fn(), remoteReset: vi.fn(), remoteInput: vi.fn(), viewFocused: vi.fn(), remoteDocumentReady: vi.fn() };
  const egress = { release: vi.fn(), ready: vi.fn(() => false), ensure: vi.fn() };
  const storage = { keep: vi.fn(), admit: vi.fn(() => "live") };
  const opened: string[] = [];
  const log = { event: vi.fn() };
  const screens = new RemoteScreens({
    window: () => window as never,
    daemon: () => ({ origin: "http://127.0.0.1:9", token: "t" }),
    registry: () => [],
    bindings: () => bindings,
    background: "#000000",
    language: () => "ko",
    log: log as unknown as HostLog,
    ownAgent: OWN_AGENT,
    now,
    browsers: () => browsers as never,
    egress: egress as never,
    storage: storage as never,
    openExternal: (url) => opened.push(url),
  });
  screens.listen();
  return { screens, browsers, egress, storage, opened, log };
}

describe("a remote screen's pages and links", () => {
  // That computer's core names the device whose loopback page it routed
  // (with-hide/hide#3086); the page manager keeps the page's storage by it,
  // so the name reaches it as the core wrote it, and a name that is not one
  // is refused like any other malformed answer.
  it("hands the page manager the device a routed page belongs to, as that computer's core names it", async () => {
    const { screens, browsers } = screensWith(() => 0);
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
    const source = browsers.addRemote.mock.calls[0]![0] as { route: (workspace: string, id: string, load: number) => Promise<unknown> };
    const answers: unknown[] = [];
    vi.stubGlobal("fetch", vi.fn(async () => new Response(JSON.stringify(answers.shift()), { status: 200 })));
    try {
      // The answer a core of this build gave for a device's loopback page, its routed address shortened.
      answers.push({ url: "http://127.0.0.1:56612/", source_url: "http://127.0.0.1:47811/", load: 7, own: false, device: "devbox" });
      expect(await source.route("devbox\u0000/w", "d2", 7)).toEqual({ url: "http://127.0.0.1:56612/", source_url: "http://127.0.0.1:47811/", load: 7, own: false, device: "devbox" });
      answers.push({ url: "http://127.0.0.1:56612/", source_url: "http://127.0.0.1:47811/", load: 7, own: false, device: 3 });
      expect(await source.route("devbox\u0000/w", "d2", 7)).toEqual({ refused: "remote_route_invalid" });
      // An older core names no device: the answer passes as it did.
      answers.push({ url: "https://example.com/", source_url: "https://example.com/", load: 7, own: false });
      expect(await source.route("devbox\u0000/w", "d2", 7)).toEqual({ url: "https://example.com/", source_url: "https://example.com/", load: 7, own: false });
    } finally {
      vi.unstubAllGlobals();
    }
  });

  // The screen's page hands this computer's default browser only a public
  // web address, right after the operator pressed in the screen while it
  // shows and holds the keyboard, and one a second; that computer's
  // loopback, LAN and local names are not this one's.
  it("opens a public address once after a click or an Enter, and refuses one with no press, a loopback, a private and a .local one, and a second within a second", async () => {
    let now = 10_000;
    const { screens, opened, log } = screensWith(() => now);
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
    const view = views.at(-1)!;
    loads.shift()!();
    await until("the page shown", () => shellSent.some((sent) => (sent.value as { state?: string }).state === "shown"));
    view.webContents.focused = true;
    const open = (url: string) => view.webContents.openHandler!({ url }).action;
    const click = () => view.webContents.handlers.get("input-event")!({}, { type: "mouseDown" });
    const enter = () => view.webContents.handlers.get("before-input-event")!({ preventDefault: () => undefined }, { type: "keyDown", key: "Enter", code: "Enter", isAutoRepeat: false, isComposing: false });

    expect(open("https://example.com/")).toBe("deny");
    click();
    expect(open("http://127.0.0.1:3000/")).toBe("deny");
    expect(open("http://192.168.1.20/")).toBe("deny");
    expect(open("http://printer.local/")).toBe("deny");
    expect(open("https://example.com/a")).toBe("deny");
    expect(opened).toEqual(["https://example.com/a"]);
    now += 500;
    click();
    expect(open("https://example.com/b")).toBe("deny");
    expect(opened).toHaveLength(1);
    now += 600;
    enter();
    open("https://example.com/c");
    expect(opened).toEqual(["https://example.com/a", "https://example.com/c"]);
    now += 2_000;
    open("https://example.com/d");
    expect(opened).toHaveLength(2);
    const reasons = log.event.mock.calls.filter(([name]) => name === "remote.window_refused").map(([, fields]) => (fields as { reason: string }).reason);
    expect(reasons).toEqual(["no_press", "local_network", "local_network", "local_network", "too_soon", "no_press"]);
  });

  // ADR 0063, the view's keyboard: the page manager tells a screen's page
  // whether its tile holds the keyboard, from the tile's own focus, and tells
  // each new document of the screen, which has heard nothing yet.
  it("hands the page manager the screen's view taking the keyboard and each new document of the screen", () => {
    const { screens, browsers } = screensWith(() => 0);
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
    const view = views.at(-1)!;
    view.webContents.handlers.get("dom-ready")!();
    expect(browsers.remoteDocumentReady).toHaveBeenCalledExactlyOnceWith(browsers.addRemote.mock.calls[0]![0]);
    view.webContents.handlers.get("focus")!();
    expect(browsers.viewFocused).toHaveBeenCalledExactlyOnceWith(view.webContents);
  });

  // Only the screen's own top frame on its own origin places pages.
  it("hands the page manager a sync from the screen's top frame alone", () => {
    const { screens, browsers } = screensWith(() => 0);
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
    const view = views.at(-1)!;
    const sync = ipc.get(REMOTE_BROWSER_SYNC_CHANNEL)!;
    sync({ sender: view.webContents, senderFrame: { parent: {}, url: pageAddress(DEVICE) } }, {});
    sync({ sender: view.webContents, senderFrame: { parent: null, url: "https://elsewhere.example/" } }, {});
    expect(browsers.remoteSync).not.toHaveBeenCalled();
    sync(fromPage(view), { displays: [] });
    expect(browsers.remoteSync).toHaveBeenCalledOnce();
    expect(browsers.remoteSync.mock.calls[0]![0]).toBe(browsers.addRemote.mock.calls[0]![0]);
  });

  // A pair that leaves the paired set loses its pages and its proxy, and
  // its storage is cleared; a key change destroys the earlier key's source.
  it("closes an unpaired machine's pages and lets go of its proxy, and a key change ends the earlier key's source", () => {
    const { screens, browsers, egress, storage } = screensWith(() => 0);
    screens.show({ device: DEVICE, key: KEY, rect: RECT, name: null, display: null });
    screens.keepPaired("laptop-core", new Set([`${DEVICE}\u0000${KEY}`]));
    expect(browsers.closeRemotePages).not.toHaveBeenCalled();
    screens.keepPaired("laptop-core", new Set());
    expect(browsers.closeRemotePages).toHaveBeenCalledWith(DEVICE, KEY);
    expect(egress.release).toHaveBeenCalledWith(DEVICE, KEY);
    expect(storage.keep).toHaveBeenLastCalledWith("laptop-core", new Set());
    screens.show({ device: DEVICE, key: REPLACEMENT, rect: RECT, name: null, display: null });
    expect(browsers.removeRemote).toHaveBeenCalledWith(browsers.addRemote.mock.calls[0]![0]);
    expect(egress.release).toHaveBeenLastCalledWith(DEVICE, KEY);
    expect(browsers.addRemote).toHaveBeenCalledTimes(2);
  });
});
