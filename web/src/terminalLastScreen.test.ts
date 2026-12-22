// @vitest-environment jsdom
import { afterAll, afterEach, beforeEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import type { SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { attachTerminal, copySelection, feedChunks, liveTerminalIds, resetAllTerminals, retainTerminals, selectAllText, settleLastScreens, terminalFor, typeText } from "./terminals";

// A pane past the core's attach window is released and its terminal disposed; the operator coming back finds the screen
// it was left on at once, and never takes it for a live one (mission-180).

// jsdom has no canvas and no layout: answer xterm's capability probe at the browser boundary, and let the fit read the
// grid the host would hold from `host`.
const browserCanvas = vi.hoisted(() => {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = () => null;
  return { restore: () => { HTMLCanvasElement.prototype.getContext = original; } };
});
afterAll(() => browserCanvas.restore());
const host = vi.hoisted(() => ({ cols: 40, rows: 5 }));
vi.mock("@xterm/addon-fit", () => ({
  FitAddon: class {
    private term: { resize: (cols: number, rows: number) => void } | null = null;
    activate(term: { resize: (cols: number, rows: number) => void }) { this.term = term; }
    dispose() {}
    fit() { this.term?.resize(host.cols, host.rows); }
  },
}));

const DEVICE = "other";
const FAR = "remote:other:pane:w1:p1";
type State = { transport?: string; terminal?: string; listed?: boolean; device?: string; pane?: Record<string, unknown> };

/** The core's snapshot: the panes `near` (this machine's) and `FAR` (a device's), `near` as `state` says it. */
function snapshot({ transport = "controlling", terminal = "t1", listed = true, device = "connected", pane = {} }: State = {}) {
  const tab = (id: string, terminal_id: string) => ({ checkouts: [{ tabs: [{ panes: listed ? [{ id, terminal_id, device_id: DEVICE, device_pane_id: "w1:p1", ...pane }] : [] }] }] });
  useShellStore.setState({ rest: {
    navigator: { workspaces: [{ device_id: "here", ...tab("near", terminal) }] },
    status: { remote: [{ target_id: DEVICE, state: device, session: { agents: [{ pane_id: FAR, device_id: DEVICE, device_pane_id: "w1:p1" }], workspaces: [{ device_id: DEVICE, ...tab(FAR, "far") }] } }] },
    terminal: { panes: listed ? ["near", FAR].map((pane_id) => ({ pane_id, transport_state: transport, closed: false, exit_code: null, transport_message: null })) : [] },
  } as unknown as SnapshotRest });
  // The window follows every snapshot (`App.tsx`).
  settleLastScreens();
}

const before = useShellStore.getState();
let resized: (() => void)[] = [];
let sent: { kind: string; payload: Record<string, unknown> }[] = [];
let detach: (() => void) | null = null;
const show = (pane = "near") => {
  detach = attachTerminal(pane, document.querySelector<HTMLElement>("[data-pane-view]")!, (event) => { sent.push(event as (typeof sent)[number]); return true; }, createActions(() => true), 1);
};
const leave = () => { detach?.(); detach = null; };
const parsed = (pane = "near") => new Promise<void>((done) => terminalFor(pane)!.write("", done));
const feed = async (text: string, pane = "near") => {
  feedChunks([{ pane_id: pane, bytes_base64: btoa(text) }]);
  await parsed(pane);
};
/** A whole frame as the pane's holder starts one (`RESET`, `hide-holder/src/encode.rs`). */
const full = (text: string) => `\x1b[?2026h\x1b[?1049l\x1b[!p\x1b[?7l\x1b[?5l\x1b[r\x1b[0m\x1b[H\x1b[2J\x1b[?25l${text}\x1b[?25h\x1b[?2026l`;
const text = (pane = "near") => { const buffer = terminalFor(pane)!.buffer.active; return Array.from({ length: buffer.length }, (_, y) => buffer.getLine(y)!.translateToString(true)).join("\n").trim(); };
const marked = () => document.querySelector("[data-pane-view] [data-last-screen]") !== null;

/** The pane shown with a frame, left, and released by the core: its terminal is gone. */
async function released(pane = "near") {
  snapshot();
  show(pane);
  await feed(full("\x1b[1;1Hthe last answer\x1b[2;1Hsecond row"), pane);
  leave();
  snapshot({ transport: "released" });
  retainTerminals();
  expect(liveTerminalIds()).not.toContain(pane);
}

beforeEach(() => {
  resized = [];
  sent = [];
  Object.assign(host, { cols: 40, rows: 5 });
  vi.stubGlobal("ResizeObserver", class { constructor(callback: () => void) { resized.push(callback); } observe() {} disconnect() {} });
  vi.stubGlobal("matchMedia", () => ({ matches: false, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {} }));
  document.documentElement.style.setProperty("--text-terminal-base", "14px");
  document.body.innerHTML = "<div data-pane-view></div>";
  useShellStore.setState({ connection: "live", coreLink: null, daemon: { core_instance: "a" } as never });
});
afterEach(() => {
  leave();
  snapshot({ listed: false });
  retainTerminals();
  useShellStore.setState(before, true);
  vi.unstubAllGlobals();
});

it("coming back to a released pane shows its last screen before anything arrives, and the first full frame replaces it whole", async () => {
  await released();
  snapshot({ transport: "idle" });
  show();
  expect(text()).toBe("the last answer\nsecond row");
  expect(marked()).toBe(true);
  expect(sent.find((event) => event.kind === "terminal_viewport")?.payload.new_view, "the pane is still asked for a full frame").toBe(true);

  await feed(full("\x1b[3;1Hnow"));
  expect(text()).toBe("now");
  expect(marked()).toBe(false);
});

it("a press, select all and a copy take nothing of a kept screen, while keys go to the pane", async () => {
  await released();
  snapshot({ transport: "idle" });
  show();
  sent = [];
  const cells = document.querySelector(".xterm-screen")!;
  for (const type of ["mousedown", "mouseup"]) cells.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, detail: 1 }));
  selectAllText("near");
  expect(terminalFor("near")!.hasSelection()).toBe(false);
  expect(await copySelection("near", "terminal"), "nothing to copy").toBe(false);
  expect(sent.map((event) => event.kind)).not.toContain("terminal_mouse");
  typeText("near", "x");
  expect(sent.filter((event) => event.kind === "key").map((event) => event.payload)).toEqual([{ pane_id: "near", bytes_base64: btoa("x") }]);
  // Live, select all selects again.
  await feed(full("\x1b[1;1Hword"));
  selectAllText("near");
  expect(terminalFor("near")!.hasSelection()).toBe(true);
});

it("a pane whose size changed while it was away, or whose terminal was replaced or closed, shows no old screen", async () => {
  await released();
  host.cols = 39;
  snapshot({ transport: "idle" });
  show();
  expect(text(), "another grid").toBe("");
  leave();

  host.cols = 40;
  await released();
  snapshot({ transport: "idle", terminal: "t2" });
  show();
  expect(text(), "another terminal on the same pane").toBe("");
  leave();

  await released();
  snapshot({ listed: false });
  snapshot({ transport: "idle" });
  show();
  expect(text(), "a pane that was closed").toBe("");
});

it.each([
  ["ended", { transport: "ended" }],
  ["fell asleep", { transport: "released", pane: { sleep: { state: "asleep" } } }],
  ["could not be restored", { transport: "released", pane: { failed_terminal_id: "t1" } }],
])("a program that %s while the pane was away leaves no screen for the one that runs there next", async (_, gone) => {
  await released();
  snapshot(gone);
  snapshot({ transport: "idle" });
  show();
  expect(text()).toBe("");
});

it("a kept screen goes when its pane is resized before the first full frame", async () => {
  await released();
  snapshot({ transport: "idle" });
  show();
  host.rows = 4;
  resized.at(-1)!();
  await parsed();
  expect(text()).toBe("");
  expect(marked()).toBe(false);
});

it("a kept screen goes when no full frame can come: the pane ended, the core's link went, the device's link went", async () => {
  await released();
  snapshot({ transport: "idle" });
  show();
  await parsed();
  expect(marked(), "nothing changed").toBe(true);
  snapshot({ transport: "ended" });
  await parsed();
  expect(text(), "ended").toBe("");
  leave();

  await released();
  snapshot({ transport: "idle" });
  show();
  useShellStore.setState({ connection: "reconnecting" });
  settleLastScreens();
  await parsed();
  expect(text(), "the core's link").toBe("");
  leave();
  useShellStore.setState({ connection: "live" });

  await released(FAR);
  snapshot({ transport: "idle", device: "stale" });
  show(FAR);
  expect(text(FAR), "the device was already away").toBe("");
  leave();

  await released(FAR);
  snapshot({ transport: "idle" });
  show(FAR);
  expect(text(FAR)).toBe("the last answer\nsecond row");
  snapshot({ transport: "idle", device: "stale" });
  await parsed(FAR);
  expect(text(FAR), "the device's link").toBe("");
});

it("a full frame already on its way when the kept screen is taken off stays", async () => {
  await released();
  snapshot({ transport: "idle" });
  show();
  feedChunks([{ pane_id: "near", bytes_base64: btoa(full("\x1b[1;1Hlive")) }]);
  snapshot({ transport: "ended" });
  await parsed();
  expect(text()).toBe("live");
});

it("a self-contained snapshot, which a core restart sends, leaves no kept screen", async () => {
  await released();
  resetAllTerminals();
  snapshot({ transport: "idle" });
  show();
  expect(text()).toBe("");
});

it("leaving again before the first full frame keeps the screen for the next return", async () => {
  await released();
  snapshot({ transport: "idle" });
  show();
  leave();
  snapshot({ transport: "released" });
  retainTerminals();
  snapshot({ transport: "idle" });
  show();
  expect(text()).toBe("the last answer\nsecond row");
});

// A pane closed right after its kept screen was told to go: taking it off waits for a write, which is read once the
// terminal is gone, and resetting it then threw in the next frame.
it("a pane that closes while its kept screen is being taken off is drawn no more", async () => {
  const failed = vi.fn((event: Event) => event.preventDefault());
  window.addEventListener("error", failed);
  await released();
  snapshot({ transport: "idle" });
  show();
  leave();
  snapshot({ listed: false });
  retainTerminals();
  expect(liveTerminalIds()).not.toContain("near");
  // The write is read in the task after this one, and what it asks to draw comes in the frame after that.
  await new Promise<void>((done) => { setTimeout(() => done()); });
  await new Promise<void>((done) => { requestAnimationFrame(() => done()); });
  window.removeEventListener("error", failed);
  expect(failed).not.toHaveBeenCalled();
});
