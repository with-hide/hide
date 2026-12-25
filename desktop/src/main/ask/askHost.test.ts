import { afterAll, afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ASK_CONTINUE_CHANNEL, ASK_RESIZE_CHANNEL, DESK_HIDE_MENU_CHANNEL, ASK_ACTIVITY_CHANNEL, ASK_FOLD_CHANNEL, ASK_HEIGHT_CHANNEL, ASK_MOVE_CHANNEL, ASK_OPEN_HIDE_CHANNEL, ASK_OPEN_PATH_CHANNEL, ASK_PROBE_PATHS_CHANNEL, DESK_HIDE_BUBBLE_CHANNEL, DESK_HIDE_PRESS_CHANNEL, DESK_HIDE_STATE_CHANNEL, ASK_GET_CHANNEL, ASK_CLOSE_CHANNEL, ASK_DRAWN_CHANNEL, ASK_END_PICKING_CHANNEL, ASK_CARD_CHANNEL, ASK_OPEN_SETTINGS_CHANNEL, ASK_PICK_CHANNEL, ASK_UPDATE_CHANNEL, PICK_POINTER_CHANNEL, PICK_STATE_CHANNEL } from "../../channel";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import type { AdRect, AdSnapshot, AdWindow } from "./agentDesktop";

// A stand-in Electron: windows that record what they are sent, the IPC handlers the host registers, one display.
const world = vi.hoisted(() => ({ windows: [] as FakeWindow[], ipc: new Map<string, (...args: unknown[]) => void>(), windowSources: null as Promise<unknown[]> | null, screenSources: null as Promise<unknown[]> | null, steps: [] as string[], space: 0, displays: 1, overlayFailsAt: 0, overlaysMade: 0, overlaysFail: false, notified: [] as string[], opened: [] as string[], external: [] as string[], paths: [] as unknown[][], openedHide: 0, keptBehind: [] as string[], shortcuts: new Map<string, () => void>(), appEvents: new Map<string, (...args: unknown[]) => void>(), cursor: { x: 0, y: 0 }, said: [] as [string, string | null][], smallMoved: 0, displaysChanged: new Map<string, (event: unknown, display: unknown, changed: string[]) => void>() }));
/** The pick overlay's windows, by their preload: the desk Hide cannot be focused either. */
const isOverlay = (options: Record<string, unknown>): boolean => String((options.webPreferences as { preload?: string } | undefined)?.preload).endsWith("pick-preload.js");
type FakeWindow = { page: Record<string, (...args: unknown[]) => void>; ignoring: unknown[]; heard: Record<string, () => void>; bounds: AdRect; options: Record<string, unknown>; sent: [string, unknown][]; visible: boolean; destroyed: boolean; opacity: number; minimized: boolean; onTop: boolean; level: string | undefined; focused: boolean; everySpace: boolean; space: number; webContents: unknown };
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
    webContents = { send: (channel: string, payload: unknown) => this.sent.push([channel, payload]), on: (name: string, run: (...args: unknown[]) => void) => void (this.page[name] = run), once: () => undefined, setWindowOpenHandler: (run: (...args: unknown[]) => void) => void (this.page.windowOpen = run) };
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
    // As macOS has it: a hidden window comes back in the Space it was last shown in, unless it is in every Space then.
    everySpace = false;
    space = 0;
    setVisibleOnAllWorkspaces(on: boolean) {
      if (this.everySpace && !on && this.visible) this.space = world.space;
      this.everySpace = on;
    }
    ignoring: unknown[] = [];
    page: Record<string, (...args: unknown[]) => void> = {};
    getMediaSourceId() { return `window:${isOverlay(this.options) ? 71 : 72}:0`; }
    getNativeWindowHandle() {
      const handle = Buffer.alloc(8);
      handle.writeBigUInt64LE(isOverlay(this.options) ? 71n : 72n);
      return handle;
    }
    setIgnoreMouseEvents(...args: unknown[]) { this.ignoring = args; }
    opacity = 1;
    minimized = false;
    focused = false;
    setOpacity(opacity: number) { this.opacity = opacity; }
    // Windows' SW_SHOWNOACTIVATE shows a minimized window again without activating it.
    showInactive() { this.visible = true; this.minimized = false; world.steps.push(isOverlay(this.options) ? "overlay" : "window"); }
    show() { this.visible = true; }
    focus() { this.focused = true; world.steps.push("focus"); }
    isFocused() { return this.focused; }
    blur() { this.focused = false; }
    hide() { this.visible = false; this.focused = false; }
    minimize() { this.minimized = true; this.focused = false; }
    restore() { this.minimized = false; }
    isMinimized() { return this.minimized; }
    moveTop() { if (isOverlay(this.options)) world.steps.push("overlay"); }
    isVisible() { return this.visible; }
    isDestroyed() { return this.destroyed; }
    destroy() { this.destroyed = true; }
  }
  const display = { id: 1, bounds: { x: 0, y: 0, width: 1728, height: 1117 }, workArea: { x: 0, y: 25, width: 1728, height: 1092 }, scaleFactor: 2 };
  const same = (_window: unknown, rect: AdRect) => rect;
  return {
    BrowserWindow,
    ipcMain: { on: (channel: string, handler: (...args: unknown[]) => void) => world.ipc.set(channel, handler), handle: (channel: string, handler: (...args: unknown[]) => void) => world.ipc.set(channel, handler) },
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
const { deskPose, dockedBody, dockOf, DESK_HIDE, DONE_BUBBLE_MS, DOZE_MS } = await import("./deskHide");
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

function setup(stops: { stackNow?: () => AdWindow[]; places?: string; reader?: () => Promise<void>; frames?: () => Promise<void>; list?: Promise<AdWindow[]>; focus?: boolean; noFrames?: true; appIcon?: (pid: number) => Promise<never>; known?: (app: string) => string[] } = {}) {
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
    stack: { windows: () => (stops.stackNow ? Promise.resolve(stops.stackNow()) : (stops.list ?? Promise.resolve([CHAT, BROWSER]))), cancel: vi.fn(), stop: () => Promise.resolve() },
    appIcon: stops.appIcon ?? null,
    notes: stops.known ? { known: stops.known } : null,
    places: new AskPlaces(stops.places ?? placesFile(), { event: () => undefined }),
    daemonUrl: () => "http://127.0.0.1:4100/#token=t",
    language: () => ({ code: "en", t: ((key: string) => key) as never }),
    openHide: () => void (world.openedHide += 1),
    openExternal: (url: string) => void world.external.push(url),
    probePaths: async (reported: unknown) => (world.paths.push(["probe", reported]), [{ real: "/Users/me/guide.pdf", kind: "file" }]),
    openPath: (reported: unknown) => void world.paths.push(["open", reported]),
    notify: (id: string) => void world.notified.push(id),
    windowsChanged: () => undefined,
    smallMoved: () => void (world.smallMoved += 1),
    distDir: "/app/dist",
    chord: () => "⇧⌘Space",
    showInactive: !stops.focus,
    keepBehind: (window) => void world.keptBehind.push(String(((window as unknown as FakeWindow).options.webPreferences as { preload?: string }).preload).replace(/^.*[\\/]/, "")),
    menu: () => void world.steps.push("menu"),
    trayAnchor: () => null,
    said: (pose: string, doing: string | null) => void world.said.push([pose, doing]),
  });
  const ask = () => world.windows.find((window) => String(window.options.webPreferences && (window.options.webPreferences as { preload: string }).preload).endsWith("ask-preload.js"))!;
  const updates = () => ask().sent.filter(([channel]) => channel === ASK_UPDATE_CHANNEL).map(([, update]) => update as { session: string; state: string; pick: number; folded: boolean; picking: boolean; target: { app: string; kind: string } | null; bundle: { pieces: { text: string }[] } | null });
  const overlay = () => world.windows.filter((window) => String((window.options.webPreferences as { preload?: string }).preload).endsWith("pick-preload.js") && !window.destroyed).at(-1)!;
  const drawn = () => overlay().sent.filter(([channel]) => channel === PICK_STATE_CHANNEL).map(([, state]) => state as { windows: unknown[]; target: { kind: string; windowId: string } | null; pointer: unknown });
  // A click names the window the overlay outlined there, as the page sends it.
  const click = (x: number, y: number, window: string | null = null) => world.ipc.get(PICK_POINTER_CHANNEL)!({ sender: overlay().webContents }, "click", x, y, window);
  const drag = (x: number, y: number, x2: number, y2: number) => {
    world.ipc.get(PICK_POINTER_CHANNEL)!({ sender: overlay().webContents }, "drag", x2, y2);
    world.ipc.get(PICK_POINTER_CHANNEL)!({ sender: overlay().webContents }, "region", x, y, x2, y2);
  };
  const askEvent = () => ({ sender: ask().webContents, senderFrame: { parent: null, url: "http://127.0.0.1:4100/?ask=1" } });
  const endPicking = () => world.ipc.get(ASK_END_PICKING_CHANNEL)!(askEvent());
  const closePick = () => world.ipc.get(ASK_CLOSE_CHANNEL)!(askEvent());
  const attach = () => world.ipc.get(ASK_PICK_CHANNEL)!(askEvent());
  const fold = () => world.ipc.get(ASK_FOLD_CHANNEL)!(askEvent());
  const openSettings = () => world.ipc.get(ASK_OPEN_SETTINGS_CHANNEL)!(askEvent());
  const card = (box: unknown) => world.ipc.get(ASK_CARD_CHANNEL)!(askEvent(), box);
  const pageDrew = (session: unknown) => world.ipc.get(ASK_DRAWN_CHANNEL)!(askEvent(), session);
  const move = (phase: "start" | "end") => world.ipc.get(ASK_MOVE_CHANNEL)!(askEvent(), phase);
  const activity = (working: boolean, asking: string | null = null, unread = false, doing: string | null = null, thread: number | null = null, about: number | null = null, talking = thread !== null) => world.ipc.get(ASK_ACTIVITY_CHANNEL)!(askEvent(), { working, doing, asking, unread, thread, about, talking });
  const openHide = () => world.ipc.get(ASK_OPEN_HIDE_CHANNEL)!(askEvent());
  // The overlay tells the window under the pointer, as the page sends it.
  const outline = (window: string | null) => world.ipc.get(PICK_POINTER_CHANNEL)!({ sender: overlay().webContents }, "outline", 300, 300, window);
  return { move, activity, openHide, fold, attach, host, reads, order, frames, updates, drawn, click, drag, outline, pageDrew, endPicking, closePick, openSettings, card, ask, askEvent, logged };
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
  world.smallMoved = 0;
  world.notified = [];
  world.opened = [];
  world.external = [];
  world.paths = [];
  world.openedHide = 0;
  world.keptBehind = [];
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
  // Operator decisions 2026-12-17: the press opens the card with the keyboard in its box at once, and picks nothing.
  it("opens the small window with the keyboard in its box at the press, picks nothing once the window list is in, and shows it once its page drew the press", async () => {
    const { host, ask, updates, drawn, order, pageDrew } = setup({ focus: true, noFrames: true });
    world.cursor = { x: 300, y: 250 };
    const pressing = host.press();
    expect([ask().visible, ask().focused, ask().opacity]).toEqual([true, true, 0]);
    expect(updates()[0]).toMatchObject({ state: "choosing", folded: false, picking: true, target: null, pick: 0 });
    await pressing;
    await flush();
    // The list names the app in front, and nothing is picked or read for it: a click or a drag picks.
    expect(updates().at(-1)).toMatchObject({ state: "choosing", pick: 0, target: null });
    expect(drawn().at(-1)).toMatchObject({ shown: true, target: null, pointer: { x: 300, y: 250 } });
    expect(order).toEqual([]);
    pageDrew("an earlier press");
    expect(ask().opacity).toBe(0);
    pageDrew((updates()[0] as unknown as { session: string }).session);
    expect(ask().opacity).toBe(1);
    host.cool();
  });

  it("opens the small window first, then has the overlay take the mouse, and only then begins the screen's picture, on macOS and Windows", async () => {
    for (const platform of ["darwin", "win32"] as const) {
      await onPlatform(platform, async () => {
        const { host } = setup();
        host.warm();
        await flush();
        world.steps = [];
        await host.press();
        const order = world.steps.filter((step) => ["window", "overlay", "capture:screen"].includes(step));
        expect([platform, order.slice(0, 3)]).toEqual([platform, ["window", "overlay", "capture:screen"]]);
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
    // Nothing is picked at the press: no icon is asked for until a click.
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

  // Operator 2026-12-17 (Doop "Hide & Peek 마우스 옆 이름표" A): the label at the pointer shows what a press attaches.
  it("gives the label the picture of the window under the pointer and its app's icon, each once it is in, and asks once a window", async () => {
    const asked: number[] = [];
    const given = deferred<never>();
    const taking = deferred<unknown[]>();
    world.windowSources = taking.promise;
    const listed = [{ ...CHAT, pid: 41 }, { ...BROWSER, pid: 42 }];
    const { host, drawn, outline } = setup({ list: Promise.resolve(listed), noFrames: true, appIcon: (pid) => (asked.push(pid), pid === 41 ? given.promise : new Promise<never>(() => undefined)) });
    await host.press();
    await flush();
    const looks = () => (drawn().at(-1) as unknown as { looks: Record<string, { picture: string | null; icon: string | null }> }).looks;
    outline("w-1");
    expect([asked, looks()]).toEqual([[41], { "w-1": { picture: null, icon: null } }]);
    given.resolve(picture("icon") as never);
    await flush();
    expect(looks()["w-1"]).toEqual({ picture: null, icon: "data:image/png;base64,icon" });
    taking.resolve([{ id: "window:1:0", thumbnail: picture("chat") }]);
    await flush();
    expect(looks()["w-1"]).toEqual({ picture: `data:image/jpeg;base64,${Buffer.from("chat").toString("base64")}`, icon: "data:image/png;base64,icon" });
    // Off every window, back over the same one, then another: each window is asked for once.
    outline(null);
    outline("w-1");
    outline("w-2");
    expect([asked, Object.keys(looks())]).toEqual([[41, 42], ["w-1", "w-2"]]);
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
      const made = world.windows.find((window) => isOverlay(window.options))!;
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
      const overlay = world.windows.find((window) => isOverlay(window.options))!;
      overlay.bounds = { x: 0, y: -28, width: 1728, height: 1145 };
      overlay.heard.resize!();
      expect(overlay.bounds).toEqual({ x: 0, y: 0, width: 1728, height: 1117 });
      host.cool();
    });
  });

  it("takes a click and a drag made before the window list is in, and names their windows once it is", async () => {
    const listing = deferred<AdWindow[]>();
    const { host, updates, click, drawn } = setup({ list: listing.promise, noFrames: true });
    const pressing = host.press();
    await shown();
    click(300, 300, null);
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
      // The card stays open where the press opened it.
      expect([before, last.folded]).toEqual([before, false]);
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
    const live = () => world.windows.filter((window) => isOverlay(window.options) && !window.destroyed);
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
    world.ipc.get(PICK_POINTER_CHANNEL)!({ sender: world.windows.filter((window) => isOverlay(window.options) && !window.destroyed).at(-1)!.webContents }, "drag", 1000, 400);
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
    // Pick 0 is the press, which picks nothing; the click is pick 1.
    expect(told().filter(([pick]) => pick !== 0)).toEqual([[1, "reading", "data:image/png;base64,icon", "window"]]);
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
    // No window was read: the press picks nothing, and the region names none.
    expect(order).toEqual([]);
    host.cool();
  });

  it("picks nothing for a click the overlay found no window under", async () => {
    const { host, updates, click } = setup();
    await host.press();
    const before = updates().length;
    click(1600, 1000, null);
    await flush();
    expect(updates()).toHaveLength(before);
    host.cool();
  });

  // Review round 2, O4: the second display's overlay failing left the first made and the next warm making none.
  it("makes every display's overlay or none, and says so at the press when it cannot", async () => {
    world.displays = 2;
    world.overlayFailsAt = 2;
    const { host, logged, ask } = setup();
    const live = () => world.windows.filter((window) => isOverlay(window.options) && !window.destroyed);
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
    const { host, reads, frames, logged, click } = setup();
    await host.press();
    frames.resolve(new Map());
    click(1000, 300, "w-2");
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
    const live = () => world.windows.filter((window) => isOverlay(window.options) && !window.destroyed);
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

  // A drag begun beside the card and let go over it is the overlay's: the card lets the mouse through from the drag's start.
  it("lets every mouse event through from a drag's start, over its card too, until the region is picked", async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    const { host, ask, drag, updates } = setup();
    await host.press();
    const { x, y } = ask().bounds;
    world.cursor = { x: x + 40, y: y + 30 };
    vi.advanceTimersByTime(50);
    expect(ask().ignoring).toEqual([false]);
    // The overlay names the drag at its threshold; the pointer then goes over the card, where the release lands.
    world.ipc.get(PICK_POINTER_CHANNEL)!({ sender: world.windows.filter((window) => isOverlay(window.options)).at(-1)!.webContents }, "drag", x + 40, y + 30);
    vi.advanceTimersByTime(200);
    expect([ask().ignoring, updates().at(-1)!.folded]).toEqual([[true, { forward: true }], true]);
    drag(100, 100, x + 40, y + 30);
    expect(updates().at(-1)).toMatchObject({ folded: false, target: { kind: "region" } });
    vi.useRealTimers();
    host.cool();
  });

  // Review round 1, S1: the window is larger than its card by the shadow's room, and stands over the picked window's edge.
  it("leaves every click beside its card to the window below once it unfolds, and takes those on it", async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    const through = [true, { forward: true }];
    const { host, click, closePick, card, ask } = setup();
    await host.press();
    // Open from the press, it takes the mouse over its card.
    world.cursor = { x: ask().bounds.x + 40, y: ask().bounds.y + 30 };
    vi.advanceTimersByTime(50);
    expect(ask().ignoring).toEqual([false]);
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
    const live = () => world.windows.filter((window) => isOverlay(window.options) && !window.destroyed);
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
    const overlay = world.windows.find((window) => isOverlay(window.options))!;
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
    const { host, click, ask } = setup();
    expect(world.windows).toEqual([]);
    host.attached();
    expect(world.windows).toEqual([]);
    host.warm();
    await host.press();
    click(300, 300, "w-1");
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

// Operator, 2026-12-17: switched from KakaoTalk to Aside with ⌘Tab while picking, the label and the ring still named
// KakaoTalk; a region dragged then would have had the screen of the press.
describe("picking that follows the screen", () => {
  it("reads the window list again while picking, and draws and takes again only what changed", async () => {
    let stack: AdWindow[] = [CHAT, BROWSER];
    const { host, drawn, logged } = setup({ stackNow: () => stack, noFrames: true });
    await host.press();
    await flush();
    const ids = () => drawn().filter(Boolean).at(-1)!.windows.map((one) => (one as { id: string }).id);
    const taken = () => world.steps.filter((step) => step === "capture:screen" || step === "capture:window").length;
    expect(ids()).toEqual(["w-1", "w-2"]);
    const before = taken();
    // ⌘Tab: the browser comes in front, and a window moved.
    stack = [{ ...BROWSER, bounds: { ...BROWSER.bounds, x: 700 } }, CHAT];
    await new Promise((resolve) => setTimeout(resolve, 800));
    expect(ids()).toEqual(["w-2", "w-1"]);
    expect(taken()).toBe(before + 2);
    expect(logged.filter(([event]) => event === "ask.restacked")).toHaveLength(1);
    // The screen as it stays: nothing is taken again.
    await new Promise((resolve) => setTimeout(resolve, 800));
    expect(taken()).toBe(before + 2);
    // Picking ended: nothing reads the list again.
    host.cool();
    stack = [CHAT];
    await new Promise((resolve) => setTimeout(resolve, 800));
    expect(logged.filter(([event]) => event === "ask.restacked")).toHaveLength(1);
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

describe("the small window's place with no desk Hide", () => {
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

describe("the desk Hide, which the small window unfolds beside and folds into", () => {
  const desk = () => world.windows.find((window) => String((window.options.webPreferences as { preload?: string }).preload).endsWith("desk-hide-preload.js"));
  const said = () => desk()!.sent.filter(([channel, state]) => channel === DESK_HIDE_STATE_CHANNEL && !(state && "look" in (state as object))).map(([, state]) => state as { pose: string; bubble: { text: string; action: string | null } | null } | null).at(-1);
  const deskEvent = () => ({ sender: desk()!.webContents, senderFrame: { parent: null } });
  const pressDesk = (to?: { x: number; y: number }) => {
    world.ipc.get(DESK_HIDE_PRESS_CHANNEL)!(deskEvent(), "start");
    if (to) world.cursor = to;
    world.ipc.get(DESK_HIDE_PRESS_CHANNEL)!(deskEvent(), "end");
  };
  /** The owl's body inside its window. */
  const body = () => {
    const b = desk()!.bounds;
    return { x: b.x + b.width - DESK_HIDE.pad - DESK_HIDE.body, y: b.y + b.height - DESK_HIDE.pad - DESK_HIDE.body, width: DESK_HIDE.body, height: DESK_HIDE.body };
  };

  // Doop page `Hide & Peek 책상 위 Hide · 시나리오 (12-17)`: one thing floats, Hide, whose pose says what goes on.
  it("sits at the bottom right while Hide & Peek is on, above every window, saying by its pose and one line what goes on", async () => {
    vi.useFakeTimers();
    const { host, activity } = setup();
    host.warm();
    expect([desk()!.visible, desk()!.onTop, desk()!.level]).toEqual([true, true, "screen-saver"]);
    expect(body()).toEqual({ x: 1728 - 56 - 24, y: 25 + 1092 - 56 - 24, width: 56, height: 56 });
    expect(said()).toMatchObject({ pose: "rest", bubble: null });
    activity(true, null, false, "ChatGPT에 입력하는 중");
    expect(said()).toMatchObject({ pose: "working", bubble: { text: "ChatGPT에 입력하는 중", action: null } });
    activity(true, "desk:4:9");
    expect(said()).toMatchObject({ pose: "asking", bubble: { text: "native.deskHide.asking", action: "native.deskHide.see" } });
    // A screen question and the screen in use are the mini's cards over Hide, which keeps no line of its own meanwhile.
    host.screenShown("using");
    expect(said()).toMatchObject({ pose: "using", bubble: null });
    host.screenShown("idle");
    // An answer not read: Hide says so for a while, then only its check does, until it is read.
    activity(false, null, true);
    expect(said()).toMatchObject({ pose: "done", bubble: { text: "native.deskHide.done" } });
    vi.advanceTimersByTime(DONE_BUBBLE_MS);
    expect(said()).toMatchObject({ pose: "done", bubble: null });
    activity(false, null, false);
    expect(said()).toMatchObject({ pose: "rest" });
    // An agent's background press at a place goes through Hide as through the small window.
    expect(host.isSmall(desk() as never)).toBe(true);
    host.turnOff();
    expect(desk()!.destroyed).toBe(true);
    vi.useRealTimers();
  });

  // Operator, 2026-12-18: once pressed, macOS grew the desk Hide's panel upward by a title bar.
  it("keeps the desk Hide's window at its own size when macOS grows it by a title bar, its foot where it was", () => {
    const { host } = setup();
    host.warm();
    if (process.platform !== "darwin") return void host.cool();
    const before = { ...desk()!.bounds };
    desk()!.bounds = { ...before, y: before.y - 28, height: before.height + 28 };
    desk()!.heard.resize!();
    expect(desk()!.bounds).toEqual(before);
    host.cool();
  });

  it("poses for the most pressing of what goes on", () => {
    const quiet = { working: false, doing: null, asking: null, unread: false, thread: null, about: null, talking: false };
    expect([
      deskPose({ ...quiet, working: true, asking: "desk:4:9" }, true, "using"),
      deskPose({ ...quiet, working: true, asking: "desk:4:9" }, false, "using"),
      deskPose({ ...quiet, working: true }, false, "asking"),
      deskPose({ ...quiet, working: true, unread: true }, false, "idle"),
      deskPose({ ...quiet, unread: true }, false, "done"),
      deskPose(quiet, false, "idle"),
    ]).toEqual(["picking", "using", "asking", "working", "done", "rest"]);
  });

  it("unfolds the small window over Hide on a press, its tail toward it, and folds it into Hide on another press, on – and on Esc", async () => {
    const { host, updates, ask, fold, pageDrew } = setup({ focus: true });
    host.warm();
    // No conversation stood in it yet: Hide's press opens it as the chord does.
    pressDesk();
    await flush();
    pageDrew(updates().at(-1)!.session);
    const card = cardOf(ask().bounds);
    expect([ask().visible, card.x + card.width, card.y + card.height]).toEqual([true, body().x + 56, body().y - 14]);
    expect([said()!.pose, (updates().at(-1) as { tail?: unknown }).tail]).toEqual(["picking", { side: "down", x: body().x + 28 - card.x }]);
    pressDesk();
    expect([ask().visible, desk()!.visible, said()!.pose]).toEqual([false, true, "rest"]);
    pressDesk();
    expect([ask().visible, ask().focused, updates().at(-1)]).toEqual([true, true, expect.objectContaining({ picking: false, state: "choosing" })]);
    fold();
    expect(ask().visible).toBe(false);
    pressDesk();
    await host.press();
    world.shortcuts.get("Escape")!();
    expect([ask().visible, desk()!.visible]).toEqual([false, true]);
    host.cool();
  });

  it("moves Hide with the small window held by its head, and the small window with Hide dragged, keeping where Hide stands", async () => {
    const places = placesFile();
    const { host, move, ask } = setup({ places });
    host.warm();
    pressDesk();
    await flush();
    const from = { card: cardOf(ask().bounds), body: body() };
    world.cursor = { x: 900, y: 600 };
    move("start");
    world.cursor = { x: 700, y: 500 };
    vi.useFakeTimers();
    vi.advanceTimersByTime(20);
    vi.useRealTimers();
    move("end");
    const card = cardOf(ask().bounds);
    expect([card.x - from.card.x, card.y - from.card.y]).toEqual([-200, -100]);
    expect([body().x - from.body.x, body().y - from.body.y]).toEqual([-200, -100]);
    expect(new AskPlaces(places, { event: () => undefined }).of([{ bounds: { x: 0, y: 0, width: 1728, height: 1117 }, scaleFactor: 2 }])).toEqual({ x: body().x, y: body().y });
    // Hide dragged on its own: the small window stays beside it.
    world.cursor = { x: 1000, y: 800 };
    world.ipc.get(DESK_HIDE_PRESS_CHANNEL)!(deskEvent(), "start");
    world.cursor = { x: 900, y: 800 };
    vi.useFakeTimers();
    vi.advanceTimersByTime(20);
    vi.useRealTimers();
    world.ipc.get(DESK_HIDE_PRESS_CHANNEL)!(deskEvent(), "end");
    const after = cardOf(ask().bounds);
    expect([after.x + after.width, after.y + after.height, ask().visible]).toEqual([body().x + 56, body().y - 14, true]);
    host.cool();
  });

  it("gives the screen mini Hide to pop out over, or the small window beside it while it is out, and unfolds the small window from its card", async () => {
    const { host, ask } = setup({ focus: true });
    host.warm();
    expect(host.miniAnchor()).toEqual(body());
    pressDesk();
    await flush();
    expect(host.miniAnchor()).toEqual(cardOf(ask().bounds));
    pressDesk();
    host.unfoldBesideHide();
    expect(ask().visible).toBe(true);
    host.turnOff();
    expect(host.miniAnchor()).toBeNull();
  });

  // Review S1: its `보기` and a press on it show the conversation Hide speaks of (one that asks or answered), not the one
  // the small window showed last.
  it("unfolds the small window on the conversation Hide speaks of, not the one it showed last", async () => {
    const { host, ask, activity, endPicking } = setup({ focus: true });
    host.warm();
    pressDesk();
    await flush();
    endPicking();
    const continued = () => ask().sent.filter(([channel]) => channel === ASK_CONTINUE_CHANNEL).map(([, thread]) => thread);
    activity(true, "desk:7:2", false, null, 4, 7);
    pressDesk();
    expect(ask().visible).toBe(false);
    pressDesk();
    expect([ask().visible, continued()]).toEqual([true, [7]]);
    // The one it shows already is not sent again.
    activity(false, null, true, null, 7, 7);
    pressDesk();
    pressDesk();
    expect(continued()).toEqual([7]);
    host.cool();
  });

  // Doop ⑦: put against a screen edge, Hide half hides there and peeks out when it has something to say.
  it("docks half hidden at the edge it is let go against, and peeks out while it has something to say or the small window is out", async () => {
    const places = placesFile();
    const { host, activity } = setup({ places });
    host.warm();
    world.cursor = { x: 1650, y: 1000 };
    world.ipc.get(DESK_HIDE_PRESS_CHANNEL)!(deskEvent(), "start");
    world.cursor = { x: 1720, y: 1000 };
    vi.useFakeTimers();
    vi.advanceTimersByTime(20);
    vi.useRealTimers();
    world.ipc.get(DESK_HIDE_PRESS_CHANNEL)!(deskEvent(), "end");
    // Half of its body past the work area's right edge.
    expect(body().x).toBe(1728 - 28);
    activity(true, null, false, "쓰는 중");
    expect(body().x).toBe(1728 - 56 - 4);
    activity(false);
    expect(body().x).toBe(1728 - 28);
    expect(JSON.parse(fs.readFileSync(places, "utf8")).hide).toMatchObject({ dock: "right" });
    host.cool();
    expect(dockOf({ x: 10, y: 500, width: 56, height: 56 }, { x: 0, y: 25, width: 1728, height: 1092 })).toBe("left");
    expect(dockOf({ x: 600, y: 500, width: 56, height: 56 }, { x: 0, y: 25, width: 1728, height: 1092 })).toBeNull();
    expect(dockedBody({ x: 10, y: 500, width: 56, height: 56 }, { x: 0, y: 25, width: 1728, height: 1092 }, "left", false).x).toBe(-28);
  });

  it("dozes after a long rest, wakes when something goes on or the pointer comes near, and tells the tray each pose", async () => {
    vi.useFakeTimers();
    world.said.length = 0;
    const { host, activity } = setup();
    host.warm();
    world.cursor = { x: 100, y: 100 };
    vi.advanceTimersByTime(DOZE_MS);
    expect(said()!.pose).toBe("dozing");
    world.cursor = { x: body().x + 20, y: body().y - 40 };
    vi.advanceTimersByTime(600);
    expect(said()!.pose).toBe("rest");
    vi.advanceTimersByTime(DOZE_MS);
    activity(true, null, false, "읽는 중");
    expect(said()).toMatchObject({ pose: "working" });
    expect(world.said.map(([pose]) => pose)).toEqual(["rest", "dozing", "rest", "dozing", "working"]);
    expect(world.said.at(-1)).toEqual(["working", "읽는 중"]);
    host.cool();
    vi.useRealTimers();
  });

  it("shows the tray's menu on a right press, and opens the small window under the tray while Hide is off the desk", async () => {
    const places = placesFile();
    const { host, ask } = setup({ places, focus: true });
    host.warm();
    world.steps = [];
    world.ipc.get(DESK_HIDE_MENU_CHANNEL)!(deskEvent());
    expect(world.steps).toContain("menu");
    host.setDeskShown(false);
    expect([desk()!.visible, host.deskShown]).toEqual([false, false]);
    // No tray bounds where the system says none: the work area's top right corner on macOS.
    host.openSmall();
    await flush();
    const card = cardOf(ask().bounds);
    expect([card.x + card.width, card.y]).toEqual([1728, 25 + 14]);
    expect(host.miniAnchor()).toEqual(card);
    host.setDeskShown(true);
    expect([desk()!.visible, new AskPlaces(places, { event: () => undefined }).deskShown()]).toEqual([true, true]);
    host.cool();
  });

  // Operator, 2026-12-18: the small window came up and went with Hide's main window.
  it("folds the small window into the desk Hide when another window of Hide's takes the keyboard, the desk Hide staying", async () => {
    const { host, updates, ask, pageDrew } = setup({ focus: true });
    host.warm();
    host.otherWindowFocused();
    pressDesk();
    await flush();
    pageDrew(updates().at(-1)!.session);
    expect(ask().visible).toBe(true);
    host.otherWindowFocused();
    expect([ask().visible, desk()!.visible, said()!.pose]).toEqual([false, true, "rest"]);
    host.cool();
  });

  // Operator, 2026-12-18: a question showed in the small window and in the screen mini over it at once.
  it("says which thread the small window shows while it is out unfolded, and when that changes, for the screen mini", async () => {
    const { host, updates, pageDrew, activity, fold } = setup({ focus: true });
    host.warm();
    pressDesk();
    await flush();
    pageDrew(updates().at(-1)!.session);
    activity(false, null, false, null, 4);
    const out = [updates().at(-1)!.folded, host.shownThread(), world.smallMoved];
    fold();
    const folded = [host.shownThread(), world.smallMoved];
    host.unfoldBesideHide();
    const back = [host.shownThread(), world.smallMoved];
    // What the page tells again unchanged is told to no one.
    activity(true, null, false, null, 4);
    expect([out, folded, back, world.smallMoved]).toEqual([[false, 4, 1], [null, 2], [4, 3], 3]);
    host.cool();
  });

  // Review O6, 2026-12-18: a desk Hide whose page went never came back while the switch stayed on.
  it("makes the desk Hide again when its page goes, a few times in a row, then gives up and opens beside the tray", async () => {
    const { host, logged } = setup();
    host.warm();
    const desks = () => world.windows.filter((window) => String((window.options.webPreferences as { preload?: string }).preload).endsWith("desk-hide-preload.js"));
    const gone = () => desks().at(-1)!.page["render-process-gone"]!({}, { reason: "crashed" });
    gone();
    const again = [desks().length, desks()[0]!.destroyed, desks().at(-1)!.visible];
    gone();
    gone();
    gone();
    const given = logged.filter(([event]) => event === "ask.desk_hide_given_up").length;
    expect([again, desks().length, desks().every((window) => window.destroyed), given]).toEqual([[2, true, true], 4, true, 1]);
    // Nothing stands on the screen: the small window opens where the tray is, not beside a Hide that is gone.
    expect(host.miniAnchor()).not.toBeNull();
    host.cool();
  });

  // Operator, 2026-12-18: checked again, the desk Hide stood as an empty window, its page told nothing after the null.
  it("draws Hide again when it is put back on the screen", () => {
    const { host } = setup();
    host.warm();
    host.setDeskShown(false);
    host.setDeskShown(true);
    const states = desk()!.sent.filter(([channel]) => channel === DESK_HIDE_STATE_CHANNEL).map(([, state]) => state as { pose: string } | null);
    expect(states.at(-1)?.pose).toBe("rest");
    host.cool();
  });

  // Operator, 2026-12-18: ⌘W (Ctrl+W) in the small window should close it as an ordinary window closes; the menu's close
  // went on to Hide's main window and closed a tab there.
  it("folds the small window on the menu's close while it holds the keyboard, keeping the command from Hide's main window", async () => {
    const { host, click, ask } = setup();
    host.warm();
    host.chordPressed();
    await flush();
    click(300, 300, "w-1");
    // Another window holds the keyboard: the close is Hide's main window's, as before.
    ask().focused = false;
    const elsewhere = host.menuCommand("close_tab");
    ask().focused = true;
    const other = host.menuCommand("new_tab");
    const closed = host.menuCommand("close_tab");
    expect([elsewhere, other, closed, ask().visible, ask().destroyed, world.shortcuts.has("Escape")]).toEqual([false, false, true, false, false, false]);
    host.cool();
  });

  // Operator, 2026-12-18: the chord while the small window is out puts it away in one press, whatever stands in it.
  it("hides the small window on the chord while it is out, a pick up or not, and brings it back on the next", async () => {
    const { host, click, ask, updates } = setup();
    host.warm();
    host.chordPressed();
    await flush();
    click(300, 300, "w-1");
    const picking = [ask().visible, updates().at(-1)!.picking];
    host.chordPressed();
    // The pick ended with it: Escape is let go.
    const hidden = [ask().visible, world.shortcuts.has("Escape")];
    host.chordPressed();
    await flush();
    const back = [ask().visible, updates().at(-1)!.picking];
    host.chordPressed();
    expect([picking, hidden, back, ask().visible]).toEqual([[true, true], [false, false], [true, true], false]);
    host.cool();
  });

  // Operator, 2026-12-17: picked -> Esc -> nothing picked, still picking -> Esc -> hidden.
  it("drops the pick alone on Escape, picking on, and hides the window on the next", async () => {
    const { host, click, ask, updates, drag } = setup();
    host.warm();
    await host.press();
    for (const pick of [() => click(300, 300, "w-1"), () => drag(400, 300, 600, 500)]) {
      pick();
      await flush();
      const before = updates().at(-1)!.pick;
      world.shortcuts.get("Escape")!();
      expect([ask().visible, world.shortcuts.has("Escape"), updates().at(-1)]).toEqual([true, true, expect.objectContaining({ picking: true, state: "choosing", target: null, folded: false })]);
      expect(updates().at(-1)!.pick).toBeGreaterThan(before);
    }
    world.shortcuts.get("Escape")!();
    expect([ask().visible, world.shortcuts.has("Escape")]).toEqual([false, false]);
    host.cool();
  });

  // Operator, 2026-12-18: the small window sized by its edges, the size kept; its height then stands whatever it holds.
  it("sizes the small window by its outer edges within its bounds beside Hide, keeps the size, and holds its height", async () => {
    const places = placesFile();
    const { host, ask, updates, activity } = setup({ places, focus: true });
    host.warm();
    pressDesk();
    await flush();
    // A conversation stands in the window.
    activity(false, null, false, null, 4);
    const resize = (phase: string, edge: string) => world.ipc.get(ASK_RESIZE_CHANNEL)!({ sender: ask().webContents, senderFrame: { parent: null, url: "http://127.0.0.1:4100/?ask=1" } }, phase, edge);
    const from = cardOf(ask().bounds);
    world.cursor = { x: from.x, y: from.y };
    resize("start", "top-left");
    world.cursor = { x: from.x - 200, y: from.y - 150 };
    resize("end", "top-left");
    let card = cardOf(ask().bounds);
    expect([card.width, card.height]).toEqual([from.width + 200, from.height + 150]);
    // It stays beside Hide: its right edge on Hide's, its foot over Hide.
    expect([card.x + card.width, card.y + card.height]).toEqual([body().x + 56, body().y - 14]);
    expect(updates().at(-1)).toMatchObject({ height: from.height + 150 });
    // What it holds asks for another height: the chosen one stands.
    world.ipc.get(ASK_HEIGHT_CHANNEL)!({ sender: ask().webContents, senderFrame: { parent: null, url: "http://127.0.0.1:4100/?ask=1" } }, 160);
    expect(cardOf(ask().bounds).height).toBe(from.height + 150);
    // Past its widest, its width stops at 720.
    world.cursor = { x: card.x, y: card.y };
    resize("start", "left");
    world.cursor = { x: card.x - 2000, y: card.y };
    resize("end", "left");
    card = cardOf(ask().bounds);
    expect(card.width).toBe(720);
    expect(new AskPlaces(places, { event: () => undefined }).sizeOf([{ bounds: { x: 0, y: 0, width: 1728, height: 1117 }, scaleFactor: 2 }])).toEqual({ width: 720, height: from.height + 150 });
    host.cool();
  });

  // Operator, 2026-12-18: on a new conversation the window stood at the chosen height, the box at its top over an empty card.
  it("fits a window with no conversation yet to what it holds at the chosen width, and takes the chosen height with one", async () => {
    const places = placesFile();
    const { host, ask, updates, activity } = setup({ places, focus: true });
    host.warm();
    pressDesk();
    await flush();
    activity(false, null, false, null, 4);
    const resize = (phase: string, edge: string) => world.ipc.get(ASK_RESIZE_CHANNEL)!({ sender: ask().webContents, senderFrame: { parent: null, url: "http://127.0.0.1:4100/?ask=1" } }, phase, edge);
    const from = cardOf(ask().bounds);
    world.cursor = { x: from.x, y: from.y };
    resize("start", "top-left");
    world.cursor = { x: from.x - 100, y: from.y - 300 };
    resize("end", "top-left");
    const chosen = cardOf(ask().bounds);
    const height = (value: number) => world.ipc.get(ASK_HEIGHT_CHANNEL)!({ sender: ask().webContents, senderFrame: { parent: null, url: "http://127.0.0.1:4100/?ask=1" } }, value);
    // Its list of past conversations, or a switch to another still read, draws none, but one is chosen: the height stands.
    activity(false, null, false, null, null, null, true);
    height(150);
    const listing = cardOf(ask().bounds).height;
    // A new conversation: nothing in it yet, so the card is as tall as what it holds, as wide as chosen.
    activity(false, null, false, null, null);
    height(150);
    const empty = cardOf(ask().bounds);
    const told = (updates().at(-1) as unknown as { height: number | null }).height;
    // Its first words made the conversation: the chosen height stands again.
    activity(true, null, false, null, 5);
    const talking = cardOf(ask().bounds);
    expect([listing, [empty.width, empty.height, told], [talking.width, talking.height, (updates().at(-1) as unknown as { height: number | null }).height]]).toEqual([chosen.height, [chosen.width, 150, null], [chosen.width, chosen.height, chosen.height]]);
    host.cool();
  });

  it("opens Hide's question from its bubble", async () => {
    const { host, activity, ask, pageDrew, updates } = setup({ focus: true });
    host.warm();
    pressDesk();
    await flush();
    pageDrew(updates().at(-1)!.session);
    pressDesk();
    activity(false, "desk:4:9");
    world.ipc.get(DESK_HIDE_BUBBLE_CHANNEL)!(deskEvent());
    expect(ask().visible).toBe(true);
    host.cool();
  });

  // Doop `Hide & Peek 최종 UI` (12-17): `고르는 중` ends picking alone, and the chord or 앱 붙이기 turns it on again in the
  // window where it stands; one Escape closes the window (operator, 2026-12-17).
  it("ends picking alone on 고르는 중, keeping the window and a read under way, picks again where the window stands, and closes on one Escape", async () => {
    const { host, click, attach, reads, frames, updates, ask, pageDrew } = setup();
    await host.press();
    pageDrew(updates().at(-1)!.session);
    click(300, 300, "w-1");
    await flush();
    attach();
    expect([ask().visible, world.shortcuts.has("Escape"), updates().at(-1)]).toEqual([true, false, expect.objectContaining({ picking: false, state: "reading" })]);
    // The read of what was picked still ends in the chip.
    reads.get("w-1")!.resolve(tree("hello"));
    frames.resolve(new Map());
    await flush();
    await flush();
    expect(updates().at(-1)).toMatchObject({ picking: false, state: "ready", target: { app: "Chat" } });
    // 앱 붙이기 picks again with the window where it stands, unhidden, and pressed again ends that picking.
    const at = { ...ask().bounds };
    attach();
    await flush();
    expect([ask().bounds, ask().opacity, ask().visible, updates().at(-1)]).toEqual([at, 1, true, expect.objectContaining({ picking: true, state: "choosing", folded: false })]);
    attach();
    expect([ask().visible, updates().at(-1)!.picking]).toEqual([true, false]);
    attach();
    await flush();
    world.shortcuts.get("Escape")!();
    expect([ask().visible, world.shortcuts.has("Escape"), updates().at(-1)!.picking]).toEqual([false, false, false]);
    host.cool();
  });

  // Review round 1, S2: ↗ with the pick still up ends it, and the window it opens keeps the keyboard when the small one goes.
  it("ends a pick still up when Hide's own window opens, and leaves the keyboard with that window when the small one closes", async () => {
    const { host, click, openHide, closePick, ask, drawn } = setup({ focus: true });
    await host.press();
    click(300, 300, "w-1");
    world.steps = [];
    openHide();
    expect([world.openedHide, ask().visible, drawn().at(-1)]).toEqual([1, true, null]);
    closePick();
    await new Promise((resolve) => setImmediate(resolve));
    await new Promise((resolve) => setImmediate(resolve));
    expect(world.steps).not.toContain("app-hide");
    host.cool();
  });

  it("opens Hide's own window beside the small one and leaves it as it is, above the other windows", async () => {
    const { host, click, endPicking, openHide, ask } = setup({ focus: true });
    await host.press();
    click(300, 300, "w-1");
    endPicking();
    openHide();
    expect(world.openedHide).toBe(1);
    expect([ask().visible, ask().minimized, ask().onTop, ask().level]).toEqual([true, false, true, "screen-saver"]);
    host.cool();
  });

  // Operator 2026-12-18: the small window has no Views, so a link or a file its conversation names leaves for the system.
  it("hands a link its page opens to the default browser and a path it names to the system, and hears no other page", async () => {
    const { host, click, endPicking, ask, askEvent } = setup({ focus: true });
    await host.press();
    click(300, 300, "w-1");
    endPicking();
    const open = ask().page.windowOpen!;
    expect([open({ url: "https://www.ydp.go.kr/kiosk" }), open({ url: "http://127.0.0.1:4100/?ask=1" })]).toEqual([{ action: "deny" }, { action: "deny" }]);
    expect(world.external).toEqual(["https://www.ydp.go.kr/kiosk"]);
    expect(await world.ipc.get(ASK_PROBE_PATHS_CHANNEL)!(askEvent(), ["/Users/me/guide.pdf"])).toEqual([{ real: "/Users/me/guide.pdf", kind: "file" }]);
    world.ipc.get(ASK_OPEN_PATH_CHANNEL)!(askEvent(), "/Users/me/guide.pdf");
    const other = { sender: {}, senderFrame: { parent: null, url: "http://127.0.0.1:4100/" } };
    expect(await world.ipc.get(ASK_PROBE_PATHS_CHANNEL)!(other, ["/etc/hosts"])).toEqual([]);
    world.ipc.get(ASK_OPEN_PATH_CHANNEL)!(other, "/etc/hosts");
    expect(world.paths).toEqual([["probe", ["/Users/me/guide.pdf"]], ["open", "/Users/me/guide.pdf"]]);
    host.cool();
  });

  // macOS (measured 2026-12-17): a press on a panel made Hide active, and the panel going handed the keyboard to Hide's
  // main window, which came forward. No window a press lands on brings Hide in front, so folding and closing hide no app.
  it("keeps Hide behind for every window a press lands on, and folds and closes without hiding Hide", async () => {
    const { host, click, activity, fold } = setup();
    host.warm();
    await host.press();
    click(300, 300, "w-1");
    activity(true);
    world.steps = [];
    fold();
    await new Promise((resolve) => setImmediate(resolve));
    expect([...new Set(world.keptBehind)].sort()).toEqual(["ask-preload.js", "desk-hide-preload.js", "pick-preload.js"]);
    expect(world.steps.filter((step) => step === "app-hide" || step.startsWith("focusable") || step === "unhideWithoutActivation")).toEqual([]);
    expect(desk()!.visible).toBe(true);
    host.cool();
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

  it("brings back open a window whose press was cancelled before it picked, with its conversation and no pick", async () => {
    const { host, activity, fold, updates, ask } = setup({ focus: true });
    host.warm();
    await host.press();
    activity(true);
    fold();
    expect(updates().at(-1)).toMatchObject({ folded: false, picking: false });
    host.unfoldBesideHide();
    expect([ask().visible, updates().at(-1)]).toEqual([true, expect.objectContaining({ folded: false, picking: false, state: "choosing", target: null })]);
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

  it("comes back beside the desk Hide with its conversation and no pick, a pick under way cancelled with the window", async () => {
    const { host, click, activity, fold, updates } = setup();
    host.warm();
    await host.press();
    click(300, 300, "w-1");
    expect(updates().at(-1)).toMatchObject({ state: "reading" });
    activity(true);
    fold();
    host.unfoldBesideHide();
    expect(updates().at(-1)).toMatchObject({ state: "choosing", target: null, folded: false, picking: false, bundle: null });
    host.cool();
  });

  // Issue #4310: pressed over a full-screen app, the small window unfolded in the Space of its last question, unseen.
  it("unfolds in the Space the operator is in, not the one it was asked in, and stays in that one", async () => {
    for (const focus of [true, false]) {
      world.space = 1;
      const { host, ask, click, fold } = setup({ focus });
      host.warm();
      await host.press();
      click(300, 300, "w-1");
      fold();
      world.space = 2;
      host.unfoldBesideHide();
      expect([ask().visible, ask().space, ask().everySpace]).toEqual([true, 2, false]);
      host.cool();
    }
    world.space = 0;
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
