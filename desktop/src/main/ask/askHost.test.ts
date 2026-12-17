import { afterAll, afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ASK_ACTIVITY_CHANNEL, ASK_FOLD_CHANNEL, ASK_HEIGHT_CHANNEL, ASK_MOVE_CHANNEL, ASK_OPEN_HIDE_CHANNEL, PILL_CLOSE_CHANNEL, PILL_PRESS_CHANNEL, PILL_STATE_CHANNEL, ASK_GET_CHANNEL, ASK_CLOSE_CHANNEL, ASK_DRAWN_CHANNEL, ASK_END_PICKING_CHANNEL, ASK_CARD_CHANNEL, ASK_OPEN_SETTINGS_CHANNEL, ASK_TYPED_CHANNEL, ASK_UPDATE_CHANNEL, PICK_POINTER_CHANNEL, PICK_STATE_CHANNEL } from "../../channel";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import type { AdRect, AdSnapshot, AdWindow } from "./agentDesktop";

// A stand-in Electron: windows that record what they are sent, the IPC handlers the host registers, one display.
const world = vi.hoisted(() => ({ windows: [] as FakeWindow[], ipc: new Map<string, (...args: unknown[]) => void>(), windowSources: null as Promise<unknown[]> | null, screenSources: null as Promise<unknown[]> | null, steps: [] as string[], displays: 1, overlayFailsAt: 0, overlaysMade: 0, overlaysFail: false, notified: [] as string[], opened: [] as string[], openedHide: 0, shortcuts: new Map<string, () => void>(), appEvents: new Map<string, (...args: unknown[]) => void>(), cursor: { x: 0, y: 0 }, displaysChanged: new Map<string, (event: unknown, display: unknown, changed: string[]) => void>() }));
type FakeWindow = { page: Record<string, (...args: unknown[]) => void>; ignoring: unknown[]; heard: Record<string, () => void>; bounds: AdRect; options: Record<string, unknown>; sent: [string, unknown][]; visible: boolean; destroyed: boolean; opacity: number; minimized: boolean; onTop: boolean; level: string | undefined; focused: boolean; webContents: unknown };
vi.mock("electron", () => {
  class BrowserWindow {
    static getAllWindows() { return world.windows.filter((window) => !window.destroyed); }
    static getFocusedWindow() { return world.windows.find((window) => !window.destroyed && window.focused) ?? null; }
    focusable = true;
    isFocusable() { return this.focusable && this.options.focusable !== false; }
    setFocusable(on: boolean) { this.focusable = on; world.steps.push(`focusable:${on}`); }
    options: Record<string, unknown>;
    sent: [string, unknown][] = [];
    visible = false;
    destroyed = false;
    bounds: AdRect;
    webContents = { send: (channel: string, payload: unknown) => this.sent.push([channel, payload]), on: (name: string, run: (...args: unknown[]) => void) => void (this.page[name] = run), once: () => undefined, setWindowOpenHandler: () => undefined };
    constructor(options: Record<string, unknown>) {
      // An overlay the test says fails to make (`world.overlayFailsAt`, counted from 1) throws as Electron would.
      // `world.overlaysFail` makes every overlay from then on fail.
      if (String((options.webPreferences as { preload?: string } | undefined)?.preload).endsWith("pick-preload.js") && (++world.overlaysMade === world.overlayFailsAt || world.overlaysFail)) throw new Error("overlay");
      this.options = options;
      this.bounds = { x: 0, y: 0, width: 380, height: 176, ...(options as Partial<AdRect>) };
      world.windows.push(this as unknown as FakeWindow);
    }
    loadFile = () => Promise.resolve();
    loadURL = () => Promise.resolve();
    heard: Record<string, () => void> = {};
    on(name: string, run: () => void) { this.heard[name] = run; }
    once() {}
    setBounds(bounds: AdRect) { this.bounds = bounds; }
    getBounds() { return this.bounds; }
    // As Windows has it: one put on top while minimized comes back under the windows that are.
    onTop = false;
    level: string | undefined;
    setAlwaysOnTop(on: boolean, level?: string) { this.onTop = on && !this.minimized; this.level = on ? level : undefined; }
    setContentProtection() {}
    setVisibleOnAllWorkspaces() {}
    ignoring: unknown[] = [];
    page: Record<string, (...args: unknown[]) => void> = {};
    getNativeWindowHandle() {
      const handle = Buffer.alloc(8);
      handle.writeBigUInt64LE(this.options.focusable === false ? 71n : 72n);
      return handle;
    }
    setIgnoreMouseEvents(...args: unknown[]) { this.ignoring = args; }
    opacity = 1;
    minimized = false;
    focused = false;
    setOpacity(opacity: number) { this.opacity = opacity; }
    // Windows' SW_SHOWNOACTIVATE shows a minimized window again without activating it.
    showInactive() { this.visible = true; this.minimized = false; world.steps.push(this.options.focusable === false ? "overlay" : "window"); }
    show() { this.visible = true; }
    focus() { this.focused = true; world.steps.push("focus"); }
    isFocused() { return this.focused; }
    blur() { this.focused = false; }
    hide() { this.visible = false; this.focused = false; }
    minimize() { this.minimized = true; this.focused = false; }
    restore() { this.minimized = false; }
    isMinimized() { return this.minimized; }
    moveTop() { if (this.options.focusable === false) world.steps.push("overlay"); }
    isVisible() { return this.visible; }
    isDestroyed() { return this.destroyed; }
    destroy() { this.destroyed = true; }
  }
  const display = { id: 1, bounds: { x: 0, y: 0, width: 1728, height: 1117 }, workArea: { x: 0, y: 25, width: 1728, height: 1092 }, scaleFactor: 2 };
  const same = (_window: unknown, rect: AdRect) => rect;
  return {
    BrowserWindow,
    ipcMain: { on: (channel: string, handler: (...args: unknown[]) => void) => world.ipc.set(channel, handler) },
    nativeTheme: { shouldUseDarkColors: false },
    screen: { getAllDisplays: () => Array.from({ length: world.displays }, (_, index) => ({ ...display, id: index + 1, bounds: { ...display.bounds, x: index * display.bounds.width } })), getDisplayMatching: () => display, getDisplayNearestPoint: () => display, getPrimaryDisplay: () => display, getCursorScreenPoint: () => world.cursor, on: (name: string, run: (event: unknown, display: unknown, changed: string[]) => void) => void world.displaysChanged.set(name, run), screenToDipRect: same, dipToScreenRect: same },
    app: { on: (event: string, run: (...args: unknown[]) => void) => void world.appEvents.set(event, run), hide: () => void world.steps.push("app-hide") },
    Menu: { sendActionToFirstResponder: (action: string) => void world.steps.push(action) },
    globalShortcut: { register: (key: string, run: () => void) => (world.shortcuts.set(key, run), true), unregister: (key: string) => void world.shortcuts.delete(key) },
    systemPreferences: { isTrustedAccessibilityClient: () => true, getMediaAccessStatus: () => "granted" },
    shell: { openExternal: (url: string) => (world.opened.push(url), Promise.resolve()) },
    // Windows' own pictures answer when a test says so (`world.windowSources`), else at once with none.
    desktopCapturer: { getSources: (options: { types: string[] }) => (world.steps.push(`capture:${options.types[0]}`), (options.types[0] === "window" ? world.windowSources : world.screenSources) || Promise.resolve([])) },
  };
});
const { AskHost } = await import("./askHost");
const { pillState } = await import("./pill");
const { AskPlaces } = await import("./places");
/** Each test's own folder for the kept places, removed once the file's tests end. */
const folders: string[] = [];
const placesFile = () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ask-places-"));
  folders.push(dir);
  return path.join(dir, "ask-window.json");
};
afterAll(() => {
  for (const dir of folders) fs.rmSync(dir, { recursive: true, force: true });
});
const { cardOf } = await import("./askWindow");

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((done, fail) => ((resolve = done), (reject = fail)));
  return { promise, resolve, reject };
}
const flush = () => new Promise((resolve) => setTimeout(resolve, 0));
/** Past the face's wait after the capture on macOS. */
const shown = () => new Promise((resolve) => setTimeout(resolve, 60));
const win = (id: string, app: string, bounds: AdRect, focused = false): AdWindow & { bounds: AdRect } => ({ id, title: app, app_name: app, pid: 100, is_focused: focused, bounds });
const tree = (text: string): AdSnapshot => ({ app: "App", snapshot_id: "s", complete: true, tree: { role: "window", bounds: { x: 0, y: 0, width: 1728, height: 1117 }, children: [{ role: "statictext", value: text, bounds: { x: 120, y: 120, width: 100, height: 20 } }] } });

// Front to back: Chat, then Browser.
const CHAT = win("w-1", "Chat", { x: 100, y: 100, width: 600, height: 400 });
const BROWSER = win("w-2", "Browser", { x: 800, y: 100, width: 600, height: 600 }, true);

function setup(stops: { places?: string; reader?: () => Promise<void>; frames?: () => Promise<void>; list?: Promise<AdWindow[]>; focus?: boolean; noFrames?: true; appIcon?: (pid: number) => Promise<never>; known?: (app: string) => string[] } = {}) {
  world.windows.length = 0;
  world.ipc.clear();
  const logged: [string, unknown][] = [];
  const reads = new Map<string, ReturnType<typeof deferred<AdSnapshot>>>();
  const order: string[] = [];
  const frames = deferred<Map<string, AdRect>>();
  const reader = {
    listWindows: () => stops.list ?? Promise.resolve([CHAT, BROWSER]),
    snapshot: (id: string) => {
      order.push(id);
      const read = deferred<AdSnapshot>();
      reads.set(id, read);
      return read.promise;
    },
    cancel: vi.fn(),
    stop: stops.reader ?? (() => Promise.resolve()),
  };
  const host = new AskHost({
    log: { event: (event: string, fields: unknown) => void logged.push([event, fields]) },
    reader,
    // Windows alone reads its windows' visible frames.
    frames: stops.noFrames ? null : { read: () => frames.promise, cancel: vi.fn(), stop: stops.frames ?? (() => Promise.resolve()) },
    stack: { windows: () => stops.list ?? Promise.resolve([CHAT, BROWSER]), cancel: vi.fn(), stop: () => Promise.resolve() },
    appIcon: stops.appIcon ?? null,
    notes: stops.known ? { known: stops.known } : null,
    places: new AskPlaces(stops.places ?? placesFile(), { event: () => undefined }),
    daemonUrl: () => "http://127.0.0.1:4100/#token=t",
    language: () => ({ code: "en", t: ((key: string) => key) as never }),
    openHide: () => void (world.openedHide += 1),
    notify: (id: string) => void world.notified.push(id),
    windowsChanged: () => undefined,
    distDir: "/app/dist",
    chord: () => "⇧⌘Space",
    showInactive: !stops.focus,
  });
  const ask = () => world.windows.find((window) => String(window.options.webPreferences && (window.options.webPreferences as { preload: string }).preload).endsWith("ask-preload.js"))!;
  const updates = () => ask().sent.filter(([channel]) => channel === ASK_UPDATE_CHANNEL).map(([, update]) => update as { state: string; pick: number; folded: boolean; picking: boolean; target: { app: string; kind: string } | null; bundle: { pieces: { text: string }[] } | null });
  const overlay = () => world.windows.filter((window) => String((window.options.webPreferences as { preload?: string }).preload).endsWith("pick-preload.js") && !window.destroyed).at(-1)!;
  const drawn = () => overlay().sent.filter(([channel]) => channel === PICK_STATE_CHANNEL).map(([, state]) => state as { choosing: boolean; windows: unknown[]; target: { kind: string; windowId: string } | null; pointer: unknown });
  // The overlay names what it outlines under the pointer: the window's id and the element's, each or null.
  const hover = (x: number, y: number, window: string | null, element: string | null = null) => world.ipc.get(PICK_POINTER_CHANNEL)!({ sender: overlay().webContents }, "outline", x, y, window, element);
  // A click names what the overlay outlined there: its window's id and its element's, as the page sends them.
  const click = (x: number, y: number, window: string | null = null, element: string | null = null) => world.ipc.get(PICK_POINTER_CHANNEL)!({ sender: overlay().webContents }, "click", x, y, window, element);
  const drag = (x: number, y: number, x2: number, y2: number) => {
    world.ipc.get(PICK_POINTER_CHANNEL)!({ sender: overlay().webContents }, "drag", x2, y2);
    world.ipc.get(PICK_POINTER_CHANNEL)!({ sender: overlay().webContents }, "region", x, y, x2, y2);
  };
  const askEvent = () => ({ sender: ask().webContents, senderFrame: { parent: null, url: "http://127.0.0.1:4100/?ask=1" } });
  const endPicking = () => world.ipc.get(ASK_END_PICKING_CHANNEL)!(askEvent());
  const closePick = () => world.ipc.get(ASK_CLOSE_CHANNEL)!(askEvent());
  const fold = () => world.ipc.get(ASK_FOLD_CHANNEL)!(askEvent());
  const openSettings = () => world.ipc.get(ASK_OPEN_SETTINGS_CHANNEL)!(askEvent());
  const card = (box: unknown) => world.ipc.get(ASK_CARD_CHANNEL)!(askEvent(), box);
  const typed = () => world.ipc.get(ASK_TYPED_CHANNEL)!(askEvent());
  const pageDrew = (session: unknown) => world.ipc.get(ASK_DRAWN_CHANNEL)!(askEvent(), session);
  const move = (phase: "start" | "end") => world.ipc.get(ASK_MOVE_CHANNEL)!(askEvent(), phase);
  const activity = (working: boolean, asking: string | null = null, unread = false) => world.ipc.get(ASK_ACTIVITY_CHANNEL)!(askEvent(), { working, asking, unread });
  const openHide = () => world.ipc.get(ASK_OPEN_HIDE_CHANNEL)!(askEvent());
  return { move, activity, openHide, fold, host, reads, order, frames, updates, drawn, hover, click, drag, typed, pageDrew, endPicking, closePick, openSettings, card, ask, logged };
}

const machine = process.platform;
afterEach(() => {
  // A test that ends early still leaves the real clock to the next.
  vi.useRealTimers();
  Object.defineProperty(process, "platform", { value: machine });
});
beforeEach(() => {
  // The windows are put away in each system's own way: macOS unless a test names another (`onPlatform`), on every machine.
  Object.defineProperty(process, "platform", { value: "darwin" });
  world.displays = 1;
  world.overlayFailsAt = 0;
  world.overlaysMade = 0;
  world.overlaysFail = false;
  world.notified = [];
  world.opened = [];
  world.openedHide = 0;
  world.shortcuts.clear();
  world.cursor = { x: 0, y: 0 };
  world.windows.length = 0;
  world.ipc.clear();
  world.windowSources = null;
  world.screenSources = null;
  world.steps = [];
});
const onPlatform = async (platform: string, run: () => Promise<void>) => {
  const system = process.platform;
  Object.defineProperty(process, "platform", { value: platform });
  try {
    await run();
  } finally {
    Object.defineProperty(process, "platform", { value: system });
  }
};
const picture = (words: string) => {
  const image = { isEmpty: () => false, getSize: () => ({ width: 1200, height: 800 }), crop: () => image, resize: () => image, toJPEG: () => Buffer.from(words), toDataURL: () => `data:image/png;base64,${words}` };
  return image;
};

describe("a press", () => {
  // The face first (operator, 2026-12-15): the keyboard and the face at once, nothing picked, nothing read.
  it("gives the folded small window the keyboard and shows the face with nothing picked, and shows the window once its page drew the press", async () => {
    const { host, ask, updates, drawn, order, pageDrew } = setup({ focus: true });
    world.cursor = { x: 300, y: 250 };
    await host.press();
    expect([ask().visible, ask().focused, ask().opacity, ask().ignoring]).toEqual([true, true, 0, [true, { forward: true }]]);
    expect(updates()).toEqual([expect.objectContaining({ state: "choosing", folded: true, picking: true, target: null, pick: 0 })]);
    expect(drawn().at(-1)).toMatchObject({ choosing: true, target: null, pointer: { x: 300, y: 250 } });
    // Nothing is read before the operator points at it.
    expect(order).toEqual([]);
    pageDrew("an earlier press");
    expect(ask().opacity).toBe(0);
    pageDrew((updates()[0] as unknown as { session: string }).session);
    expect(ask().opacity).toBe(1);
    host.cool();
  });

  it("on macOS takes the mouse first and draws the face only after the screen's picture began; on Windows draws the face before the picture", async () => {
    for (const platform of ["darwin", "win32"] as const) {
      await onPlatform(platform, async () => {
        const { host } = setup();
        host.warm();
        await flush();
        world.steps = [];
        const overlay = world.windows.find((window) => window.options.focusable === false)!;
        const send = overlay.webContents as { send: (channel: string, payload: unknown) => void };
        const sent = send.send;
        send.send = (channel, payload) => (channel === PICK_STATE_CHANNEL && (payload as { choosing?: boolean } | null)?.choosing && world.steps.push("face"), sent(channel, payload));
        await host.press();
        const order = world.steps.filter((step) => ["overlay", "capture:screen", "face"].includes(step));
        expect([platform, order.slice(0, 3)]).toEqual([platform, platform === "darwin" ? ["overlay", "capture:screen", "face"] : ["face", "overlay", "capture:screen"]]);
        host.cool();
      });
    }
  });

  it("asks macOS for the icon of the app picked alone, once a press, and gives it to the pick it belongs to", async () => {
    const asked: number[] = [];
    const given = deferred<never>();
    const listed = [{ ...CHAT, pid: 41 }, { ...BROWSER, pid: 42 }];
    const { host, click, updates } = setup({ list: Promise.resolve(listed), noFrames: true, appIcon: (pid) => (asked.push(pid), pid === 41 ? given.promise : Promise.reject(new Error("gone"))) });
    await host.press();
    await flush();
    expect(asked).toEqual([]);
    const icon = () => (updates().at(-1) as unknown as { icon: string | null }).icon;
    click(300, 300, "w-1");
    click(1000, 300, "w-2");
    click(300, 300, "w-1");
    expect([asked, icon()]).toEqual([[41, 42], null]);
    given.resolve(picture("icon") as never);
    await flush();
    expect(icon()).toBe("data:image/png;base64,icon");
    host.cool();
  });

  it("draws the app icon of the window picked and no other, and none for a pick that ended first", async () => {
    let drawn = 0;
    const icon = { ...picture("icon"), resize: () => ({ toDataURL: () => `data:image/png;base64,${(drawn += 1)}` }) };
    const sources = ["1", "2"].map((id) => ({ id: `window:${id}:0`, thumbnail: picture("window"), appIcon: icon }));
    for (const ended of [true, false]) {
      drawn = 0;
      const taking = deferred<unknown[]>();
      world.windowSources = taking.promise;
      world.windows.length = 0;
      world.ipc.clear();
      const { host, click, closePick, updates } = setup();
      await host.press();
      if (ended) closePick();
      else click(300, 300, "w-1");
      taking.resolve(sources);
      await flush();
      await flush();
      expect([ended, drawn]).toEqual([ended, ended ? 0 : 1]);
      if (!ended) expect((updates().at(-1) as unknown as { icon: string }).icon).toBe("data:image/png;base64,1");
      host.cool();
    }
  });

  it("keeps Windows' overlay on its display between presses, unseen and letting every mouse event through, and has it take them at the press", async () => {
    await onPlatform("win32", async () => {
      const { host, closePick } = setup();
      host.warm();
      await flush();
      const made = world.windows.find((window) => window.options.focusable === false)!;
      const parked = { ...CHAT, pid: process.pid, id: "w-71" };
      expect(host.passesMouse(parked)).toBe(true);
      expect(host.passesMouse({ ...parked, id: "w-72" })).toBe(false);
      expect(host.passesMouse({ ...parked, pid: process.pid + 1 })).toBe(false);
      expect([made.visible, made.opacity, made.ignoring, made.bounds]).toEqual([true, 0, [true], { x: 0, y: 0, width: 1728, height: 1117 }]);
      await host.press();
      expect(host.passesMouse(parked)).toBe(false);
      expect([made.opacity, made.ignoring]).toEqual([1, [false]]);
      closePick();
      world.ipc.get(PICK_POINTER_CHANNEL)!({ sender: made.webContents }, "cleared", 0, 0);
      expect([made.visible, made.opacity, made.ignoring]).toEqual([true, 0, [true]]);
      expect(host.passesMouse(parked)).toBe(true);
      host.cool();
      expect(host.passesMouse(parked)).toBe(false);
    });
  });

  it("keeps macOS's overlay on its display when the system grows it by a title bar, so an outline stands on what it names", async () => {
    await onPlatform("darwin", async () => {
      const { host } = setup();
      host.warm();
      await flush();
      const overlay = world.windows.find((window) => window.options.focusable === false)!;
      overlay.bounds = { x: 0, y: -28, width: 1728, height: 1145 };
      overlay.heard.resize!();
      expect(overlay.bounds).toEqual({ x: 0, y: 0, width: 1728, height: 1117 });
      host.cool();
    });
  });

  it("reads a window once, when the overlay first outlines it", async () => {
    const { host, order, hover } = setup();
    await host.press();
    hover(300, 300, "w-1");
    hover(1000, 300, "w-2");
    hover(320, 310, "w-1", "0");
    expect(order).toEqual(["w-1", "w-2"]);
    host.cool();
  });

  it("picks what is outlined at the first typing and unfolds there, and with nothing outlined only unfolds and waits for a pick", async () => {
    const { host, frames, updates, hover, typed } = setup();
    await host.press();
    frames.resolve(new Map());
    hover(300, 300, null);
    typed();
    expect(updates().at(-1)).toMatchObject({ state: "choosing", folded: false, target: null });
    hover(300, 300, "w-1");
    // The words are seen already: typing again changes nothing.
    typed();
    expect(updates().at(-1)).toMatchObject({ state: "choosing", target: null });
    host.cool();

    const again = setup();
    await again.host.press();
    again.frames.resolve(new Map());
    // The pointer stands where the overlay outlines.
    world.cursor = { x: 300, y: 300 };
    again.hover(300, 300, "w-1");
    again.typed();
    expect(again.updates().at(-1)).toMatchObject({ state: "reading", folded: false, pick: 1, target: { kind: "window", app: "Chat" } });
    again.reads.get("w-1")!.resolve(tree("hello"));
    await flush();
    expect(again.updates().at(-1)).toMatchObject({ state: "ready", pick: 1 });
    again.host.cool();
  });

  it("takes a click and a drag made before the window list is in, and names their windows once it is", async () => {
    const listing = deferred<AdWindow[]>();
    const { host, updates, click, drawn } = setup({ list: listing.promise, noFrames: true });
    const pressing = host.press();
    await shown();
    click(300, 300, null, null);
    // The input opens at the click; nothing dims and no window is named until it is known which.
    expect(updates().at(-1)).toMatchObject({ state: "reading", folded: false, pick: 1, target: { kind: "window", app: "" } });
    expect(drawn().at(-1)!.target).toBeNull();
    listing.resolve([CHAT, BROWSER]);
    await pressing;
    expect(updates().at(-1)).toMatchObject({ state: "reading", folded: false, pick: 1, target: { kind: "window", app: "Chat" } });
    host.cool();

    const late = deferred<AdWindow[]>();
    const second = setup({ list: late.promise, noFrames: true });
    const pressed = second.host.press();
    await shown();
    second.drag(900, 200, 1000, 300);
    // Its words wait for whose window it is, its card open where it was let go.
    expect(second.updates().at(-1)).toMatchObject({ state: "reading", folded: false, target: { kind: "region", app: "" } });
    late.resolve([CHAT, BROWSER]);
    await pressed;
    expect(second.updates().at(-1)).toMatchObject({ state: "reading", target: { kind: "region", app: "Browser" } });
    second.host.cool();
  });

  // The empty click was taken for the pick, and the region under it was never read.
  it("keeps a region dragged before the window list when a click after it turns out to be on no window", async () => {
    const listing = deferred<AdWindow[]>();
    world.screenSources = Promise.resolve([{ display_id: "1", id: "screen:1:0", thumbnail: picture("screen") }]);
    const { host, updates, drag, click, reads, frames } = setup({ list: listing.promise });
    const pressing = host.press();
    await shown();
    drag(900, 200, 1000, 300);
    click(1600, 1000);
    listing.resolve([CHAT, BROWSER]);
    await pressing;
    frames.resolve(new Map());
    await flush();
    reads.get("w-2")!.resolve(tree("hi"));
    await flush();
    await flush();
    expect(updates().at(-1)).toMatchObject({ state: "ready", target: { kind: "region", app: "Browser" } });
    host.cool();
  });

  // Windows' list reaches past the frame a person sees, so a region beside a window was read as that window's while its
  // picture showed the one behind. Which window it is is decided once, by the frames.
  it("gives a region, or a click before the list, to the window seen there once Windows' frames are in, and to none before", async () => {
    const back = win("w-3", "Behind", { x: 400, y: 100, width: 700, height: 400 });
    for (const how of ["region", "click"] as const) {
      world.windows.length = 0;
      world.ipc.clear();
      const listing = deferred<AdWindow[]>();
      const { host, reads, frames, updates, drag, click } = setup({ list: listing.promise });
      const pressing = host.press();
      await shown();
      if (how === "region") drag(695, 160, 750, 210);
      else click(695, 160);
      listing.resolve([CHAT, back]);
      await pressing;
      expect(updates().at(-1)!.target!.app).toBe("");
      const pick = updates().at(-1)!.pick;
      frames.resolve(new Map([["w-1", { x: 109, y: 100, width: 582, height: 391 }]]));
      await flush();
      expect([how, updates().at(-1)!.target!.app, updates().at(-1)!.pick === pick]).toEqual([how, "Behind", true]);
      expect([...reads.keys()]).toEqual(["w-3"]);
      reads.get("w-3")!.resolve(tree("behind"));
      await flush();
      await flush();
      expect(updates().filter((update) => update.state === "ready").every((update) => update.target!.app === "Behind")).toBe(true);
      host.cool();
    }
  });

  // The same strip with nothing seen behind it, and a keyboard the operator took elsewhere meanwhile.
  it("takes an early click back when Windows' frames leave it on no window, and moves the keyboard for neither", async () => {
    const frame = new Map([["w-1", { x: 109, y: 100, width: 582, height: 391 }]]);
    const behind = win("w-3", "Behind", { x: 400, y: 100, width: 700, height: 400 });
    for (const before of ["nothing", "region", "behind"] as const) {
      world.windows.length = 0;
      world.ipc.clear();
      world.screenSources = Promise.resolve([{ display_id: "1", id: "screen:1:0", thumbnail: picture("screen") }]);
      const listing = deferred<AdWindow[]>();
      const { host, ask, reads, frames, updates, drawn, drag, click } = setup({ list: listing.promise, focus: true });
      const pressing = host.press();
      await shown();
      if (before === "region") drag(900, 200, 1000, 300);
      const place = ask().bounds;
      click(695, 160);
      listing.resolve(before === "behind" ? [CHAT, behind] : [CHAT, BROWSER]);
      await pressing;
      expect(updates().at(-1)!.target!.app).toBe("");
      ask().focused = false;
      frames.resolve(frame);
      await flush();
      for (const read of reads.values()) read.resolve(tree("hi"));
      await flush();
      await flush();
      const last = updates().at(-1)!;
      expect([before, last.state, last.target?.kind ?? null, last.target?.app ?? null]).toEqual({
        nothing: [before, "choosing", null, null],
        region: [before, "ready", "region", "Browser"],
        behind: [before, "ready", "window", "Behind"],
      }[before]);
      expect([before, ask().focused, drawn().at(-1)!.target?.windowId ?? null]).toEqual([before, false, { nothing: null, region: "w-2", behind: "w-3" }[before]]);
      if (before === "region") expect(ask().bounds).toEqual(place);
      // As before the click: the face again, the card folded over nothing.
      expect([before, last.folded, drawn().at(-1)!.choosing]).toEqual([before, before === "nothing", before === "nothing"]);
      host.cool();
    }
  });

  it("ends a pick whole when the displays change under it, and not for the work area alone", async () => {
    const { host, ask, updates } = setup({ focus: true });
    host.warm();
    await host.press();
    const changed = world.displaysChanged.get("display-metrics-changed")!;
    changed({}, {}, ["workArea"]);
    expect([ask().visible, ask().focused]).toEqual([true, true]);
    changed({}, {}, ["bounds", "workArea"]);
    // The keyboard goes back with the window, and the next press starts over.
    expect([ask().visible && !ask().minimized, ask().focused, updates().at(-1)!.picking]).toEqual([false, false, false]);
    await host.press();
    expect([ask().visible, updates().at(-1)]).toEqual([true, expect.objectContaining({ state: "choosing", picking: true })]);
    host.cool();
  });

  it("makes the overlay again when its page went, waiting or in a pick, and gives the keyboard back", async () => {
    const live = () => world.windows.filter((window) => window.options.focusable === false && !window.destroyed);
    const { host, ask } = setup({ focus: true });
    host.warm();
    await flush();
    const [waiting] = live();
    waiting!.page["render-process-gone"]!({}, { reason: "crashed" });
    expect(live()).toEqual([]);
    await host.press();
    const [shownOne] = live();
    expect(shownOne).not.toBe(waiting);
    shownOne!.page["render-process-gone"]!({}, { reason: "crashed" });
    expect([live(), ask().focused, world.notified]).toEqual([[], false, ["ask-failed"]]);
    host.cool();
  });

  it("fails a press whose small window never drew, which would hold the keyboard unseen", async () => {
    vi.useFakeTimers();
    const { host, ask, updates, pageDrew, logged } = setup({ focus: true });
    const late = async (drew: boolean) => {
      const pressing = host.press();
      await vi.advanceTimersByTimeAsync(100);
      await pressing;
      if (drew) pageDrew((updates().at(-1) as unknown as { session: string }).session);
      await vi.advanceTimersByTimeAsync(20_000);
    };
    await late(true);
    expect([ask().focused, world.notified]).toEqual([true, []]);
    host.cool();
    const held = ask();
    await late(false);
    expect([held.destroyed, held.focused, world.notified]).toEqual([true, false, ["ask-failed"]]);
    expect(logged).toContainEqual(["ask.pick_failed", { reason: "page_late" }]);
    host.cool();
    vi.useRealTimers();
  });

  it("folds the card while a drag runs, lets the mouse through it, and unfolds it where the drag was let go", async () => {
    const { host, updates, click, ask, drag, reads, frames } = setup();
    await host.press();
    click(300, 300, "w-1");
    const at = ask().bounds;
    world.ipc.get(PICK_POINTER_CHANNEL)!({ sender: world.windows.filter((window) => window.options.focusable === false && !window.destroyed).at(-1)!.webContents }, "drag", 1000, 400);
    expect([updates().at(-1)!.folded, ask().ignoring]).toEqual([true, [true, { forward: true }]]);
    // The drag is the pick from its start: the window's read that ends meanwhile is of a pick left behind.
    expect(updates().at(-1)).toMatchObject({ pick: 2, state: "choosing", target: null });
    reads.get("w-1")!.resolve(tree("hello"));
    frames.resolve(new Map());
    await flush();
    await flush();
    expect(updates().at(-1)).toMatchObject({ pick: 2, state: "choosing" });
    drag(900, 300, 1000, 400);
    expect(updates().at(-1)).toMatchObject({ folded: false, target: { kind: "region" } });
    expect(ask().bounds).not.toEqual(at);
    host.cool();
  });

  it("picks again on another click, under a new pick number, and moves the card there", async () => {
    const { host, updates, click, ask, order } = setup();
    await host.press();
    click(300, 300, "w-1");
    const first = ask().bounds;
    click(1000, 300, "w-2");
    expect(updates().filter((update) => update.state === "reading").map((update) => [update.pick, update.target!.app])).toEqual([[1, "Chat"], [2, "Browser"]]);
    expect(ask().bounds).not.toEqual(first);
    // The same window again is a pick too: its picture may have been left out, or a send may wait on it.
    click(1010, 310, "w-2");
    expect(updates().at(-1)).toMatchObject({ pick: 3, state: "reading", target: { app: "Browser" } });
    expect(order).toEqual(["w-1", "w-2"]);
    host.cool();
  });

  it("gives the small window the keyboard back at a pick when another window took it, and never at a picture or a text coming in", async () => {
    world.windowSources = Promise.resolve([{ id: "window:1:0", thumbnail: picture("window") }]);
    const { host, reads, frames, ask, click } = setup({ focus: true });
    await host.press();
    ask().focused = false;
    click(300, 300, "w-1");
    expect(ask().focused).toBe(true);
    ask().focused = false;
    frames.resolve(new Map());
    reads.get("w-1")!.resolve(tree("hello"));
    await flush();
    expect(ask().focused).toBe(false);
    host.cool();
  });

  it("hands the small window the press's picture and the app's icon under the same pick while the text is still read, and the icon alone where there is no picture", async () => {
    world.windowSources = Promise.resolve([{ id: "window:1:0", thumbnail: picture("window"), appIcon: picture("icon") }]);
    const { host, updates, click, drag } = setup({ noFrames: true });
    await host.press();
    await flush();
    click(300, 300, "w-1");
    const told = () => updates().filter((update) => update.state !== "choosing").map((update) => { const { pick, state, icon, preview } = update as unknown as { pick: number; state: string; icon: string | null; preview: { data: string } | null }; return [pick, state, icon, preview && Buffer.from(preview.data, "base64").toString()]; });
    expect(told()).toEqual([[1, "reading", "data:image/png;base64,icon", "window"]]);
    // With no picture of the displays, a region has its app's icon alone.
    drag(120, 120, 300, 200);
    expect(told().at(-1)).toEqual([2, "reading", "data:image/png;base64,icon", null]);
    host.cool();
  });

  it("sends what is known about the picked app with the pick, and nothing for an app with no lines", async () => {
    const { host, reads, frames, updates, click } = setup({ known: (app) => (app === "Chat" ? ["the + button opens a box"] : []) });
    await host.press();
    frames.resolve(new Map());
    click(300, 300, "w-1");
    reads.get("w-1")!.resolve(tree("hello"));
    await flush();
    expect(updates().at(-1)).toMatchObject({ state: "ready", target: { app: "Chat" }, bundle: { known: ["the + button opens a box"] } });
    click(900, 200, "w-2");
    reads.get("w-2")!.resolve(tree("page"));
    await flush();
    expect(updates().at(-1)).toMatchObject({ state: "ready", target: { app: "Browser" } });
    expect(updates().at(-1)!.bundle).not.toHaveProperty("known");
    host.cool();
  });

  it("reads a region over no window as its picture alone, naming no window", async () => {
    const shot = picture("screen");
    world.screenSources = Promise.resolve([{ display_id: "1", thumbnail: { ...shot, getSize: () => ({ width: 3456, height: 2234 }) } }]);
    const { host, updates, drag, order, frames } = setup();
    await host.press();
    frames.resolve(new Map());
    await flush();
    drag(1500, 900, 1700, 1050);
    await flush();
    const last = updates().at(-1) as unknown as { state: string; target: { app: string }; bundle: { window: { id: string }; image: { source: string } } };
    expect([last.state, last.target.app, last.bundle.window.id, last.bundle.image.source]).toEqual(["ready", "", "", "screen"]);
    expect(order).toEqual([]);
    host.cool();
  });

  it("picks an element when clicked after its window tree is read, and falls back to the whole window outside elements", async () => {
    const { host, reads, frames, updates, click, hover } = setup();
    await host.press();
    frames.resolve(new Map());
    hover(150, 135, "w-1");
    reads.get("w-1")!.resolve({
      app: "Chat",
      snapshot_id: "s1",
      complete: true,
      tree: {
        role: "window",
        bounds: CHAT.bounds,
        children: [{ role: "button", ref_id: "@s1:e1", name: "Send", available_actions: ["Click"], bounds: { x: 120, y: 120, width: 80, height: 30 } }],
      },
    });
    await flush();
    click(150, 135, "w-1", "0");
    await flush();
    const last = updates().at(-1)!;
    expect(last.state).toBe("ready");
    expect(last.target!.kind).toBe("element");
    expect((last.bundle as unknown as { picked: { role: string; name: string } }).picked).toMatchObject({ role: "button", name: "Send" });
    click(500, 400, "w-1", null);
    await flush();
    expect(updates().at(-1)!.target!.kind).toBe("window");
    // A click naming an element no longer in the list voids the pick: the small window is told to pick again.
    click(150, 135, "w-1", "9.9");
    await flush();
    expect(updates().at(-1)).toMatchObject({ state: "failed", failure: "gone", bundle: null });
    host.cool();
  });

  // Review S1: once Windows' frames replaced the windows' bounds, an element was cut from the window's picture as if the
  // picture covered the frame, so its neighbour's pixels came along; and a pick made before the frames kept its old bounds.
  it("cuts a picked element from the window picture by the bounds the picture was taken at, with frames in before the click or after", async () => {
    const frame = { x: 109, y: 100, width: 582, height: 391 };
    for (const framesFirst of [true, false]) {
      for (const [element, point] of [["0", [250, 220]], ["1", [685, 160]]] as const) {
        world.windows.length = 0;
        world.ipc.clear();
        const cuts: string[] = [];
        const shot = { isEmpty: () => false, getSize: () => ({ width: 1200, height: 800 }), crop: (r: AdRect) => (cuts.push(`${r.x},${r.y} ${r.width}x${r.height}`), shot), resize: () => shot, toJPEG: () => Buffer.from("jpeg") };
        world.windowSources = Promise.resolve([{ id: "window:1:0", thumbnail: shot }]);
        const { host, reads, frames, updates, click, hover } = setup();
        await host.press();
        hover(point[0], point[1], "w-1");
        reads.get("w-1")!.resolve({
          app: "Chat",
          snapshot_id: "s1",
          complete: true,
          tree: {
            role: "window",
            bounds: CHAT.bounds,
            children: [
              { role: "button", ref_id: "@s1:e1", name: "Send", available_actions: ["Click"], bounds: { x: 200, y: 200, width: 100, height: 40 } },
              { role: "button", ref_id: "@s1:e2", name: "More", available_actions: ["Click"], bounds: { x: 680, y: 150, width: 16, height: 20 } },
            ],
          },
        });
        await flush();
        if (framesFirst) frames.resolve(new Map([["w-1", frame]]));
        await flush();
        click(point[0], point[1], "w-1", element);
        await flush();
        frames.resolve(new Map([["w-1", frame]]));
        await flush();
        const ready = updates().at(-1)! as unknown as { state: string; bundle: { picked: { fullyVisible: boolean; bounds: { window: number[] } }; image: { area: number[] } } };
        expect(ready.state).toBe("ready");
        if (element === "0") {
          expect(cuts.at(-1)).toBe("200,200 200x80");
          expect(ready.bundle.image.area).toEqual([200, 200, 100, 40]);
          expect(ready.bundle.picked.bounds.window).toEqual([91, 100, 100, 40]);
        } else {
          expect(ready.bundle.picked.fullyVisible).toBe(false);
        }
        host.cool();
      }
    }
  });

  // Review round 2, S1/S3: an element gone from the list between the outline and the click, or left nowhere by Windows'
  // frames, made the earlier pick go with the question, or kept the element's old bounds.
  it("voids the pick when the element pointed at is gone, so neither an earlier pick nor the window is sent for it", async () => {
    for (const how of ["click", "frames"] as const) {
      world.windows.length = 0;
      world.ipc.clear();
      const { host, reads, frames, updates, click, hover } = setup();
      await host.press();
      hover(695, 160, "w-1");
      reads.get("w-1")!.resolve({
        app: "Chat",
        snapshot_id: "s1",
        complete: true,
        // Inside the listed bounds (right edge 700), wholly past the frame's (691).
        tree: { role: "window", bounds: CHAT.bounds, children: [{ role: "button", ref_id: "@s1:e1", name: "More", available_actions: ["Click"], bounds: { x: 692, y: 150, width: 6, height: 20 } }] },
      });
      await flush();
      if (how === "click") click(695, 160, "w-1", "9.9");
      else click(695, 160, "w-1", "0");
      frames.resolve(new Map([["w-1", { x: 109, y: 100, width: 582, height: 391 }]]));
      await flush();
      await flush();
      const last = updates().at(-1)! as unknown as { state: string; failure: string; target: { kind: string } };
      expect([how, last.state, last.failure, last.target.kind]).toEqual([how, "failed", "gone", "element"]);
      expect(updates().filter((update) => update.state === "ready")).toEqual([]);
      // The same window picked again after the void is read and ready, not taken as already picked.
      click(300, 300, "w-1", null);
      await flush();
      expect(updates().at(-1)).toMatchObject({ state: "ready", target: { kind: "window" } });
      host.cool();
    }
  });

  it("picks nothing for a click the overlay found no window under", async () => {
    const { host, updates, click } = setup();
    await host.press();
    const before = updates().length;
    click(1600, 1000, null, null);
    await flush();
    expect(updates()).toHaveLength(before);
    host.cool();
  });

  // Review round 2, O4: the second display's overlay failing left the first made and the next warm making none.
  it("makes every display's overlay or none, and says so at the press when it cannot", async () => {
    world.displays = 2;
    world.overlayFailsAt = 2;
    const { host, logged, ask } = setup();
    const live = () => world.windows.filter((window) => window.options.focusable === false && !window.destroyed);
    // The app's start and the switch go on; the press makes it again and says so if it cannot.
    host.warm();
    expect(live()).toHaveLength(0);
    expect(logged.map(([event]) => event)).toContain("ask.warm_failed");
    host.warm();
    expect(live()).toHaveLength(2);
    host.cool();
    world.overlaysFail = true;
    await host.press();
    expect(world.notified).toEqual(["ask-failed"]);
    expect(logged.some(([event, fields]) => event === "ask.pick_failed" && (fields as { reason: string }).reason === "overlay")).toBe(true);
    expect(ask().visible).toBe(false);
    world.overlaysFail = false;
    host.cool();
  });

  it("ends the pick and says so when the window list cannot be read", async () => {
    const refused = Promise.reject(new Error("list"));
    refused.catch(() => undefined);
    const { host, logged, ask } = setup({ list: refused });
    await host.press();
    expect(world.notified).toEqual(["ask-failed"]);
    expect(logged.some(([event, fields]) => event === "ask.pick_failed" && (fields as { reason: string }).reason === "list")).toBe(true);
    expect(ask().visible).toBe(false);
    host.cool();
  });

  // Round 3, O1: a thrown message shaped like a word (a project's name) reached the log as the failure's code.
  it("logs a read failure's code only when it is one the reader or agent-desktop defines", async () => {
    const { host, reads, frames, logged, hover } = setup();
    await host.press();
    frames.resolve(new Map());
    hover(1000, 300, "w-2");
    const { AgentDesktopError } = await import("./agentDesktop");
    reads.get("w-2")!.reject(new AgentDesktopError("read", "Project_Alice"));
    await flush();
    expect(logged.filter(([event]) => event === "ask.read_failed").map(([, fields]) => fields)).toEqual([{ reason: "read", code: "other" }]);
    host.cool();
  });

  it("keeps the one overlay when a pick's end comes twice", async () => {
    const { host, endPicking, closePick } = setup();
    host.warm();
    await host.press();
    const live = () => world.windows.filter((window) => window.options.focusable === false && !window.destroyed);
    const made = live();
    endPicking();
    closePick();
    expect(live()).toEqual(made);
    host.cool();
  });

  it("makes the small window see-through with no shadow of the system's, so only the page's card shows", async () => {
    const { host, ask } = setup();
    await host.press();
    expect(ask().options).toMatchObject({ transparent: true, hasShadow: false });
    expect(ask().options).not.toHaveProperty("backgroundColor");
    host.cool();
  });

  // Review round 1, S1: the window is larger than its card by the shadow's room, and stands over the picked window's edge.
  it("leaves every click beside its card to the window below once it unfolds, and takes those on it", async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    const through = [true, { forward: true }];
    const { host, click, closePick, card, ask } = setup();
    await host.press();
    // Folded, it takes no mouse at all, wherever the pointer is.
    world.cursor = { x: ask().bounds.x + 40, y: ask().bounds.y + 30 };
    vi.advanceTimersByTime(50);
    expect(ask().ignoring).toEqual(through);
    const pointer = (x: number, y: number) => {
      world.cursor = { x, y };
      vi.advanceTimersByTime(50);
      return ask().ignoring;
    };
    click(300, 300, "w-1");
    const { x, y } = ask().bounds;
    expect(pointer(x + 40, y + 30)).toEqual([false]);
    expect(pointer(x + 4, y + 30)).toEqual(through);
    card({ x: 20, y: 12, width: 382, height: 60, held: false });
    expect(pointer(x + 40, y + 70)).toEqual([false]);
    expect(pointer(x + 40, y + 90)).toEqual(through);
    // A selection dragged out of the card stays its own until it is let go.
    pointer(x + 40, y + 30);
    card({ x: 20, y: 12, width: 382, height: 60, held: true });
    expect(pointer(x + 4, y + 30)).toEqual([false]);
    card({ x: 20, y: 12, width: 382, height: 60, held: false });
    expect(ask().ignoring).toEqual(through);
    closePick();
    // Away, nothing reads the pointer for it.
    expect(ask().ignoring).toEqual([false]);
    expect(vi.getTimerCount()).toBe(0);
    host.cool();
    vi.useRealTimers();
  });

  it("gives the keyboard back by hiding the small window on macOS and minimizing it on Windows, and brings it back at the next press", async () => {
    for (const platform of ["darwin", "win32"]) {
      await onPlatform(platform, async () => {
        world.windows.length = 0;
        world.ipc.clear();
        const { host, ask, closePick } = setup({ focus: true });
        await host.press();
        closePick();
        expect([platform, ask().visible && !ask().minimized, ask().focused, ask().opacity]).toEqual([platform, false, false, 0]);
        await host.press();
        // Over the overlay again: under it, Windows takes the page for covered and it stops drawing (seen 2026-12-15).
        expect([ask().visible, ask().minimized, ask().focused, ask().onTop]).toEqual([true, false, true, true]);
        host.cool();
      });
    }
  });

  it("makes the small window again at the next press when its page crashed", async () => {
    const { host, ask } = setup();
    await host.press();
    const crashed = ask();
    crashed.page["render-process-gone"]!({}, { reason: "crashed" });
    expect(crashed.destroyed).toBe(true);
    await host.press();
    const again = world.windows.filter((window) => !window.destroyed && window.visible && window.page["render-process-gone"] && window.options.focusable !== false);
    expect(again).toHaveLength(1);
    expect(again[0]).not.toBe(crashed);
    host.cool();
  });

  it("gives a region its app's icon once the windows' pictures are in, also after its text was read", async () => {
    const sources = deferred<unknown[]>();
    world.windowSources = sources.promise;
    const { host, reads, frames, updates, drag } = setup();
    await host.press();
    frames.resolve(new Map());
    await flush();
    drag(110, 110, 300, 200);
    reads.get("w-1")!.resolve(tree("hello"));
    await flush();
    expect(updates().at(-1)).toMatchObject({ state: "ready", pick: 1, icon: null });
    const icon = { isEmpty: () => false, resize: () => icon, toDataURL: () => "data:image/png;base64,icon" };
    sources.resolve([{ id: "window:1:0", thumbnail: { isEmpty: () => true }, appIcon: icon }]);
    await flush();
    expect(updates().at(-1)).toMatchObject({ state: "ready", pick: 1, icon: "data:image/png;base64,icon" });
    host.cool();
  });

  it("ends the pick and opens Accessibility's settings on macOS, and does nothing elsewhere", async () => {
    const { host, updates, openSettings } = setup();
    await host.press();
    await onPlatform("win32", async () => openSettings());
    expect([world.opened, (updates().at(-1) as unknown as { picking: boolean }).picking]).toEqual([[], true]);
    await onPlatform("darwin", async () => openSettings());
    expect(world.opened).toEqual([expect.stringContaining("Privacy_Accessibility")]);
    expect((updates().at(-1) as unknown as { picking: boolean }).picking).toBe(false);
    host.cool();
  });

  // A page made again after each pick drew its first face 0.1 to 0.3 s later than one that had drawn before (2026-12-15).
  it("puts the same overlay away at each pick's end once its page drew nothing, and shows it again at the next press", async () => {
    const { host, closePick, endPicking } = setup();
    host.warm();
    const live = () => world.windows.filter((window) => window.options.focusable === false && !window.destroyed);
    const overlay = live()[0]!;
    const cleared = () => world.ipc.get(PICK_POINTER_CHANNEL)!({ sender: overlay.webContents }, "cleared", 0, 0);
    await host.press();
    expect(overlay.visible).toBe(true);
    closePick();
    // The page is told to draw nothing, and the app under it gets the mouse at once.
    expect([overlay.sent.at(-1), overlay.ignoring]).toEqual([[PICK_STATE_CHANNEL, null], [true]]);
    expect(overlay.visible).toBe(true);
    cleared();
    expect([overlay.visible, overlay.destroyed, overlay.ignoring]).toEqual([false, false, [false]]);
    await host.press();
    expect(live()).toEqual([overlay]);
    expect(overlay.visible).toBe(true);
    endPicking();
    cleared();
    host.cool();
    expect(live()).toHaveLength(0);
  });

  it("puts an overlay away whose page never says it drew nothing, after a while", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const { host, closePick, logged } = setup();
    host.warm();
    const overlay = world.windows.find((window) => window.options.focusable === false)!;
    const pressing = host.press();
    await vi.advanceTimersByTimeAsync(50);
    await pressing;
    closePick();
    await vi.advanceTimersByTimeAsync(500);
    expect([overlay.visible, logged.some(([event]) => event === "ask.overlay_park_late")]).toEqual([false, true]);
    vi.useRealTimers();
    host.cool();
  });

  it("leaves no window of its own once the switch goes off, and makes none before it is on", async () => {
    const { host, hover, ask } = setup();
    expect(world.windows).toEqual([]);
    host.attached();
    expect(world.windows).toEqual([]);
    host.warm();
    await host.press();
    hover(300, 300, "w-1");
    host.turnOff();
    expect(world.windows.length).toBeGreaterThan(0);
    expect(world.windows.filter((window) => !window.destroyed)).toEqual([]);
    // What the last pick showed is gone with them: a page made when it is turned on again is told nothing.
    world.windows.length = 0;
    host.warm();
    const reply = { send: vi.fn() };
    world.ipc.get(ASK_GET_CHANNEL)!({ sender: Object.assign(ask().webContents as object, reply), senderFrame: { parent: null, url: "http://127.0.0.1:4100/?ask=1" } });
    expect(reply.send).not.toHaveBeenCalled();
    host.turnOff();
  });

  for (const first of ["text", "frames"] as const) {
    it(`finishes a pick once when its ${first} come${first === "text" ? "s" : ""} first`, async () => {
      const { host, reads, frames, updates, click } = setup();
      await host.press();
      click(300, 300, "w-1");
      if (first === "text") reads.get("w-1")!.resolve(tree("hello"));
      else frames.resolve(new Map([["w-1", { x: 101, y: 100, width: 598, height: 399 }]]));
      await flush();
      if (first === "text") frames.resolve(new Map([["w-1", { x: 101, y: 100, width: 598, height: 399 }]]));
      else reads.get("w-1")!.resolve(tree("hello"));
      await flush();
      const picked = updates().filter((update) => update.state !== "choosing");
      expect(picked.map((update) => [update.state, update.target!.app])).toEqual([["reading", "Chat"], ["ready", "Chat"]]);
      expect(picked[1]!.bundle!.pieces.map((piece) => piece.text)).toEqual(["hello"]);
      host.cool();
    });
  }

  it("finishes only the pick the operator made last when they pick again before the frames arrive", async () => {
    const { host, reads, frames, updates, click } = setup();
    await host.press();
    click(300, 300, "w-1");
    click(1000, 300, "w-2");
    await flush();
    frames.resolve(new Map());
    reads.get("w-1")!.resolve(tree("chat"));
    reads.get("w-2")!.resolve(tree("page"));
    await flush();
    expect(updates().filter((update) => update.state !== "choosing").map((update) => [update.state, update.target!.app])).toEqual([["reading", "Chat"], ["reading", "Browser"], ["ready", "Browser"]]);
    host.cool();
  });
});

describe("a quit", () => {
  it("is clean when every child stops, and when one refuses still waits for the others before it says so", async () => {
    const clean = setup();
    await clean.host.stop();
    expect(clean.logged.filter(([event]) => event.startsWith("ask.stop"))).toEqual([]);

    const frames = deferred<void>();
    const { host, logged } = setup({ reader: () => Promise.reject(new Error("reader_state_left")), frames: () => frames.promise });
    let answered = false;
    const stopping = host.stop().then(() => (answered = true));
    await flush();
    expect(answered).toBe(false);
    frames.resolve();
    await stopping;
    expect(logged.filter(([event]) => event.startsWith("ask.stop"))).toEqual([["ask.stop_failed", { detail: "reader_state_left" }]]);
  });
});

describe("the small window's place", () => {
  it("follows the pointer by its handle, opens where it was let go at the next press too, and beside the pick again once the displays change", async () => {
    const file = placesFile();
    const { host, click, move, endPicking, ask } = setup({ places: file });
    const card = () => cardOf(ask().bounds);
    await host.press();
    click(300, 300, "w-1");
    // Beside the pointer, where the face stood.
    expect(card()).toMatchObject({ x: 316, y: 318 });
    world.cursor = { x: 400, y: 330 };
    move("start");
    world.cursor = { x: 900, y: 10 };
    move("end");
    // Its top stops at the work area's, under the menu bar.
    expect(card()).toMatchObject({ x: 816, y: 25 });
    endPicking();
    await host.press();
    click(100, 900, "w-2");
    expect(card()).toMatchObject({ x: 816, y: 25 });
    // Kept across launches, with the displays it was put on.
    expect(JSON.parse(fs.readFileSync(file, "utf8"))).toMatchObject({ card: { x: 816, y: 25 }, pill: null });
    world.displaysChanged.get("display-added")!(null, null, []);
    await host.press();
    click(300, 300, "w-1");
    expect(card()).toMatchObject({ x: 316, y: 318 });
    host.cool();
  });

  it("keeps the card whole on the screen however far it is dragged, and moves nothing for a press that did not move", async () => {
    const { host, click, move, ask, logged } = setup();
    const card = () => cardOf(ask().bounds);
    await host.press();
    click(300, 300, "w-1");
    world.cursor = { x: 320, y: 320 };
    move("start");
    world.cursor = { x: 322, y: 321 };
    move("end");
    expect(card()).toMatchObject({ x: 316, y: 318 });
    expect(logged.some(([event]) => event === "ask.window_moved")).toBe(false);
    move("start");
    world.cursor = { x: 5000, y: 5000 };
    move("end");
    const { x, y, width, height } = card();
    expect([x + width, y + height]).toEqual([1728, 25 + 1092]);
    host.cool();
  });
});

describe("folding the small window into its pill, and closing it", () => {
  const pill = () => world.windows.find((window) => String((window.options.webPreferences as { preload?: string }).preload).endsWith("pill-preload.js"));
  const said = () => pill()!.sent.filter(([channel]) => channel === PILL_STATE_CHANNEL).map(([, state]) => state as { state: string; words: string } | null).at(-1);
  const pillEvent = () => ({ sender: pill()!.webContents, senderFrame: { parent: null } });

  // Operator decision 2026-12-17 (Hide & Peek): two forms only, the open window and the pill, which stays until its ×.
  it("folds into a pill that stays until its ×, saying what the conversation does, whatever happens to the work", async () => {
    const { host, click, activity, fold, ask } = setup();
    await host.press();
    click(300, 300, "w-1");
    activity(true);
    vi.useFakeTimers();
    fold();
    expect([ask().visible, pill()!.visible, said()]).toEqual([false, true, { dark: false, platform: "darwin", state: "working", words: "native.pill.working", close: "native.pill.close" }]);
    // Above every window: at `floating` Windows left it under Hide's own window, where no press reached it.
    expect([pill()!.onTop, pill()!.level]).toEqual([true, "screen-saver"]);
    // Throttled when hidden, as a page is: an unthrottled one would not hear that its window hid, and would keep the
    // conversation's agent open ahead.
    expect((ask().options.webPreferences as { backgroundThrottling?: boolean }).backgroundThrottling).toBeUndefined();
    // An agent's background press at a place goes through the pill as through the small window.
    expect([ask(), pill()!].map((window) => host.isSmall(window as never))).toEqual([true, true]);
    // At the bottom right of the screen the window was on, 12 DIPs in.
    expect(cardOf(pill()!.bounds)).toEqual({ x: 1728 - 264 - 12, y: 25 + 1092 - 36 - 12, width: 264, height: 36 });
    // The work ended with an answer not read yet: the pill says so, and stays.
    activity(false, null, true);
    expect(said()).toMatchObject({ state: "answered", words: "native.pill.answered" });
    vi.advanceTimersByTime(60_000);
    expect(pill()!.visible).toBe(true);
    // Read in Hide's own window: nothing to say, the face and × alone.
    activity(false, null, false);
    expect(said()).toMatchObject({ state: "idle", words: "" });
    // Its ×: the pill goes and the window stays closed, also when the conversation moves again.
    world.ipc.get(PILL_CLOSE_CHANNEL)!(pillEvent());
    expect([pill()!.visible, ask().visible, said()]).toEqual([false, false, null]);
    activity(true);
    activity(false, "desk:4:9");
    expect([pill()!.visible, ask().visible]).toEqual([false, false]);
    vi.useRealTimers();
    host.cool();
  });

  it("says a question first, then work, then an unread answer, and folds into a pill when nothing goes on", () => {
    expect([
      pillState({ working: true, asking: "desk:4:9", unread: true }),
      pillState({ working: true, asking: null, unread: true }),
      pillState({ working: false, asking: null, unread: true }),
      pillState({ working: false, asking: null, unread: false }),
    ]).toEqual(["asking", "working", "answered", "idle"]);
  });

  it("folds into a pill when nothing works, and closes with × or Esc leaving none", async () => {
    const quiet = setup();
    await quiet.host.press();
    quiet.click(300, 300, "w-1");
    quiet.fold();
    expect([pill()!.visible, said()]).toEqual([true, expect.objectContaining({ state: "idle", words: "" })]);
    quiet.host.cool();

    // × on the window (the page's close) and Esc over a pick close it: no pill, while the conversation works too.
    for (const how of ["page", "escape"] as const) {
      world.windows.length = 0;
      world.ipc.clear();
      const closed = setup();
      await closed.host.press();
      closed.click(300, 300, "w-1");
      closed.activity(true);
      if (how === "page") closed.closePick();
      else world.shortcuts.get("Escape")!();
      expect([closed.ask().visible, pill()]).toEqual([false, undefined]);
      // Nothing brings a closed window back, a question included.
      closed.activity(true, "desk:4:9");
      expect(closed.ask().visible).toBe(false);
      closed.host.cool();
    }
  });

  it("opens Hide's own window beside the small one and leaves it as it is, above the other windows", async () => {
    const { host, click, endPicking, openHide, ask } = setup({ focus: true });
    await host.press();
    click(300, 300, "w-1");
    endPicking();
    openHide();
    expect(world.openedHide).toBe(1);
    expect([ask().visible, ask().minimized, ask().onTop, ask().level, pill()]).toEqual([true, false, true, "screen-saver", undefined]);
    host.cool();
  });

  it("brings the window back without the keyboard for a question, and with it for a press on the pill, which moves without bringing it back when dragged", async () => {
    const { host, click, activity, fold, endPicking, ask } = setup({ focus: true });
    await host.press();
    click(300, 300, "w-1");
    endPicking();
    activity(true);
    fold();
    expect(ask().visible).toBe(false);
    activity(true, "desk:4:9");
    expect([ask().visible, ask().focused, ask().opacity, pill()!.visible]).toEqual([true, false, 1, false]);
    expect([ask().onTop, ask().level]).toEqual([true, "screen-saver"]);
    // Folded again, the same question does not bring it back twice: the pill says it waits.
    fold();
    activity(true, "desk:4:9");
    expect([ask().visible, said()]).toEqual([false, expect.objectContaining({ state: "asking", words: "native.pill.asking" })]);
    world.cursor = { x: 1600, y: 1080 };
    world.ipc.get(PILL_PRESS_CHANNEL)!(pillEvent(), "start");
    world.cursor = { x: 800, y: 500 };
    world.ipc.get(PILL_PRESS_CHANNEL)!(pillEvent(), "end");
    expect([ask().visible, pill()!.visible, cardOf(pill()!.bounds)]).toEqual([false, true, expect.objectContaining({ x: 1452 - 800, y: 1069 - 580 })]);
    world.ipc.get(PILL_PRESS_CHANNEL)!(pillEvent(), "start");
    world.ipc.get(PILL_PRESS_CHANNEL)!(pillEvent(), "end");
    expect([ask().visible, ask().focused, pill()!.visible]).toEqual([true, true, false]);
    host.cool();
  });

  it("brings the window back on Windows without the keyboard for a question, restoring it from minimized", async () => {
    await onPlatform("win32", async () => {
      const { host, click, activity, fold, ask } = setup({ focus: true });
      await host.press();
      click(300, 300, "w-1");
      activity(true);
      fold();
      expect(ask().minimized).toBe(true);
      world.steps = [];
      activity(true, "desk:4:9");
      expect([ask().visible, ask().minimized, ask().focused, world.steps.includes("focus")]).toEqual([true, false, false, false]);
      host.cool();
    });
  });

  // macOS (measured 2026-12-17): a press on the pill makes Hide active; the pill going would hand the keyboard to Hide's
  // main window, which would come forward. It goes back to the app the operator was in instead.
  it("gives the keyboard back to the app the operator was in when the pill a press activated Hide with goes, and leaves Hide's main window where it stands", async () => {
    const { host, click, activity, fold } = setup();
    const main = new (await import("electron")).BrowserWindow({ webPreferences: { preload: "/app/dist/preload.js" } }) as unknown as FakeWindow & { focusable: boolean };
    await host.press();
    click(300, 300, "w-1");
    activity(true);
    // The click on the overlay brought Hide in front: folding gives the keyboard back.
    world.steps = [];
    fold();
    // The pill shows (`window`) at once; Hide hides once the pick's overlay is put away, and comes back without being in front.
    expect(world.steps).toEqual(["focusable:false", "window"]);
    for (const overlay of world.windows.filter((window) => String((window.options.webPreferences as { preload?: string }).preload).endsWith("pick-preload.js"))) world.ipc.get(PICK_POINTER_CHANNEL)!({ sender: overlay.webContents }, "cleared", 0, 0);
    await new Promise((resolve) => setImmediate(resolve));
    await new Promise((resolve) => setImmediate(resolve));
    expect(world.steps.slice(2)).toEqual(["app-hide", "focusable:true", "unhideWithoutActivation"]);
    // A press on the pill brought Hide in front; its × then.
    world.ipc.get(PILL_PRESS_CHANNEL)!(pillEvent(), "start");
    world.steps = [];
    world.ipc.get(PILL_CLOSE_CHANNEL)!(pillEvent());
    await new Promise((resolve) => setImmediate(resolve));
    expect(world.steps.slice(0, 2)).toEqual(["focusable:false", "app-hide"]);
    await new Promise((resolve) => setImmediate(resolve));
    expect(world.steps.slice(2)).toEqual(["focusable:true", "unhideWithoutActivation"]);
    expect([main.focusable, pill()!.visible]).toEqual([true, false]);
    host.cool();
  });

  it("takes the pill away when the switch goes off", async () => {
    const { host, click, activity, fold } = setup();
    await host.press();
    click(300, 300, "w-1");
    activity(true);
    fold();
    expect(pill()!.visible).toBe(true);
    host.turnOff();
    expect(pill()!.destroyed).toBe(true);
  });
});

describe("the small window held, hidden or brought back", () => {
  it("applies a height asked for while it was held, and stands no taller than the screen it was let go on", async () => {
    const { host, click, move, ask } = setup();
    await host.press();
    click(300, 300, "w-1");
    world.cursor = { x: 400, y: 330 };
    move("start");
    world.ipc.get(ASK_HEIGHT_CHANNEL)!({ sender: ask().webContents, senderFrame: { parent: null, url: "http://127.0.0.1:4100/?ask=1" } }, 420);
    expect(cardOf(ask().bounds).height).not.toBe(420);
    world.cursor = { x: 500, y: 330 };
    move("end");
    expect(cardOf(ask().bounds).height).toBe(420);
    world.ipc.get(ASK_HEIGHT_CHANNEL)!({ sender: ask().webContents, senderFrame: { parent: null, url: "http://127.0.0.1:4100/?ask=1" } }, 5000);
    const card = cardOf(ask().bounds);
    expect(card.y + card.height).toBeLessThanOrEqual(25 + 1092);
    host.cool();
  });

  it("stops following the pointer when the switch goes off while it is held", async () => {
    const { host, click, move, ask } = setup();
    await host.press();
    click(300, 300, "w-1");
    vi.useFakeTimers();
    world.cursor = { x: 400, y: 330 };
    move("start");
    const window = ask();
    host.turnOff();
    const before = { ...window.bounds };
    world.cursor = { x: 900, y: 600 };
    vi.advanceTimersByTime(200);
    expect(window.bounds).toEqual(before);
    vi.useRealTimers();
  });

  it("brings back open a window whose press was cancelled before it picked, and takes the pill away when its page goes", async () => {
    const { host, activity, fold, updates, ask } = setup();
    await host.press();
    activity(true);
    fold();
    expect(updates().at(-1)).toMatchObject({ folded: true, picking: false });
    activity(true, "desk:4:9");
    expect(updates().at(-1)).toMatchObject({ folded: false, picking: false, state: "choosing", target: null });
    fold();
    activity(true, null);
    const pill = world.windows.find((window) => String((window.options.webPreferences as { preload?: string }).preload).endsWith("pill-preload.js"))!;
    expect(pill.visible).toBe(true);
    ask().page["render-process-gone"]!({}, { reason: "crashed" });
    expect(pill.visible).toBe(false);
    host.cool();
  });

  it("decides a click before the frames again as the same pick, without the keyboard, and picks nothing where only the desktop shows", async () => {
    const FRONT = win("w-1", "Front", { x: 100, y: 100, width: 600, height: 400 });
    const BACK = win("w-2", "Back", { x: 0, y: 0, width: 1000, height: 800 });
    for (const [windows, app] of [[[FRONT, BACK], "Back"], [[FRONT], null]] as const) {
      const { host, click, frames, updates } = setup({ list: Promise.resolve([...windows]), focus: true });
      await host.press();
      await flush();
      click(104, 180, "w-1");
      const pick = updates().at(-1)!.pick;
      world.steps = [];
      frames.resolve(new Map([["w-1", { x: 109, y: 100, width: 582, height: 391 }]]));
      await flush();
      const last = updates().at(-1)!;
      expect([last.pick, world.steps.includes("focus")]).toEqual([pick, false]);
      if (app) expect(last).toMatchObject({ target: { kind: "window", app } });
      else expect(last).toMatchObject({ state: "choosing", target: null });
      host.cool();
    }
  });

  it("takes on letting go the height asked for while held, also when it did not move", async () => {
    const { host, click, move, ask } = setup();
    await host.press();
    click(300, 300, "w-1");
    world.cursor = { x: 400, y: 330 };
    move("start");
    world.ipc.get(ASK_HEIGHT_CHANNEL)!({ sender: ask().webContents, senderFrame: { parent: null, url: "http://127.0.0.1:4100/?ask=1" } }, 420);
    move("end");
    expect(cardOf(ask().bounds).height).toBe(420);
    host.cool();
  });

  it("comes back for a question with its conversation and no pick, a pick under way cancelled with the window", async () => {
    const { host, click, activity, fold, updates } = setup();
    await host.press();
    click(300, 300, "w-1");
    expect(updates().at(-1)).toMatchObject({ state: "reading" });
    activity(true);
    fold();
    activity(true, "desk:4:9");
    expect(updates().at(-1)).toMatchObject({ state: "choosing", target: null, folded: false, picking: false, bundle: null });
    host.cool();
  });

  it("decides a window clicked before Windows' frames came again by its point once they do", async () => {
    const FRONT = win("w-1", "Front", { x: 100, y: 100, width: 600, height: 400 });
    const BACK = win("w-2", "Back", { x: 0, y: 0, width: 1000, height: 800 });
    const { host, click, frames, updates } = setup({ list: Promise.resolve([FRONT, BACK]) });
    await host.press();
    await flush();
    // The list's bounds reach 9 px past what shows of the front window; the click lands where the back one shows.
    click(104, 180, "w-1");
    expect(updates().at(-1)).toMatchObject({ target: { app: "Front" } });
    frames.resolve(new Map([["w-1", { x: 109, y: 100, width: 582, height: 391 }]]));
    await flush();
    expect(updates().at(-1)).toMatchObject({ target: { kind: "window", app: "Back" } });
    host.cool();
  });
});
