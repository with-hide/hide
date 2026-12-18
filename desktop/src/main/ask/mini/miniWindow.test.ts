import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { MINI_VIEW_CHANNEL } from "../../../channel";
import type { HostMiniView } from "../physical/takeover";

// A stand-in Electron: windows that record what they are sent and whether they show, one display.
const world = vi.hoisted(() => ({ windows: [] as { visible: boolean; destroyed: boolean; sent: [string, unknown][]; closed: () => void }[] }));
vi.mock("electron", () => {
  class BrowserWindow {
    visible = false;
    destroyed = false;
    sent: [string, unknown][] = [];
    heard: Record<string, () => void> = {};
    bounds = { x: 0, y: 0, width: 0, height: 0 };
    webContents = { send: (channel: string, payload: unknown) => this.sent.push([channel, payload]), on: () => undefined, setWindowOpenHandler: () => undefined };
    constructor() {
      world.windows.push(this as never);
    }
    get closed() {
      return this.heard.closed!;
    }
    on(name: string, run: () => void) { this.heard[name] = run; }
    loadURL = () => Promise.resolve();
    setBounds(bounds: typeof this.bounds) { this.bounds = bounds; }
    getBounds() { return this.bounds; }
    setAlwaysOnTop() {}
    setContentProtection() {}
    setVisibleOnAllWorkspaces() {}
    setIgnoreMouseEvents() {}
    showInactive() { this.visible = true; }
    hide() { this.visible = false; }
    isVisible() { return this.visible; }
    isDestroyed() { return this.destroyed; }
    destroy() { this.destroyed = true; }
  }
  const display = { id: 1, bounds: { x: 0, y: 0, width: 1728, height: 1117 }, workArea: { x: 0, y: 25, width: 1728, height: 1092 }, scaleFactor: 2 };
  return { BrowserWindow, ipcMain: { on: () => undefined }, screen: { getDisplayNearestPoint: () => display, getDisplayMatching: () => display, getCursorScreenPoint: () => ({ x: 0, y: 0 }) } };
});
const { MiniWindow, shownInSmall } = await import("./miniWindow");

/** The small window's thread (`AskHost.shownThread`) and the desk Hide the mini pops out over, as each test sets them. */
let small: number | null = null;
const gone = vi.fn();
function setup() {
  world.windows.length = 0;
  gone.mockClear();
  return new MiniWindow({
    daemonUrl: () => "http://127.0.0.1:4100/#token=t",
    language: () => "ko",
    distDir: "/app/dist",
    log: { event: () => undefined },
    keepBehind: () => undefined,
    settle: () => undefined,
    stop: () => undefined,
    expand: () => undefined,
    anchor: () => ({ x: 1600, y: 1000, width: 56, height: 56 }),
    small: () => undefined,
    gone,
    smallThread: () => small,
    toDip: (point) => point,
  });
}
const asking = (asked: "thread" | "mini", threadId: number | null): HostMiniView => ({ kind: "asking", id: "q1", threadId, line: "Claude에 이 글을 보낼까요?", asked, language: "ko" });
const views = () => world.windows[0]!.sent.filter(([channel]) => channel === MINI_VIEW_CHANNEL).map(([, view]) => (view as { kind: string }).kind);

beforeEach(() => {
  vi.useFakeTimers();
  small = null;
});
afterEach(() => vi.useRealTimers());

// Operator, 2026-12-18: `작은 창에서 보기` unfolded the small window with the question in it, and the mini stayed over it.
describe("one question stands in one window", () => {
  it("steps aside while the small window shows the question's thread, the request still waiting, and comes back once it folds", () => {
    const mini = setup();
    mini.show(asking("thread", 4));
    expect(world.windows[0]!.visible).toBe(true);
    small = 4;
    mini.smallMoved();
    const aside = world.windows[0]!.visible;
    small = null;
    mini.smallMoved();
    // Hidden is not gone: the running step is not stopped, and the page was never told the request ended.
    expect([aside, world.windows[0]!.visible, gone.mock.calls.length, views()]).toEqual([false, true, 0, ["asking", "asking"]]);
    mini.destroy();
  });

  it("never shows a question the small window shows already, until it no longer does", () => {
    small = 4;
    const mini = setup();
    mini.show(asking("thread", 4));
    const before = world.windows.length;
    small = 7;
    mini.smallMoved();
    expect([before, world.windows[0]!.visible]).toEqual([0, true]);
    mini.destroy();
  });

  it("stays hidden once the question is answered in the small window", () => {
    small = 4;
    const mini = setup();
    mini.show(asking("thread", 3));
    mini.smallMoved();
    small = 3;
    mini.smallMoved();
    mini.show({ kind: "idle" });
    small = null;
    mini.smallMoved();
    expect([world.windows[0]!.visible, views().at(-1), gone.mock.calls.length]).toEqual([false, "idle", 0]);
    mini.destroy();
  });

  it("keeps what the small window does not show: the mini's own question, another thread's, the screen in use and a step's end", () => {
    const using: HostMiniView = { kind: "using", id: "q1", threadId: 4, line: "보내기 누르기" };
    const done: HostMiniView = { kind: "done", id: "q1", threadId: 4, line: "보내기 누르기", outcome: "done", action: "click", label: "보내기" };
    expect([asking("thread", 4), asking("mini", 4), asking("thread", 5), asking("thread", null), using, done].map((view) => shownInSmall(view, 4))).toEqual([true, false, false, false, false, false]);
    expect(shownInSmall(asking("thread", 4), null)).toBe(false);
  });
});
