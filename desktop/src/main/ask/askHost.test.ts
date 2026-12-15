import { beforeEach, describe, expect, it, vi } from "vitest";
import { ASK_CLOSE_CHANNEL, ASK_END_PICKING_CHANNEL, ASK_CARD_CHANNEL, ASK_OPEN_SETTINGS_CHANNEL, ASK_UPDATE_CHANNEL, PICK_POINTER_CHANNEL } from "../../channel";
import type { AdRect, AdSnapshot, AdWindow } from "./agentDesktop";

// A stand-in Electron: windows that record what they are sent, the IPC handlers the host registers, one display.
const world = vi.hoisted(() => ({ windows: [] as FakeWindow[], ipc: new Map<string, (...args: unknown[]) => void>(), windowSources: null as Promise<unknown[]> | null, displays: 1, overlayFailsAt: 0, overlaysMade: 0, overlaysFail: false, notified: [] as string[], opened: [] as string[], cursor: { x: 0, y: 0 } }));
type FakeWindow = { page: Record<string, (...args: unknown[]) => void>; ignoring: unknown[]; bounds: AdRect; options: Record<string, unknown>; sent: [string, unknown][]; visible: boolean; destroyed: boolean; webContents: unknown };
vi.mock("electron", () => {
  class BrowserWindow {
    options: Record<string, unknown>;
    sent: [string, unknown][] = [];
    visible = false;
    destroyed = false;
    bounds: AdRect;
    webContents = { send: (channel: string, payload: unknown) => this.sent.push([channel, payload]), on: (name: string, run: (...args: unknown[]) => void) => void (this.page[name] = run), once: () => undefined, setWindowOpenHandler: () => undefined };
    constructor(options: Record<string, unknown>) {
      // An overlay the test says fails to make (`world.overlayFailsAt`, counted from 1) throws as Electron would.
      // `world.overlaysFail` makes every overlay from then on fail.
      if (options.focusable === false && (++world.overlaysMade === world.overlayFailsAt || world.overlaysFail)) throw new Error("overlay");
      this.options = options;
      this.bounds = { x: 0, y: 0, width: 380, height: 176, ...(options as Partial<AdRect>) };
      world.windows.push(this as unknown as FakeWindow);
    }
    loadFile = () => Promise.resolve();
    loadURL = () => Promise.resolve();
    on() {}
    once() {}
    setBounds(bounds: AdRect) { this.bounds = bounds; }
    getBounds() { return this.bounds; }
    setAlwaysOnTop() {}
    setContentProtection() {}
    setVisibleOnAllWorkspaces() {}
    ignoring: unknown[] = [];
    page: Record<string, (...args: unknown[]) => void> = {};
    setIgnoreMouseEvents(...args: unknown[]) { this.ignoring = args; }
    showInactive() { this.visible = true; }
    show() { this.visible = true; }
    focus() {}
    blur() {}
    hide() { this.visible = false; }
    moveTop() {}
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
    screen: { getAllDisplays: () => Array.from({ length: world.displays }, (_, index) => ({ ...display, id: index + 1, bounds: { ...display.bounds, x: index * display.bounds.width } })), getDisplayMatching: () => display, getCursorScreenPoint: () => world.cursor, on: () => undefined, screenToDipRect: same, dipToScreenRect: same },
    globalShortcut: { register: () => true, unregister: () => undefined },
    systemPreferences: { isTrustedAccessibilityClient: () => true, getMediaAccessStatus: () => "granted" },
    shell: { openExternal: (url: string) => (world.opened.push(url), Promise.resolve()) },
    // Windows' own pictures answer when a test says so (`world.windowSources`), else at once with none.
    desktopCapturer: { getSources: (options: { types: string[] }) => (options.types[0] === "window" && world.windowSources) || Promise.resolve([]) },
  };
});
const { AskHost } = await import("./askHost");

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((done, fail) => ((resolve = done), (reject = fail)));
  return { promise, resolve, reject };
}
const flush = () => new Promise((resolve) => setTimeout(resolve, 0));
const win = (id: string, app: string, bounds: AdRect, focused = false): AdWindow & { bounds: AdRect } => ({ id, title: app, app_name: app, pid: 100, is_focused: focused, bounds });
const tree = (text: string): AdSnapshot => ({ app: "App", snapshot_id: "s", complete: true, tree: { role: "window", bounds: { x: 0, y: 0, width: 1728, height: 1117 }, children: [{ role: "statictext", value: text, bounds: { x: 120, y: 120, width: 100, height: 20 } }] } });

// Front to back: Chat over Browser. The list names Browser first and focused, so the stack, not the list, says Chat is in front.
const CHAT = win("w-1", "Chat", { x: 100, y: 100, width: 600, height: 400 });
const BROWSER = win("w-2", "Browser", { x: 800, y: 100, width: 600, height: 600 }, true);

function setup(stops: { reader?: () => Promise<void>; frames?: () => Promise<void>; known?: (window: { app_name: string }) => Promise<string[]> } = {}) {
  const logged: [string, unknown][] = [];
  const reads = new Map<string, ReturnType<typeof deferred<AdSnapshot>>>();
  const order: string[] = [];
  const frames = deferred<Map<string, AdRect>>();
  const reader = {
    listWindows: () => Promise.resolve([BROWSER, CHAT]),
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
    frames: { read: () => frames.promise, cancel: vi.fn(), stop: stops.frames ?? (() => Promise.resolve()) },
    notes: stops.known ? { known: stops.known } : null,
    stack: { read: () => Promise.resolve([1, 2]), cancel: vi.fn(), stop: () => Promise.resolve() },
    daemonUrl: () => "http://127.0.0.1:4100/#token=t",
    language: () => ({ code: "en", t: ((key: string) => key) as never }),
    openHide: () => undefined,
    notify: (id: string) => void world.notified.push(id),
    windowsChanged: () => undefined,
    distDir: "/app/dist",
    chord: "⌘⇧Space",
    showInactive: true,
  });
  const ask = () => world.windows.find((window) => String(window.options.webPreferences && (window.options.webPreferences as { preload: string }).preload).endsWith("ask-preload.js"))!;
  const updates = () => ask().sent.filter(([channel]) => channel === ASK_UPDATE_CHANNEL).map(([, update]) => update as { state: string; target: { app: string; kind: string }; bundle: { pieces: { text: string }[] } | null });
  const overlay = () => world.windows.filter((window) => window.options.focusable === false && !window.destroyed).at(-1)!;
  const hover = (x: number, y: number, window: string) => world.ipc.get(PICK_POINTER_CHANNEL)!({ sender: overlay().webContents }, "hover", x, y, window);
  // A click names what the overlay outlined there: its window's id and its element's, as the page sends them.
  const click = (x: number, y: number, window: string | null = null, element: string | null = null) => world.ipc.get(PICK_POINTER_CHANNEL)!({ sender: overlay().webContents }, "click", x, y, window, element);
  const drag = (x: number, y: number, x2: number, y2: number) => world.ipc.get(PICK_POINTER_CHANNEL)!({ sender: overlay().webContents }, "region", x, y, x2, y2);
  const askEvent = () => ({ sender: ask().webContents, senderFrame: { parent: null, url: "http://127.0.0.1:4100/?ask=1" } });
  const endPicking = () => world.ipc.get(ASK_END_PICKING_CHANNEL)!(askEvent());
  const closePick = () => world.ipc.get(ASK_CLOSE_CHANNEL)!(askEvent());
  const openSettings = () => world.ipc.get(ASK_OPEN_SETTINGS_CHANNEL)!(askEvent());
  const card = (box: unknown) => world.ipc.get(ASK_CARD_CHANNEL)!(askEvent(), box);
  return { host, reads, order, frames, updates, hover, click, drag, endPicking, closePick, openSettings, card, ask, logged };
}

beforeEach(() => {
  world.displays = 1;
  world.overlayFailsAt = 0;
  world.overlaysMade = 0;
  world.overlaysFail = false;
  world.notified = [];
  world.opened = [];
  world.cursor = { x: 0, y: 0 };
  world.windows.length = 0;
  world.ipc.clear();
  world.windowSources = null;
});

describe("a press", () => {
  it("gives the small window the keyboard and shows the overlay before the windows' pictures are in, and the window's bundle carries its picture once they are", async () => {
    const sources = deferred<unknown[]>();
    world.windowSources = sources.promise;
    const { host, reads, frames, updates } = setup();
    await host.press();
    await flush();
    // The pictures took about 3 s on Windows; nothing waits for them but the bundle.
    const ask = world.windows.find((window) => String((window.options.webPreferences as { preload?: string } | undefined)?.preload).endsWith("ask-preload.js"))!;
    expect([ask.visible, world.windows.filter((window) => window.options.focusable === false).every((window) => window.visible)]).toEqual([true, true]);
    reads.get("w-1")!.resolve(tree("hello"));
    frames.resolve(new Map());
    await flush();
    expect(updates().map((update) => update.state)).toEqual(["reading"]);
    const thumbnail = { isEmpty: () => false, getSize: () => ({ width: 1200, height: 800 }), crop: () => thumbnail, resize: () => thumbnail, toJPEG: () => Buffer.from("jpeg") };
    sources.resolve([{ id: "window:1:0", thumbnail }]);
    await flush();
    expect(updates().at(-1)!.state).toBe("ready");
    expect((updates().at(-1)!.bundle as unknown as { image: { source: string } }).image.source).toBe("window");
  });

  it("sends what is known about the picked app with the pick, and nothing of an app with no lines", async () => {
    const { host, reads, frames, updates, click } = setup({ known: (window) => Promise.resolve(window.app_name === "Chat" ? ["the + button opens a box"] : []) });
    await host.press();
    frames.resolve(new Map());
    reads.get("w-1")!.resolve(tree("hello"));
    await flush();
    expect(updates().at(-1)).toMatchObject({ state: "ready", bundle: { known: ["the + button opens a box"] } });
    click(900, 200, "w-2");
    reads.get("w-2")!.resolve(tree("page"));
    await flush();
    expect(updates().at(-1)).toMatchObject({ state: "ready", target: { app: "Browser" } });
    expect(updates().at(-1)!.bundle).not.toHaveProperty("known");
    host.cool();
  });

  // Operator, 2026-12-15: the pick shows as the picture the press took, before its text is read.
  it("hands the small window the press's picture and the app's icon under the same pick while the text is still read, and the icon alone where there is no picture", async () => {
    const picture = (words: string) => {
      const image = { isEmpty: () => false, getSize: () => ({ width: 1200, height: 800 }), crop: () => image, resize: () => image, toJPEG: () => Buffer.from(words), toDataURL: () => `data:image/png;base64,${words}` };
      return image;
    };
    world.windowSources = Promise.resolve([{ id: "window:1:0", thumbnail: picture("window"), appIcon: picture("icon") }]);
    const { host, updates, drag } = setup();
    await host.press();
    await flush();
    const told = () => updates().map((update) => { const { pick, state, icon, preview } = update as unknown as { pick: number; state: string; icon: string | null; preview: { data: string } | null }; return [pick, state, icon, preview && Buffer.from(preview.data, "base64").toString()]; });
    expect(told()).toEqual([[0, "reading", null, null], [0, "reading", "data:image/png;base64,icon", "window"]]);
    // With no picture of the displays, a region has its app's icon alone.
    drag(120, 120, 300, 200);
    expect(told().at(-1)).toEqual([1, "reading", "data:image/png;base64,icon", null]);
    host.cool();
  });

  it("reads only the front window at press (I1), and reads another window lazily on first hover", async () => {
    const { host, order, hover } = setup();
    await host.press();
    expect(order).toEqual(["w-1"]);
    hover(1000, 300, "w-2");
    hover(1020, 310, "w-2");
    expect(order).toEqual(["w-1", "w-2"]);
  });

  it("picks an element when clicked after its window tree is read, and falls back to the whole window outside elements", async () => {
    const { host, reads, frames, updates, click } = setup();
    await host.press();
    frames.resolve(new Map());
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
    // A click on the outlined button picks that element.
    click(150, 135, "w-1", "0");
    await flush();
    const last = updates().at(-1)!;
    expect(last.state).toBe("ready");
    expect(last.target.kind).toBe("element");
    expect((last.bundle as unknown as { picked: { role: string; name: string } }).picked).toMatchObject({ role: "button", name: "Send" });
    // A click where the overlay outlined no element picks the whole window.
    click(500, 400, "w-1", null);
    await flush();
    expect(updates().at(-1)!.target.kind).toBe("window");
    // A click naming an element no longer in the list voids the pick: the small window is told to pick again.
    click(150, 135, "w-1", "9.9");
    await flush();
    expect(updates().at(-1)).toMatchObject({ state: "failed", failure: "gone", bundle: null });
  });

  // Review S1: once Windows' frames replaced the windows' bounds, an element was cut from the window's picture as if the
  // picture covered the frame, so its neighbour's pixels came along; and a pick made before the frames kept its old bounds.
  it("cuts a picked element from the window picture by the bounds the picture was taken at, with frames in before the click or after", async () => {
    const frame = { x: 109, y: 100, width: 582, height: 391 };
    for (const framesFirst of [true, false]) {
      // The button well inside the frame, and one inside the listed bounds but past the frame's right edge.
      for (const [element, point] of [["0", [250, 220]], ["1", [685, 160]]] as const) {
        world.windows.length = 0;
        world.ipc.clear();
        const cuts: string[] = [];
        const picture = { isEmpty: () => false, getSize: () => ({ width: 1200, height: 800 }), crop: (r: AdRect) => (cuts.push(`${r.x},${r.y} ${r.width}x${r.height}`), picture), resize: () => picture, toJPEG: () => Buffer.from("jpeg") };
        world.windowSources = Promise.resolve([{ id: "window:1:0", thumbnail: picture }]);
        const { host, reads, frames, updates, click } = setup();
        await host.press();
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
          // The picture covers the listed 600x400 at 2 px a point: the button is 100,100 into it.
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
  // frames, made the earlier pick (the front window's) go with the question, or kept the element's old bounds.
  it("voids the pick when the element pointed at is gone, so neither the earlier pick nor the window is sent for it", async () => {
    for (const how of ["click", "frames"] as const) {
      world.windows.length = 0;
      world.ipc.clear();
      const { host, reads, frames, updates, click } = setup();
      await host.press();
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
      // Nothing is ready for this pick afterwards: the front window's read, finished, is not sent in its place.
      expect(updates().filter((update) => update.state === "ready")).toEqual([]);
      // Round 3, S3: the same window picked again after the void is read and ready, not taken as already picked.
      click(300, 300, "w-1", null);
      await flush();
      expect(updates().at(-1)).toMatchObject({ state: "ready", target: { kind: "window" } });
      host.cool();
    }
  });

  it("picks nothing for a click the overlay found no window under", async () => {
    const { host, reads, frames, updates, click } = setup();
    await host.press();
    reads.get("w-1")!.resolve(tree("hello"));
    frames.resolve(new Map());
    await flush();
    const before = updates().length;
    click(1600, 1000, null, null);
    await flush();
    expect(updates()).toHaveLength(before);
  });

  // Review round 2, O4: the second display's overlay failing left the first made and the next warm making none.
  it("makes every display's overlay or none, and a pick ends even when remaking them fails", async () => {
    world.displays = 2;
    world.overlayFailsAt = 2;
    const { host, closePick, updates } = setup();
    const live = () => world.windows.filter((window) => window.options.focusable === false && !window.destroyed);
    expect(() => host.warm()).toThrow("overlay");
    expect(live()).toHaveLength(0);
    host.warm();
    expect(live()).toHaveLength(2);
    await host.press();
    await flush();
    world.overlayFailsAt = world.overlaysMade + 2;
    closePick();
    expect(live()).toHaveLength(0);
    expect((updates().at(-1) as unknown as { picking: boolean }).picking).toBe(false);
    world.overlayFailsAt = 0;
    host.cool();
  });

  // Round 3, O4: an overlay that could not be remade at a pick's end, and again at the next press, left a pick with no overlay.
  it("ends the next press's pick and says so when its overlay cannot be made either", async () => {
    const { host, closePick, logged, updates } = setup();
    host.warm();
    await host.press();
    await flush();
    world.overlaysFail = true;
    closePick();
    expect(logged.some(([event]) => event === "ask.overlay_remake_failed")).toBe(true);
    await host.press();
    await flush();
    expect(world.notified).toEqual(["ask-failed"]);
    expect(logged.some(([event, fields]) => event === "ask.pick_failed" && (fields as { reason: string }).reason === "overlay")).toBe(true);
    // Recheck O4: the failed pick's small window opened again after the notice and stayed reading.
    const ask = world.windows.find((window) => String((window.options.webPreferences as { preload?: string } | undefined)?.preload).endsWith("ask-preload.js"))!;
    expect(ask.visible).toBe(false);
    expect((updates().at(-1) as unknown as { picking: boolean }).picking).toBe(false);
    world.overlaysFail = false;
    host.cool();
  });

  // Round 3, O1: a thrown message shaped like a word (a project's name) reached the log as the failure's code.
  it("logs a read failure's code only when it is one the reader or agent-desktop defines", async () => {
    const { host, reads, frames, logged, hover } = setup();
    await host.press();
    frames.resolve(new Map());
    hover(1000, 300, "w-2");
    // The reader turns a thrown message into its code (`agentDesktop.ts`): one shaped like a word, and one of agent-desktop's.
    const { AgentDesktopError } = await import("./agentDesktop");
    reads.get("w-2")!.reject(new AgentDesktopError("read", "Project_Alice"));
    await flush();
    expect(logged.filter(([event]) => event === "ask.read_failed").map(([, fields]) => fields)).toEqual([{ reason: "read", code: "other" }]);
  });

  // Review O4: opening in Hide sends endPicking and then close; the second end remade the overlay just made for the next press.
  it("keeps the hidden overlay made for the next press when a pick's end comes twice", async () => {
    const { host, endPicking, closePick } = setup();
    host.warm();
    await host.press();
    await flush();
    endPicking();
    const live = () => world.windows.filter((window) => window.options.focusable === false && !window.destroyed);
    const next = live();
    expect(next).toHaveLength(1);
    closePick();
    expect(live()).toEqual(next);
    host.cool();
  });

  // Mission-156 round 2, node ask-window-look: the system's own shadow comes with a black line around the window on macOS.
  it("makes the small window see-through with no shadow of the system's, so only the page's card shows", async () => {
    const { host, ask } = setup();
    await host.press();
    expect(ask().options).toMatchObject({ transparent: true, hasShadow: false });
    expect(ask().options).not.toHaveProperty("backgroundColor");
    host.cool();
  });

  // Review round 1, S1: the window is larger than its card by the shadow's room, and stands over the picked window's edge.
  it("leaves every click beside its card to the window below for as long as it shows, and takes those on it", async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    const through = [true, { forward: true }];
    const { host, reads, click, closePick, card, ask } = setup();
    await host.press();
    // Chat ends at 700 and the card starts 12 past it, so the window's first 8 px lie over Chat.
    expect(ask().bounds).toMatchObject({ x: 692, y: 88 });
    expect(ask().ignoring).toEqual(through);
    const pointer = (x: number, y: number) => {
      world.cursor = { x, y };
      vi.advanceTimersByTime(50);
      return ask().ignoring;
    };
    expect(pointer(720, 110)).toEqual([false]);
    expect(pointer(696, 110)).toEqual(through);
    // The page drew its card shorter than the window has room for.
    card({ x: 20, y: 12, width: 382, height: 60, held: false });
    expect(pointer(720, 150)).toEqual([false]);
    expect(pointer(720, 170)).toEqual(through);
    // A selection dragged out of the card stays its own until it is let go.
    pointer(720, 110);
    card({ x: 20, y: 12, width: 382, height: 60, held: true });
    expect(pointer(696, 110)).toEqual([false]);
    card({ x: 20, y: 12, width: 382, height: 60, held: false });
    expect(ask().ignoring).toEqual(through);
    // Another window picked brings the card under a pointer that stands still.
    reads.get("w-1")!.resolve(tree("hello"));
    await flush();
    click(900, 200, "w-2");
    expect(pointer(ask().bounds.x + 30, ask().bounds.y + 20)).toEqual([false]);
    pointer(0, 0);
    closePick();
    // Hidden, nothing reads the pointer for it.
    expect(ask().ignoring).toEqual([false]);
    expect(vi.getTimerCount()).toBe(0);
    host.cool();
    vi.useRealTimers();
  });

  it("makes the small window again at the next press when its page crashed", async () => {
    const { host, ask } = setup();
    await host.press();
    const crashed = ask();
    crashed.page["render-process-gone"]!({}, { reason: "crashed" });
    expect(crashed.destroyed).toBe(true);
    // The pick ended with it, so this press begins one.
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
    reads.get("w-1")!.resolve(tree("hello"));
    frames.resolve(new Map());
    drag(110, 110, 300, 200);
    await flush();
    expect(updates().at(-1)).toMatchObject({ state: "ready", pick: 1, icon: null });
    const icon = { isEmpty: () => false, resize: () => icon, toDataURL: () => "data:image/png;base64,icon" };
    sources.resolve([{ id: "window:1:0", thumbnail: { isEmpty: () => true }, appIcon: icon }]);
    await flush();
    expect(updates().at(-1)).toMatchObject({ state: "ready", pick: 1, icon: "data:image/png;base64,icon" });
    host.cool();
  });

  // The overlay stands over every window, the settings among them, so the pick ends first.
  it("ends the pick and opens Accessibility's settings on macOS, and does nothing elsewhere", async () => {
    const system = process.platform;
    const on = (platform: string) => Object.defineProperty(process, "platform", { value: platform });
    try {
      const { host, updates, openSettings } = setup();
      await host.press();
      on("win32");
      openSettings();
      expect([world.opened, (updates().at(-1) as unknown as { picking: boolean }).picking]).toEqual([[], true]);
      on("darwin");
      openSettings();
      expect(world.opened).toEqual([expect.stringContaining("Privacy_Accessibility")]);
      expect((updates().at(-1) as unknown as { picking: boolean }).picking).toBe(false);
      host.cool();
    } finally {
      on(system);
    }
  });

  it("destroys the pick overlay at the end of each pick and pre-creates a fresh hidden one for the next press (d1)", async () => {
    const { host, closePick, endPicking } = setup();
    host.warm();
    const liveOverlays = () => world.windows.filter((window) => window.options.focusable === false && !window.destroyed);
    expect(liveOverlays()).toHaveLength(1);
    const first = liveOverlays()[0]!;
    await host.press();
    await flush();
    expect(first.visible).toBe(true);

    // Ending via close destroys the first overlay and pre-creates a fresh hidden one.
    closePick();
    expect(first.destroyed).toBe(true);
    expect(liveOverlays()).toHaveLength(1);
    const second = liveOverlays()[0]!;
    expect(second).not.toBe(first);
    expect(second.visible).toBe(false);

    // Second press shows the fresh overlay; ending via send destroys it and pre-creates a third.
    await host.press();
    await flush();
    expect(second.visible).toBe(true);
    endPicking();
    expect(second.destroyed).toBe(true);
    expect(liveOverlays()).toHaveLength(1);
    const third = liveOverlays()[0]!;
    expect(third).not.toBe(second);
    expect(third.visible).toBe(false);

    // Cooling destroys the pre-warmed overlay without re-creating one.
    host.cool();
    expect(third.destroyed).toBe(true);
    expect(liveOverlays()).toHaveLength(0);
  });

  for (const first of ["text", "frames"] as const) {
    it(`finishes the front pick once when its ${first} come${first === "text" ? "s" : ""} first`, async () => {
      const { host, reads, frames, updates } = setup();
      await host.press();
      if (first === "text") reads.get("w-1")!.resolve(tree("hello"));
      else frames.resolve(new Map([["w-1", { x: 101, y: 100, width: 598, height: 399 }]]));
      await flush();
      if (first === "text") frames.resolve(new Map([["w-1", { x: 101, y: 100, width: 598, height: 399 }]]));
      else reads.get("w-1")!.resolve(tree("hello"));
      await flush();
      expect(updates().map((update) => [update.state, update.target.app])).toEqual([["reading", "Chat"], ["ready", "Chat"]]);
      expect(updates()[1]!.bundle!.pieces.map((piece) => piece.text)).toEqual(["hello"]);
    });
  }

  it("finishes only the pick the operator made last when they pick again before the frames arrive", async () => {
    const { host, reads, frames, updates, click } = setup();
    await host.press();
    click(1000, 300, "w-2");
    await flush();
    frames.resolve(new Map());
    reads.get("w-1")!.resolve(tree("chat"));
    reads.get("w-2")!.resolve(tree("page"));
    await flush();
    expect(updates().map((update) => [update.state, update.target.app])).toEqual([["reading", "Chat"], ["reading", "Browser"], ["ready", "Browser"]]);
  });

  it("finishes a region drawn before the frames arrived, and a click on the same window after it picks the whole window", async () => {
    const { host, reads, frames, updates, drag, click } = setup();
    await host.press();
    drag(110, 110, 300, 200);
    await flush();
    frames.resolve(new Map([["w-1", { x: 101, y: 100, width: 598, height: 399 }]]));
    reads.get("w-1")!.resolve(tree("inside"));
    await flush();
    click(400, 300, "w-1");
    await flush();
    expect(updates().map((update) => [update.state, update.target.kind])).toEqual([["reading", "window"], ["reading", "region"], ["ready", "region"], ["reading", "window"], ["ready", "window"]]);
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
